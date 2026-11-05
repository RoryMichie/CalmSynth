//! The flanger XT: Surge XT's flanger, up to four tuned combs a channel swept by an LFO, mixed
//! with the dry sound or alone, together or arpeggiated, with feedback and its damping. The
//! arithmetic is calmsynth_dsp::surge::flanger; here are the module's ports. It is global when
//! made, and not late.
//!
//! For the importer, Surge's parameters (sst-effects' Flanger.h) map so:
//!
//! * Mode (`fl_mode`: Dry + Combs, Combs Only, Dry + Arp Combs, Arp Combs Only) and Waveform
//!   (`fl_wave`: Sine, Triangle, Sawtooth, Noise, Sample & Hold, Square): the mode and wave
//!   settings of the same index.
//! * Rate (`fl_rate`, log2 of hertz, -7 to 9): the rate input in hertz, 2^x.
//! * Depth (0 to 1), Count (`fl_voices`, 1 to 4), Feedback (0 to 1), HF Damping (0 to 1), Mix
//!   (-1 to 1): the same numbers.
//! * Base Pitch (`fl_voice_basepitch`, a MIDI note, 0 to 127): the base pitch input in hertz,
//!   440 2^((x - 69) / 12). Spacing (semitones, 0 to 12): the same number.
//! * Width (dB, -24 to 24): the same number. (Surge then takes a third of it, as here.)
//!
//! Where it differs from Surge: the random levels of its noise and sample-and-hold waves are
//! drawn from a stream of the module's own, not Surge's shared one; its width starts where it is
//! set rather than rising from nothing when it is loaded; tempo sync is the whole module's.
//!
//! Tested in dsp/src/surge/flanger.rs (a still comb delays by its period; feedback rings; every
//! wave and mode finite and within full scale) and testing/tests/surge_modulation.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::flanger::{self, Mode, Wave};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The modes' names, Surge's.
const MODES: &[&str] = &["dry and combs", "combs only", "dry and arpeggiated combs", "arpeggiated combs only"];
const MODE_OF: [Mode; 4] = [Mode::Classic, Mode::Doppler, Mode::ArpMix, Mode::ArpSolo];
/// The waves' names, Surge's.
const WAVES: &[&str] = &["sine", "triangle", "sawtooth", "noise", "sample and hold", "square"];
const WAVE_OF: [Wave; 6] = [Wave::Sine, Wave::Triangle, Wave::Saw, Wave::Noise, Wave::SampleAndHold, Wave::Square];

/// Surge XT's flanger.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurgeFlanger {
    pub mode: Mode,
    pub wave: Wave,
    pub controls: flanger::Controls,
}

impl SurgeFlanger {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const DEPTH: usize = 2;
    pub const VOICES: usize = 3;
    pub const BASE_PITCH: usize = 4;
    pub const SPACING: usize = 5;
    pub const FEEDBACK: usize = 6;
    pub const DAMPING: usize = 7;
    pub const WIDTH: usize = 8;
    pub const MIX: usize = 9;
}

struct FlangerVoice(Box<flanger::Flanger>);

impl ModuleSpec for SurgeFlanger {
    fn name(&self) -> &'static str {
        "effects/surge xt/flanger"
    }

    fn settings(&self) -> Vec<Setting> {
        let mode = MODE_OF.iter().position(|&m| m == self.mode).unwrap_or(0);
        let wave = WAVE_OF.iter().position(|&w| w == self.wave).unwrap_or(0);
        vec![
            Setting { category: "", name: "mode", value: SettingValue::Choice { chosen: mode, options: MODES } },
            Setting { category: "", name: "wave", value: SettingValue::Choice { chosen: wave, options: WAVES } },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "mode" => changed.mode = MODE_OF[change.choice(MODES)?],
            "wave" => changed.wave = WAVE_OF[change.choice(WAVES)?],
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let c = &self.controls;
        let arp = matches!(self.mode, Mode::ArpMix | Mode::ArpSolo);
        vec![
            Input::audio("audio"),
            Input::parameter("rate", c.rate, Combines::Multiplies).unit("Hz").range(0.0078, 512.0),
            Input::parameter("depth", c.depth, Combines::Adds),
            Input::parameter("voices", c.voices, Combines::Adds).range(1.0, 4.0).nudged_by(1.0).used(!arp),
            Input::parameter("base pitch", c.base_pitch, Combines::Multiplies)
                .unit("Hz")
                .range(8.18, 12_543.9)
                .pitched(),
            Input::parameter("spacing", c.spacing, Combines::Adds).unit("semitones").range(0.0, 12.0).nudged_by(1.0),
            Input::parameter("feedback", c.feedback, Combines::Adds),
            Input::parameter("damping", c.damping, Combines::Adds),
            Input::parameter("width", c.width, Combines::Adds).unit("dB").range(-24.0, 24.0).nudged_by(1.0),
            Input::parameter("mix", c.mix, Combines::Adds).range(-1.0, 1.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<FlangerVoice>::memory(voices)
            + voices * (size_of::<flanger::Flanger>() + flanger::Flanger::storage() * size_of::<f32>())
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (mode, wave) = (self.mode, self.wave);
        Each::build(numbering.count, || FlangerVoice(Box::new(flanger::Flanger::new(config.sample_rate, mode, wave))))
    }
}

impl Voice for FlangerVoice {
    /// A voice let go, or heard again after standing still, forgets what its lines held.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type F = SurgeFlanger;
        let sound = inputs.stereo(F::AUDIO);
        let [rate, depth, voices, base, spacing, feedback, damping, width, mix] =
            [F::RATE, F::DEPTH, F::VOICES, F::BASE_PITCH, F::SPACING, F::FEEDBACK, F::DAMPING, F::WIDTH, F::MIX]
                .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let controls = flanger::Controls {
                rate: rate[at],
                depth: depth[at],
                voices: voices[at],
                base_pitch: base[at],
                spacing: spacing[at],
                feedback: feedback[at],
                damping: damping[at],
                width: width[at],
                mix: mix[at],
            };
            [left[at], right[at]] = self.0.next([sound[0][at], sound[1][at]], &controls);
        }
    }
}

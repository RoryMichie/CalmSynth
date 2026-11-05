//! The vocoder XT: Surge XT's Vocoder, the sound it is on (the carrier) shaped band by band by
//! the loudness of a second sound, the modulator, which comes in at its own audio input where
//! Surge takes it from its audio input. The arithmetic is calmsynth_dsp::surge::effects::vocoder.
//! It is global when made, and not late. CalmSynth's own vocoder is another design; this is
//! Surge's, for its patches.
//!
//! Its controls, and how Surge's stored values become them:
//!
//! * gain, dB, Surge's Gain as it is (-48 to 48); gate, dB, Surge's Gate as it is (-96 to 0);
//! * env follow, 0 to 1, Surge's Env Follow percent over 100; Q, -1 to 1, Surge's Q (bipolar
//!   percent) over 100;
//! * min frequency and max frequency, Hz: Surge's semitones from 440 Hz, s, as 440 * 2^(s / 12)
//!   (-36 to 36 and 0 to 60 semitones, 55 to 3520 Hz and 440 to 14,080 Hz);
//! * range and center, -1 to 1, Surge's modulator Range and Center over 100;
//! * mix, 0 to 1, Surge's Mix over 100;
//! * the settings bands (Surge's Bands, 4 to 20, used in fours as Surge uses them) and modulator
//!   input (Surge's Input: mono sums both sides, left, right, or stereo, each side its own).
//!
//! Where it differs from Surge: the square root and decibels are exact (the dsp file says how);
//! the modulator is an input of the module rather than the host's audio input.
//!
//! Tested in dsp/src/surge/effects/vocoder.rs (a band rings at its frequency; a silent modulator
//! is silence; a modulator opens the band it is in) and testing/tests/surge_effects_vocoder.rs
//! (the same whatever the blocks with its inputs moved; silent without a modulator).

use std::sync::Arc;

use calmsynth_dsp::surge::effects::vocoder::{BANDS, Controls, ModulatorInput, Vocoder};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Surge's Input menu.
const INPUTS: &[&str] = &["mono", "left", "right", "stereo"];

/// Surge XT's vocoder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeVocoder {
    pub bands: usize,
    pub input: usize,
    pub gain: f32,
    pub gate: f32,
    pub env_follow: f32,
    pub q: f32,
    pub min_frequency: f32,
    pub max_frequency: f32,
    pub range: f32,
    pub center: f32,
    pub mix: f32,
}

impl SurgeVocoder {
    pub const AUDIO: usize = 0;
    pub const MODULATOR: usize = 1;
    pub const GAIN: usize = 2;
    pub const GATE: usize = 3;
    pub const ENV_FOLLOW: usize = 4;
    pub const Q: usize = 5;
    pub const MIN_FREQUENCY: usize = 6;
    pub const MAX_FREQUENCY: usize = 7;
    pub const RANGE: usize = 8;
    pub const CENTER: usize = 9;
    pub const MIX: usize = 10;
}

impl Default for SurgeVocoder {
    /// Surge's defaults: 20 bands from 180 Hz to 7.5 kHz (the VSM-201's), a gate of -96 dB, all wet.
    fn default() -> Self {
        Self {
            bands: BANDS,
            input: 0,
            gain: 0.0,
            gate: -96.0,
            env_follow: 0.0,
            q: 0.0,
            min_frequency: 180.0,
            max_frequency: 7500.0,
            range: 0.0,
            center: 0.0,
            mix: 1.0,
        }
    }
}

fn modulator_input(chosen: usize) -> ModulatorInput {
    [ModulatorInput::Mono, ModulatorInput::Left, ModulatorInput::Right, ModulatorInput::Stereo][chosen.min(3)]
}

/// Semitones from 440 Hz.
fn semitones(hertz: f32) -> f32 {
    12.0 * libm::log2f(hertz.max(1e-3) / 440.0)
}

struct VocoderVoice(Vocoder);

impl ModuleSpec for SurgeVocoder {
    fn name(&self) -> &'static str {
        "effects/surge xt/vocoder"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "bands",
                value: SettingValue::Whole { value: self.bands as i64, least: 4, most: BANDS as i64 },
            },
            Setting {
                category: "",
                name: "modulator input",
                value: SettingValue::Choice { chosen: self.input.min(INPUTS.len() - 1), options: INPUTS },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "bands" => changed.bands = change.whole(4, BANDS as i64)? as usize,
            "modulator input" => changed.input = change.choice(INPUTS)?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::audio("modulator"),
            Input::parameter("gain", self.gain, Combines::Adds).unit("dB").range(-48.0, 48.0).nudged_by(1.0),
            Input::parameter("gate", self.gate, Combines::Adds).unit("dB").range(-96.0, 0.0).nudged_by(1.0),
            Input::parameter("env follow", self.env_follow, Combines::Adds),
            Input::parameter("Q", self.q, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("min frequency", self.min_frequency, Combines::Multiplies).unit("Hz").range(55.0, 3520.0),
            Input::parameter("max frequency", self.max_frequency, Combines::Multiplies)
                .unit("Hz")
                .range(440.0, 14_080.0),
            Input::parameter("range", self.range, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("center", self.center, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("mix", self.mix, Combines::Adds),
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
        Each::<VocoderVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (bands, input) = (self.bands, modulator_input(self.input));
        Each::build(numbering.count, || VocoderVoice(Vocoder::new(bands, input, config.sample_rate)))
    }
}

impl Voice for VocoderVoice {
    /// A voice let go, or heard again after standing still, forgets its bands' envelopes.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type V = SurgeVocoder;
        let sound = inputs.stereo(V::AUDIO);
        let modulator = inputs.stereo(V::MODULATOR);
        let [gain, gate, env, q, low, high, range, center, mix] =
            [V::GAIN, V::GATE, V::ENV_FOLLOW, V::Q, V::MIN_FREQUENCY, V::MAX_FREQUENCY, V::RANGE, V::CENTER, V::MIX]
                .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        let mut controls = Controls {
            gain: 0.0,
            gate: -96.0,
            env_follow: 0.0,
            q: 0.0,
            min_freq: 0.0,
            max_freq: 0.0,
            mod_range: 0.0,
            mod_center: 0.0,
            mix: 1.0,
        };
        for at in 0..sound[0].len() {
            if self.0.block_starts() {
                controls = Controls {
                    gain: gain[at],
                    gate: gate[at],
                    env_follow: env[at],
                    q: q[at],
                    min_freq: semitones(low[at]),
                    max_freq: semitones(high[at]),
                    mod_range: range[at],
                    mod_center: center[at],
                    mix: mix[at].clamp(0.0, 1.0),
                };
            }
            let y = self.0.next([sound[0][at], sound[1][at]], [modulator[0][at], modulator[1][at]], &controls);
            left[at] = y[0];
            right[at] = y[1];
        }
    }
}

//! The phaser XT: Surge XT's phaser, up to sixteen all-pass stages a channel swept by an LFO of
//! seven waves, with feedback, sharpness, spread, a tone filter, and a width. The arithmetic is
//! calmsynth_dsp::surge::phaser; here are the module's ports. It is global when made, and not late.
//!
//! For the importer, Surge's parameters (sst-effects' Phaser.h) map so:
//!
//! * Count (`ph_stages`, 1 to 16, 1 being "Legacy (4 Stages)"): the stages setting, the same
//!   number. Waveform (`ph_mod_wave`, 0 to 6: Sine, Triangle, Ramp, Saw, Square, Noise, Sample &
//!   Hold, in patches of streaming revision 30 on; earlier ones are remapped by Surge's
//!   `remapParametersForStreamingVersion`): the wave setting of the same index.
//! * Center, Feedback, Sharpness (-1 to 1), Depth, Stereo, Mix, Spread (0 to 1), Tone (-1 to 1):
//!   the same numbers. Tone deactivated is the tone filter setting off.
//! * Rate (`ph_mod_rate`, log2 of hertz, -7 to 9): the rate input in hertz, 2^x. Rate deactivated
//!   is the "rate off" setting on, and its value x then the phase input, (x + 7) / 16.
//! * Width (dB, -24 to 24): the same number.
//!
//! Where it differs from Surge: the random levels of the noise and sample-and-hold waves are drawn
//! from a stream of the module's own; its mix starts where it is set, where Surge's starts all wet
//! and moves to it when it is loaded; tempo sync is the whole module's.
//!
//! Tested in dsp/src/surge/phaser.rs (the stages pass every level; half mixed it notches; every
//! wave bounded, and the LFO holding where it is stopped) and testing/tests/surge_modulation.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::phaser::{self, Modes, Wave};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The waves' names, in Surge's streamed order.
const WAVES: &[&str] = &["sine", "triangle", "ramp", "saw", "square", "noise", "sample and hold"];
const WAVE_OF: [Wave; 7] =
    [Wave::Sine, Wave::Triangle, Wave::Ramp, Wave::Saw, Wave::Square, Wave::Noise, Wave::SampleAndHold];

/// Surge XT's phaser.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurgePhaser {
    pub modes: Modes,
    pub controls: phaser::Controls,
}

impl SurgePhaser {
    pub const AUDIO: usize = 0;
    pub const CENTER: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const SHARPNESS: usize = 3;
    pub const RATE: usize = 4;
    pub const DEPTH: usize = 5;
    pub const STEREO: usize = 6;
    pub const MIX: usize = 7;
    pub const WIDTH: usize = 8;
    pub const SPREAD: usize = 9;
    pub const TONE: usize = 10;
    pub const PHASE: usize = 11;
}

struct PhaserVoice(Box<phaser::Phaser>);

impl ModuleSpec for SurgePhaser {
    fn name(&self) -> &'static str {
        "effects/surge xt/phaser"
    }

    fn settings(&self) -> Vec<Setting> {
        let m = &self.modes;
        let wave = WAVE_OF.iter().position(|&w| w == m.wave).unwrap_or(0);
        vec![
            Setting {
                category: "",
                name: "stages",
                value: SettingValue::Whole { value: m.stages as i64, least: 1, most: phaser::MOST_STAGES as i64 },
            },
            Setting { category: "", name: "wave", value: SettingValue::Choice { chosen: wave, options: WAVES } },
            Setting { category: "", name: "rate off", value: SettingValue::Switch(m.stopped) },
            Setting { category: "", name: "tone filter", value: SettingValue::Switch(m.tone) },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "stages" => changed.modes.stages = change.whole(1, phaser::MOST_STAGES as i64)? as usize,
            "wave" => changed.modes.wave = WAVE_OF[change.choice(WAVES)?],
            "rate off" => changed.modes.stopped = change.switch()?,
            "tone filter" => changed.modes.tone = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let c = &self.controls;
        let m = &self.modes;
        vec![
            Input::audio("audio"),
            Input::parameter("center", c.center, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("feedback", c.feedback, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("sharpness", c.sharpness, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("rate", c.rate, Combines::Multiplies).unit("Hz").range(0.0078, 512.0).used(!m.stopped),
            Input::parameter("depth", c.depth, Combines::Adds),
            Input::parameter("stereo", c.stereo, Combines::Adds),
            Input::parameter("mix", c.mix, Combines::Adds),
            Input::parameter("width", c.width, Combines::Adds).unit("dB").range(-24.0, 24.0).nudged_by(1.0),
            Input::parameter("spread", c.spread, Combines::Adds).used(m.stages >= 2),
            Input::parameter("tone", c.tone, Combines::Adds).range(-1.0, 1.0).used(m.tone),
            Input::parameter("phase", c.phase, Combines::Adds).unit("cycles").used(m.stopped),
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
        Each::<PhaserVoice>::memory(voices) + voices * size_of::<phaser::Phaser>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let modes = self.modes;
        Each::build(numbering.count, || PhaserVoice(Box::new(phaser::Phaser::new(config.sample_rate, modes))))
    }
}

impl Voice for PhaserVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages held.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type P = SurgePhaser;
        let sound = inputs.stereo(P::AUDIO);
        let [center, feedback, sharpness, rate, depth, stereo, mix, width, spread, tone, phase] = [
            P::CENTER,
            P::FEEDBACK,
            P::SHARPNESS,
            P::RATE,
            P::DEPTH,
            P::STEREO,
            P::MIX,
            P::WIDTH,
            P::SPREAD,
            P::TONE,
            P::PHASE,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let controls = phaser::Controls {
                center: center[at],
                feedback: feedback[at],
                sharpness: sharpness[at],
                rate: rate[at],
                depth: depth[at],
                stereo: stereo[at],
                mix: mix[at],
                width: width[at],
                spread: spread[at],
                tone: tone[at],
                phase: phase[at],
            };
            [left[at], right[at]] = self.0.next([sound[0][at], sound[1][at]], &controls);
        }
    }
}

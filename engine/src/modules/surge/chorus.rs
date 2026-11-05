//! The chorus XT: Surge XT's chorus, four voices reading one delay line at times swept by
//! triangle LFOs, panned across the stereo field, fed back, through a low and high cut. The
//! arithmetic is calmsynth_dsp::surge::chorus; here are the module's ports. It is global when made,
//! and not late.
//!
//! For the importer, Surge's parameters (ChorusEffectImpl.h) map so:
//!
//! * Time (`ch_time`, log2 of seconds, -11 to -3): the time input in seconds, 2^x.
//! * Rate (`ch_rate`, log2 of hertz, -7 to 9): the rate input in hertz, 2^x. Depth (`ch_depth`, 0
//!   to 1): the same number.
//! * Feedback (`ch_feedback`, 0 to 1), Mix (0 to 1): the same numbers.
//! * Low Cut and High Cut (semitones from 440 Hz): hertz, 440 2^(x / 12); a low cut deactivated
//!   is 0, a high cut deactivated any frequency past half the rate.
//! * Width (dB, -24 to 24): the same number.
//!
//! Tempo sync is the whole module's here, Surge's each parameter's; a synced time or rate is
//! carried as the seconds or hertz it is at 120 beats a minute. A high cut deactivated is one past
//! half the rate, the same sound once its coefficients have glided there.
//!
//! Tested in dsp/src/surge/chorus.rs (with no depth an impulse returns once after the time, panned
//! as Surge pans its voices; the voices sweep) and testing/tests/surge_modulation.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::chorus;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Surge XT's chorus.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurgeChorus {
    pub controls: chorus::Controls,
}

impl SurgeChorus {
    pub const AUDIO: usize = 0;
    pub const TIME: usize = 1;
    pub const RATE: usize = 2;
    pub const DEPTH: usize = 3;
    pub const FEEDBACK: usize = 4;
    pub const LOW_CUT: usize = 5;
    pub const HIGH_CUT: usize = 6;
    pub const MIX: usize = 7;
    pub const WIDTH: usize = 8;
}

struct ChorusVoice(Box<chorus::Chorus>);

impl ModuleSpec for SurgeChorus {
    fn name(&self) -> &'static str {
        "effects/surge xt/chorus"
    }

    fn settings(&self) -> Vec<Setting> {
        Vec::new()
    }

    fn with_setting(&self, _: &str, _: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        Err(EditError::NoSuchSetting)
    }

    fn own_inputs(&self) -> Vec<Input> {
        let c = &self.controls;
        vec![
            Input::audio("audio"),
            Input::parameter("time", c.time, Combines::Adds)
                .unit("seconds")
                .range(0.0005, 0.125)
                .depth(0.0, 0.005)
                .nudged_by(0.001),
            Input::parameter("rate", c.rate, Combines::Multiplies).unit("Hz").range(0.0078, 512.0),
            Input::parameter("depth", c.depth, Combines::Adds),
            Input::parameter("feedback", c.feedback, Combines::Adds),
            Input::parameter("low cut", c.low_cut, Combines::Multiplies).unit("Hz").range(0.0, 20_000.0).pitched(),
            Input::parameter("high cut", c.high_cut, Combines::Multiplies).unit("Hz").range(20.0, 30_000.0).pitched(),
            Input::parameter("mix", c.mix, Combines::Adds),
            Input::parameter("width", c.width, Combines::Adds).unit("dB").range(-24.0, 24.0).nudged_by(1.0),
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
        Each::<ChorusVoice>::memory(voices)
            + voices * (size_of::<chorus::Chorus>() + chorus::Chorus::storage() * size_of::<f32>())
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || ChorusVoice(Box::new(chorus::Chorus::new(config.sample_rate))))
    }
}

impl Voice for ChorusVoice {
    /// A voice let go, or heard again after standing still, forgets what its line held.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type C = SurgeChorus;
        let sound = inputs.stereo(C::AUDIO);
        let [time, rate, depth, feedback, low, high, mix, width] =
            [C::TIME, C::RATE, C::DEPTH, C::FEEDBACK, C::LOW_CUT, C::HIGH_CUT, C::MIX, C::WIDTH]
                .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let controls = chorus::Controls {
                time: time[at],
                rate: rate[at],
                depth: depth[at],
                feedback: feedback[at],
                low_cut: low[at],
                high_cut: high[at],
                mix: mix[at],
                width: width[at],
            };
            [left[at], right[at]] = self.0.next([sound[0][at], sound[1][at]], &controls);
        }
    }
}

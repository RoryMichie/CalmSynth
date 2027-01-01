//! The tape delay (Electra X): Electra X's Tape Delay. The arithmetic is calmsynth_dsp::electra::tape, which says
//! what was measured; here are the module's ports.
//!
//! Tested in dsp/src/electra/tape.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::tape::TapeDelay;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};


/// Electra X's Tape Delay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraTapeModule {
    pub time: f32,
    pub level: f32,
    pub feedback: f32,
    pub tone: f32,
    pub wow: f32,
    pub mix: f32,
}

impl ElectraTapeModule {
    pub const AUDIO: usize = 0;
    pub const TIME: usize = 1;
    pub const LEVEL: usize = 2;
    pub const FEEDBACK: usize = 3;
    pub const TONE: usize = 4;
    pub const WOW: usize = 5;
    pub const MIX: usize = 6;
}

impl Default for ElectraTapeModule {
    fn default() -> Self {
        Self { time: 0.25, level: 0.515, feedback: -0.5, tone: 12000.0, wow: 0.0039, mix: 1.0 }
    }
}

struct TapeVoice {
    fx: TapeDelay,
}

impl ModuleSpec for ElectraTapeModule {
    fn name(&self) -> &'static str {
        "tape delay (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        Vec::new()
    }

    fn with_setting(&self, _: &str, _: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        Err(EditError::NoSuchSetting)
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("time", self.time, Combines::Adds).unit("seconds").range(0.0, 4.0).nudged_by(0.01),
            Input::parameter("level", self.level, Combines::Adds).range(0.0, 1.5),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("tone", self.tone, Combines::Adds).unit("Hz").range(1000.0, 48000.0).nudged_by(100.0),
            Input::parameter("wow", self.wow, Combines::Adds).unit("s").range(0.0, 0.062).nudged_by(0.0005),
            Input::parameter("mix", self.mix, Combines::Adds).range(0.0, 1.0),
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<TapeVoice>::memory(voices) + voices * TapeDelay::bytes(config.sample_rate as f32)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, move || TapeVoice { fx: TapeDelay::new(rate) })
    }
}

impl Voice for TapeVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type M = ElectraTapeModule;
        let [in_left, in_right] = inputs.stereo(M::AUDIO);
        let time = inputs.mono(M::TIME);
        let level = inputs.mono(M::LEVEL);
        let feedback = inputs.mono(M::FEEDBACK);
        let tone = inputs.mono(M::TONE);
        let wow = inputs.mono(M::WOW);
        let mix = inputs.mono(M::MIX);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let x = [in_left[at], in_right[at]];
            let [l, r] = self.fx.next(x, time[at], level[at], feedback[at], tone[at], wow[at], mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.fx.clear();
    }
}

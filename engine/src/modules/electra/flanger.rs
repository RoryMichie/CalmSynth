//! The flanger (Electra X): Electra X's Flanger as its insert and master effects have it. The
//! arithmetic is calmsynth_dsp::electra::flanger, which says what was measured; here are the
//! module's ports.
//!
//! Tested in dsp/src/electra/flanger.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::flanger::Flanger;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Electra X's flanger.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraFlangerModule {
    pub rate: f32,
    pub depth: f32,
    pub feedback: f32,
    pub delay: f32,
    pub mix: f32,
}

impl ElectraFlangerModule {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const DEPTH: usize = 2;
    pub const FEEDBACK: usize = 3;
    pub const DELAY: usize = 4;
    pub const MIX: usize = 5;
}

impl Default for ElectraFlangerModule {
    fn default() -> Self {
        Self { rate: 0.675, depth: 0.5, feedback: 0.5, delay: 0.5, mix: 0.5 }
    }
}

struct FlangerVoice {
    flanger: Flanger,
}

impl ModuleSpec for ElectraFlangerModule {
    fn name(&self) -> &'static str {
        "flanger (Electra X)"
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
            Input::parameter("rate", self.rate, Combines::Adds).unit("Hz").range(0.0, 10.0).nudged_by(0.05),
            Input::parameter("depth", self.depth, Combines::Adds).range(0.0, 1.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(0.0, 1.0),
            Input::parameter("delay", self.delay, Combines::Adds).range(0.0, 1.0),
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
        Each::<FlangerVoice>::memory(voices) + voices * Flanger::bytes(config.sample_rate as f32)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, move || FlangerVoice { flanger: Flanger::new(rate) })
    }
}

impl Voice for FlangerVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type F = ElectraFlangerModule;
        let [in_left, in_right] = inputs.stereo(F::AUDIO);
        let (rate, depth, feedback) = (inputs.mono(F::RATE), inputs.mono(F::DEPTH), inputs.mono(F::FEEDBACK));
        let (delay, mix) = (inputs.mono(F::DELAY), inputs.mono(F::MIX));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let [l, r] = self.flanger.next([in_left[at], in_right[at]], rate[at], depth[at], feedback[at], delay[at], mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.flanger.clear();
    }
}

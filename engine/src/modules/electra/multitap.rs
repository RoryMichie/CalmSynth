//! The multitap (Electra X): Electra X's Multitap delay as its insert and master effects have it.
//! The arithmetic is calmsynth_dsp::electra::multitap, which says what was measured; here are the
//! module's ports.
//!
//! Tested in dsp/src/electra/multitap.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::multitap::Multitap;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// The longest time it holds, in seconds (it keeps four of it).
const LONGEST: f32 = 2.0;

/// Electra X's multitap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraMultitapModule {
    pub time: f32,
    pub feedback: f32,
    pub pattern: f32,
    pub mix: f32,
}

impl ElectraMultitapModule {
    pub const AUDIO: usize = 0;
    pub const TIME: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const PATTERN: usize = 3;
    pub const MIX: usize = 4;
}

impl Default for ElectraMultitapModule {
    fn default() -> Self {
        Self { time: 0.25, feedback: 0.5, pattern: 0.5, mix: 0.3 }
    }
}

struct MultitapVoice {
    multitap: Multitap,
}

impl ModuleSpec for ElectraMultitapModule {
    fn name(&self) -> &'static str {
        "multitap (Electra X)"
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
            Input::parameter("time", self.time, Combines::Adds).unit("seconds").range(0.0, LONGEST).depth(0.0, 0.1).nudged_by(0.01),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(0.0, 1.0),
            Input::parameter("pattern", self.pattern, Combines::Adds).range(0.0, 1.0),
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
        Each::<MultitapVoice>::memory(voices) + voices * Multitap::bytes(config.sample_rate as f32, LONGEST)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, move || MultitapVoice { multitap: Multitap::new(rate, LONGEST) })
    }
}

impl Voice for MultitapVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type M = ElectraMultitapModule;
        let [in_left, in_right] = inputs.stereo(M::AUDIO);
        let (time, feedback, pattern, mix) =
            (inputs.mono(M::TIME), inputs.mono(M::FEEDBACK), inputs.mono(M::PATTERN), inputs.mono(M::MIX));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let [l, r] = self.multitap.next([in_left[at], in_right[at]], time[at], feedback[at], pattern[at], mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.multitap.clear();
    }
}

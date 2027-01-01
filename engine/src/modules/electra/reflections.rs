//! The reflections (Electra X): Electra X's Reflections. The arithmetic is calmsynth_dsp::electra::reflections, which says
//! what was measured; here are the module's ports.
//!
//! Tested in dsp/src/electra/reflections.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::reflections::Reflections;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};


/// Electra X's Reflections.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraReflectionsModule {
    pub time: f32,
    pub feedback: f32,
    pub dry: f32,
    pub echoes: f32,
    pub late: f32,
    pub damping: f32,
    pub mix: f32,
}

impl ElectraReflectionsModule {
    pub const AUDIO: usize = 0;
    pub const TIME: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const DRY: usize = 3;
    pub const ECHOES: usize = 4;
    pub const LATE: usize = 5;
    pub const DAMPING: usize = 6;
    pub const MIX: usize = 7;
}

impl Default for ElectraReflectionsModule {
    fn default() -> Self {
        Self { time: 0.3317, feedback: 0.36, dry: 0.06, echoes: 0.14, late: 0.33, damping: 10000.0, mix: 1.0 }
    }
}

struct ReflectionsVoice {
    fx: Reflections,
}

impl ModuleSpec for ElectraReflectionsModule {
    fn name(&self) -> &'static str {
        "reflections (Electra X)"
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
            Input::parameter("time", self.time, Combines::Adds).unit("s").range(0.001, 1.15).nudged_by(0.005),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(0.0, 0.95),
            Input::parameter("dry", self.dry, Combines::Adds).range(0.0, 1.0),
            Input::parameter("echoes", self.echoes, Combines::Adds).range(0.0, 1.0),
            Input::parameter("late", self.late, Combines::Adds).range(0.0, 1.0),
            Input::parameter("damping", self.damping, Combines::Adds).unit("Hz").range(1000.0, 24000.0).nudged_by(100.0),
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
        Each::<ReflectionsVoice>::memory(voices) + voices * Reflections::bytes(config.sample_rate as f32)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, move || ReflectionsVoice { fx: Reflections::new(rate) })
    }
}

impl Voice for ReflectionsVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type M = ElectraReflectionsModule;
        let [in_left, in_right] = inputs.stereo(M::AUDIO);
        let time = inputs.mono(M::TIME);
        let feedback = inputs.mono(M::FEEDBACK);
        let dry = inputs.mono(M::DRY);
        let echoes = inputs.mono(M::ECHOES);
        let late = inputs.mono(M::LATE);
        let damping = inputs.mono(M::DAMPING);
        let mix = inputs.mono(M::MIX);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let x = [in_left[at], in_right[at]];
            let [l, r] = self.fx.next(x, time[at], feedback[at], [dry[at], echoes[at], late[at]], damping[at], mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.fx.clear();
    }
}

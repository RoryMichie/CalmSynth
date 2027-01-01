//! The resonator (Electra X): Electra X's Resonator. The arithmetic is
//! calmsynth_dsp::electra::resonator, which says what was measured; here are the module's ports.
//!
//! Tested in dsp/src/electra/resonator.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::resonator::Resonator;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Electra X's Resonator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraResonatorModule {
    pub time: f32,
    pub feedback: f32,
    pub low_pass: f32,
    pub low_cut: f32,
    pub mix: f32,
}

impl ElectraResonatorModule {
    pub const AUDIO: usize = 0;
    pub const TIME: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const LOW_PASS: usize = 3;
    pub const LOW_CUT: usize = 4;
    pub const MIX: usize = 5;
}

impl Default for ElectraResonatorModule {
    fn default() -> Self {
        Self { time: 0.04, feedback: 0.9, low_pass: 6400.0, low_cut: 120.0, mix: 0.5 }
    }
}

struct ResonatorVoice {
    fx: Resonator,
}

impl ModuleSpec for ElectraResonatorModule {
    fn name(&self) -> &'static str {
        "resonator (Electra X)"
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
            Input::parameter("time", self.time, Combines::Adds).unit("s").range(0.0, 1.0).nudged_by(0.001),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("low pass", self.low_pass, Combines::Adds).unit("Hz").range(100.0, 30000.0).nudged_by(10.0),
            Input::parameter("low cut", self.low_cut, Combines::Adds).unit("Hz").range(0.0, 2000.0).nudged_by(5.0),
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
        Each::<ResonatorVoice>::memory(voices) + voices * Resonator::bytes(config.sample_rate as f32)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, move || ResonatorVoice { fx: Resonator::new(rate) })
    }
}

impl Voice for ResonatorVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type M = ElectraResonatorModule;
        let [in_left, in_right] = inputs.stereo(M::AUDIO);
        let (time, feedback, low_pass, low_cut, mix) =
            (inputs.mono(M::TIME), inputs.mono(M::FEEDBACK), inputs.mono(M::LOW_PASS), inputs.mono(M::LOW_CUT), inputs.mono(M::MIX));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let [l, r] = self.fx.next([in_left[at], in_right[at]], time[at], feedback[at], low_pass[at], low_cut[at], mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.fx.clear();
    }
}

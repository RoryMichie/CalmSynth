//! The chorus S (Electra X): Electra X's Chorus S. The arithmetic is calmsynth_dsp::electra::stereo, which says
//! what was measured; here are the module's ports.
//!
//! Tested in dsp/src/electra/stereo.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::stereo::ChorusS;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};


/// Electra X's Chorus S.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraChorusSModule {
    pub rate: f32,
    pub depth: f32,
    pub mix: f32,
}

impl ElectraChorusSModule {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const DEPTH: usize = 2;
    pub const MIX: usize = 3;
}

impl Default for ElectraChorusSModule {
    fn default() -> Self {
        Self { rate: 1.0, depth: 0.5, mix: 0.5 }
    }
}

struct ChorusSVoice {
    fx: ChorusS,
}

impl ModuleSpec for ElectraChorusSModule {
    fn name(&self) -> &'static str {
        "chorus S (Electra X)"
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
            Input::parameter("rate", self.rate, Combines::Adds).unit("Hz").range(0.0, 4.0).nudged_by(0.01),
            Input::parameter("depth", self.depth, Combines::Adds).range(0.0, 1.0),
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
        Each::<ChorusSVoice>::memory(voices) + voices * ChorusS::bytes(config.sample_rate as f32)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, move || ChorusSVoice { fx: ChorusS::new(rate) })
    }
}

impl Voice for ChorusSVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type M = ElectraChorusSModule;
        let [in_left, in_right] = inputs.stereo(M::AUDIO);
        let rate = inputs.mono(M::RATE);
        let depth = inputs.mono(M::DEPTH);
        let mix = inputs.mono(M::MIX);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let x = [in_left[at], in_right[at]];
            let [l, r] = self.fx.next(x, rate[at], depth[at], mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.fx.clear();
    }
}

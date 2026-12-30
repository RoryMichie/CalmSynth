//! The compressor (Electra X): Electra X's Compressor as its insert and master effects have it.
//! The arithmetic is calmsynth_dsp::electra::compressor, which says what was measured; here are
//! the module's ports.
//!
//! Tested in dsp/src/electra/compressor.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::compressor::Compressor;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Electra X's compressor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraCompressorModule {
    pub threshold: f32,
    pub attack: f32,
    pub release: f32,
    pub depth: f32,
    pub mix: f32,
}

impl ElectraCompressorModule {
    pub const AUDIO: usize = 0;
    pub const THRESHOLD: usize = 1;
    pub const ATTACK: usize = 2;
    pub const RELEASE: usize = 3;
    pub const DEPTH: usize = 4;
    pub const MIX: usize = 5;
}

impl Default for ElectraCompressorModule {
    fn default() -> Self {
        Self { threshold: 0.4, attack: 0.0, release: 0.25, depth: 1.0, mix: 1.0 }
    }
}

struct CompressorVoice {
    compressor: Compressor,
}

impl ModuleSpec for ElectraCompressorModule {
    fn name(&self) -> &'static str {
        "compressor (Electra X)"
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
            Input::parameter("threshold", self.threshold, Combines::Adds).range(0.0, 1.0),
            Input::parameter("attack", self.attack, Combines::Adds).range(0.0, 1.0),
            Input::parameter("release", self.release, Combines::Adds).range(0.0, 1.0),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<CompressorVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, move || CompressorVoice { compressor: Compressor::new(rate) })
    }
}

impl Voice for CompressorVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type C = ElectraCompressorModule;
        let [in_left, in_right] = inputs.stereo(C::AUDIO);
        let (threshold, attack, release, depth, mix) = (
            inputs.mono(C::THRESHOLD),
            inputs.mono(C::ATTACK),
            inputs.mono(C::RELEASE),
            inputs.mono(C::DEPTH),
            inputs.mono(C::MIX),
        );
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let [l, r] = self.compressor.next(
                [in_left[at], in_right[at]],
                [threshold[at], attack[at], release[at], depth[at]],
                mix[at],
            );
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.compressor.clear();
    }
}

//! The gated reverb (Electra X): Electra X's Reverb G. The arithmetic is
//! calmsynth_dsp::electra::gated, which says what was measured; here are the module's ports.
//!
//! Tested in dsp/src/electra/gated.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::gated::Gated;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Electra X's Reverb G.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraGatedModule {
    pub size: f32,
    pub start: f32,
    pub high_cut: f32,
    pub low_cut: f32,
    pub mix: f32,
}

impl ElectraGatedModule {
    pub const AUDIO: usize = 0;
    pub const SIZE: usize = 1;
    pub const START: usize = 2;
    pub const HIGH_CUT: usize = 3;
    pub const LOW_CUT: usize = 4;
    pub const MIX: usize = 5;
}

impl Default for ElectraGatedModule {
    fn default() -> Self {
        Self { size: 0.5, start: 0.5, high_cut: 3600.0, low_cut: 500.0, mix: 0.3 }
    }
}

struct GatedVoice {
    fx: Gated,
}

impl ModuleSpec for ElectraGatedModule {
    fn name(&self) -> &'static str {
        "gated reverb (Electra X)"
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
            Input::parameter("size", self.size, Combines::Adds).range(0.0, 1.0),
            Input::parameter("start", self.start, Combines::Adds).range(0.0, 1.0),
            Input::parameter("high cut", self.high_cut, Combines::Adds).unit("Hz").range(100.0, 60000.0).nudged_by(10.0),
            Input::parameter("low cut", self.low_cut, Combines::Adds).unit("Hz").range(0.0, 2100.0).nudged_by(5.0),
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
        Each::<GatedVoice>::memory(voices) + voices * Gated::bytes(config.sample_rate as f32)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, move || GatedVoice { fx: Gated::new(rate) })
    }
}

impl Voice for GatedVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type M = ElectraGatedModule;
        let [in_left, in_right] = inputs.stereo(M::AUDIO);
        let (size, start, high_cut, low_cut, mix) =
            (inputs.mono(M::SIZE), inputs.mono(M::START), inputs.mono(M::HIGH_CUT), inputs.mono(M::LOW_CUT), inputs.mono(M::MIX));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let [l, r] = self.fx.next([in_left[at], in_right[at]], size[at], start[at], high_cut[at], low_cut[at], mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.fx.clear();
    }
}

//! The pan (Electra X): Electra X's filter pan. The arithmetic is calmsynth_dsp::electra::stereo, which says
//! what was measured; here are the module's ports.
//!
//! Tested in dsp/src/electra/stereo.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::stereo::Pan;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};


/// Electra X's filter pan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraPanModule {
    pub pan: f32,
}

impl ElectraPanModule {
    pub const AUDIO: usize = 0;
    pub const PAN: usize = 1;
}

impl Default for ElectraPanModule {
    fn default() -> Self {
        Self { pan: 0.0 }
    }
}

struct PanVoice {
    fx: Pan,
}

impl ModuleSpec for ElectraPanModule {
    fn name(&self) -> &'static str {
        "pan (Electra X)"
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
            Input::parameter("pan", self.pan, Combines::Adds).range(-2.0, 2.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        // Each voice's filter is panned before the layer's amp, which each voice's envelope
        // moves: a pan for all voices would sum them there, and the amp after it with them.
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<PanVoice>::memory(voices) + voices * Pan::bytes(config.sample_rate as f32)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, move || PanVoice { fx: Pan::new(rate) })
    }
}

impl Voice for PanVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type M = ElectraPanModule;
        let [in_left, in_right] = inputs.stereo(M::AUDIO);
        let pan = inputs.mono(M::PAN);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let x = [in_left[at], in_right[at]];
            let [l, r] = self.fx.next(x, pan[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.fx.clear();
    }
}

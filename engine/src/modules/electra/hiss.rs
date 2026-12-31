//! The noise effect (Electra X): Electra X's Noise effect. The arithmetic is calmsynth_dsp::electra::hiss,
//! which says what was measured; here are the module's ports.
//!
//! Tested in dsp/src/electra/hiss.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::hiss::Hiss;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Electra X's Noise effect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraHissModule {
    pub pink: f32,
    pub white: f32,
    pub mix: f32,
}

impl ElectraHissModule {
    pub const AUDIO: usize = 0;
    pub const PINK: usize = 1;
    pub const WHITE: usize = 2;
    pub const MIX: usize = 3;
}

impl Default for ElectraHissModule {
    fn default() -> Self {
        Self { pink: 0.5, white: 0.5, mix: 1.0 }
    }
}

struct HissVoice {
    fx: Hiss,
}

impl ModuleSpec for ElectraHissModule {
    fn name(&self) -> &'static str {
        "noise effect (Electra X)"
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
            Input::parameter("pink", self.pink, Combines::Adds).range(0.0, 1.0),
            Input::parameter("white", self.white, Combines::Adds).range(0.0, 1.0),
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
        Each::<HissVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mut voice = 0;
        Each::build(numbering.count, || {
            let seed = (numbering.seed(voice) as u32) ^ numbering.module.wrapping_mul(0x9E37_79B9);
            voice += 1;
            HissVoice { fx: Hiss::new(seed) }
        })
    }
}

impl Voice for HissVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type M = ElectraHissModule;
        let [in_left, in_right] = inputs.stereo(M::AUDIO);
        let pink = inputs.mono(M::PINK);
        let white = inputs.mono(M::WHITE);
        let mix = inputs.mono(M::MIX);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let [l, r] = self.fx.next([in_left[at], in_right[at]], pink[at], white[at], mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.fx.clear();
    }
}

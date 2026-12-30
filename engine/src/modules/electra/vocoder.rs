//! The vocoder (Electra X): Electra X's Vocoder as its insert and master effects have it, the left
//! side the modulator and the right the carrier. The arithmetic is calmsynth_dsp::electra::vocoder,
//! which says what was measured; here are the module's ports.
//!
//! Tested in dsp/src/electra/vocoder.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::vocoder::Vocoder;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Electra X's vocoder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraVocoderModule {
    pub formant: f32,
    pub stereo: f32,
    pub mix: f32,
}

impl ElectraVocoderModule {
    pub const AUDIO: usize = 0;
    pub const FORMANT: usize = 1;
    pub const STEREO: usize = 2;
    pub const MIX: usize = 3;
}

impl Default for ElectraVocoderModule {
    fn default() -> Self {
        Self { formant: 0.5, stereo: 0.0, mix: 1.0 }
    }
}

struct VocoderVoice {
    vocoder: Box<Vocoder>,
}

impl ModuleSpec for ElectraVocoderModule {
    fn name(&self) -> &'static str {
        "vocoder (Electra X)"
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
            Input::parameter("formant", self.formant, Combines::Adds).range(0.0, 1.0),
            Input::parameter("stereo", self.stereo, Combines::Adds).range(0.0, 1.0),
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
        Each::<VocoderVoice>::memory(voices) + voices * size_of::<Vocoder>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, move || VocoderVoice { vocoder: Box::new(Vocoder::new(rate)) })
    }
}

impl Voice for VocoderVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type T = ElectraVocoderModule;
        let [in_left, in_right] = inputs.stereo(T::AUDIO);
        let (formant, stereo, mix) = (inputs.mono(T::FORMANT), inputs.mono(T::STEREO), inputs.mono(T::MIX));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            (left[at], right[at]) = self.vocoder.next(in_left[at], in_right[at], formant[at], stereo[at], mix[at]);
        }
    }

    fn ended(&mut self) {
        self.vocoder.clear();
    }
}

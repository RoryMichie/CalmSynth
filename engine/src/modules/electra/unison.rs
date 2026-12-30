//! The vibrato (Electra X): Electra X's Hyper Unison as its insert and master effects have it. The
//! arithmetic is calmsynth_dsp::electra::unison, which says what was measured; here are the
//! module's ports.
//!
//! Tested in dsp/src/electra/unison.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::unison::Unison;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Electra X's hyper unison.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraUnisonModule {
    pub voices: f32,
    pub depth: f32,
    pub rate: f32,
    pub width: f32,
    pub mix: f32,
}

impl ElectraUnisonModule {
    pub const AUDIO: usize = 0;
    pub const VOICES: usize = 1;
    pub const DEPTH: usize = 2;
    pub const RATE: usize = 3;
    pub const WIDTH: usize = 4;
    pub const MIX: usize = 5;
}

impl Default for ElectraUnisonModule {
    fn default() -> Self {
        Self { voices: 2.0, depth: 0.5, rate: 2.25, width: 0.5, mix: 1.0 }
    }
}

struct UnisonVoice {
    unison: Unison,
}

impl ModuleSpec for ElectraUnisonModule {
    fn name(&self) -> &'static str {
        "hyper unison (Electra X)"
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
            Input::parameter("voices", self.voices, Combines::Adds).range(1.0, 4.0).nudged_by(1.0),
            Input::parameter("depth", self.depth, Combines::Adds).range(0.0, 1.0),
            Input::parameter("rate", self.rate, Combines::Adds).unit("Hz").range(0.0, 10.0).nudged_by(0.05),
            Input::parameter("width", self.width, Combines::Adds).range(0.0, 1.0),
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
        Each::<UnisonVoice>::memory(voices) + voices * Unison::bytes(config.sample_rate as f32)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, move || UnisonVoice { unison: Unison::new(rate) })
    }
}

impl Voice for UnisonVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type F = ElectraUnisonModule;
        let [in_left, in_right] = inputs.stereo(F::AUDIO);
        let (voices, depth, rate) = (inputs.mono(F::VOICES), inputs.mono(F::DEPTH), inputs.mono(F::RATE));
        let (width, mix) = (inputs.mono(F::WIDTH), inputs.mono(F::MIX));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let count = libm::roundf(voices[at]).clamp(1.0, 4.0) as usize;
            let [l, r] = self.unison.next([in_left[at], in_right[at]], count, depth[at], rate[at], width[at], mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.unison.clear();
    }
}

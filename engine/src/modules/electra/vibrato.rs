//! The vibrato (Electra X): Electra X's Vibrato as its insert and master effects have it. The
//! arithmetic is calmsynth_dsp::electra::vibrato, which says what was measured; here are the
//! module's ports.
//!
//! Tested in dsp/src/electra/vibrato.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::vibrato::Vibrato;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Electra X's vibrato.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraVibratoModule {
    pub rate: f32,
    pub depth: f32,
    pub mix: f32,
}

impl ElectraVibratoModule {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const DEPTH: usize = 2;
    pub const MIX: usize = 3;
}

impl Default for ElectraVibratoModule {
    fn default() -> Self {
        Self { rate: 6.0, depth: 0.5, mix: 1.0 }
    }
}

struct VibratoVoice {
    vibrato: Vibrato,
}

impl ModuleSpec for ElectraVibratoModule {
    fn name(&self) -> &'static str {
        "vibrato (Electra X)"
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
            Input::parameter("rate", self.rate, Combines::Adds).unit("Hz").range(0.0, 25.0).nudged_by(0.1),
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
        Each::<VibratoVoice>::memory(voices) + voices * Vibrato::bytes(config.sample_rate as f32)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, move || VibratoVoice { vibrato: Vibrato::new(rate) })
    }
}

impl Voice for VibratoVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type F = ElectraVibratoModule;
        let [in_left, in_right] = inputs.stereo(F::AUDIO);
        let (rate, depth, mix) = (inputs.mono(F::RATE), inputs.mono(F::DEPTH), inputs.mono(F::MIX));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let [l, r] = self.vibrato.next([in_left[at], in_right[at]], rate[at], depth[at], mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.vibrato.clear();
    }
}

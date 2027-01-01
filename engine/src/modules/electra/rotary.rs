//! The vibrato (Electra X): Electra X's Rotary as its insert and master effects have it. The
//! arithmetic is calmsynth_dsp::electra::rotary, which says what was measured; here are the
//! module's ports.
//!
//! Tested in dsp/src/electra/rotary.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::rotary::Rotary;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Electra X's rotary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraRotaryModule {
    pub speed: f32,
    pub depth: f32,
    pub wobble_rate: f32,
    pub wobble: f32,
    pub mix: f32,
}

impl ElectraRotaryModule {
    pub const AUDIO: usize = 0;
    pub const SPEED: usize = 1;
    pub const DEPTH: usize = 2;
    pub const WOBBLE_RATE: usize = 3;
    pub const WOBBLE: usize = 4;
    pub const MIX: usize = 5;
}

impl Default for ElectraRotaryModule {
    fn default() -> Self {
        Self { speed: 4.6, depth: 0.5, wobble_rate: 0.125, wobble: 0.0, mix: 1.0 }
    }
}

struct RotaryVoice {
    rotary: Rotary,
}

impl ModuleSpec for ElectraRotaryModule {
    fn name(&self) -> &'static str {
        "rotary (Electra X)"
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
            Input::parameter("speed", self.speed, Combines::Adds).unit("Hz").range(0.0, 40.0).nudged_by(0.1),
            Input::parameter("depth", self.depth, Combines::Adds).range(0.0, 1.0),
            Input::parameter("wobble rate", self.wobble_rate, Combines::Adds).unit("Hz").range(0.0, 2.0).nudged_by(0.005),
            Input::parameter("wobble", self.wobble, Combines::Adds).range(0.0, 1.0),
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
        Each::<RotaryVoice>::memory(voices) + voices * Rotary::bytes(config.sample_rate as f32)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, move || RotaryVoice { rotary: Rotary::new(rate) })
    }
}

impl Voice for RotaryVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type F = ElectraRotaryModule;
        let [in_left, in_right] = inputs.stereo(F::AUDIO);
        let (speed, depth, mix) = (inputs.mono(F::SPEED), inputs.mono(F::DEPTH), inputs.mono(F::MIX));
        let (wobble_rate, wobble) = (inputs.mono(F::WOBBLE_RATE), inputs.mono(F::WOBBLE));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let [l, r] = self.rotary.next([in_left[at], in_right[at]], speed[at], depth[at], wobble_rate[at], wobble[at], mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.rotary.clear();
    }
}

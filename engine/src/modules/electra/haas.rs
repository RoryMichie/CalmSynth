//! The haas (Electra X): Electra X's Haas Effect. The arithmetic is calmsynth_dsp::electra::stereo, which says
//! what was measured; here are the module's ports.
//!
//! Tested in dsp/src/electra/stereo.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::stereo::Haas;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const SIDE_OPTIONS: &[&str] = &["left", "right"];

/// Electra X's Haas Effect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraHaasModule {
    pub time: f32,
    pub mix: f32,
    pub side: usize,
}

impl ElectraHaasModule {
    pub const AUDIO: usize = 0;
    pub const TIME: usize = 1;
    pub const MIX: usize = 2;
}

impl Default for ElectraHaasModule {
    fn default() -> Self {
        Self { time: 0.02, mix: 1.0, side: 0 }
    }
}

struct HaasVoice {
    fx: Haas,
    side: usize,
}

impl ModuleSpec for ElectraHaasModule {
    fn name(&self) -> &'static str {
        "haas (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting { category: "", name: "side", value: SettingValue::Choice { chosen: self.side, options: SIDE_OPTIONS } },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "side" => changed.side = change.choice(SIDE_OPTIONS)?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("time", self.time, Combines::Adds).unit("s").range(0.0, 0.04).nudged_by(0.001),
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
        Each::<HaasVoice>::memory(voices) + voices * Haas::bytes(config.sample_rate as f32)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        let side = self.side;
        Each::build(numbering.count, move || HaasVoice { fx: Haas::new(rate), side })
    }
}

impl Voice for HaasVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type M = ElectraHaasModule;
        let [in_left, in_right] = inputs.stereo(M::AUDIO);
        let time = inputs.mono(M::TIME);
        let mix = inputs.mono(M::MIX);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let x = [in_left[at], in_right[at]];
            let [l, r] = self.fx.next(x, time[at], self.side == 1, mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.fx.clear();
    }
}

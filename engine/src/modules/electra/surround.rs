//! The surround (Electra X): Electra X's Surround, Surround 2, and Stereo Widener. The arithmetic
//! is calmsynth_dsp::electra::surround, which says what was measured; here are the module's ports.
//!
//! Tested in dsp/src/electra/surround.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::surround::{Kind, Surround};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const TYPES: &[&str] = &["surround", "turning", "widener"];

/// Electra X's Surround, Surround 2, and Stereo Widener.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraSurroundModule {
    pub kind: usize,
    pub place: f32,
    pub rate: f32,
    pub mix: f32,
}

impl ElectraSurroundModule {
    pub const AUDIO: usize = 0;
    pub const PLACE: usize = 1;
    pub const RATE: usize = 2;
    pub const MIX: usize = 3;
}

impl Default for ElectraSurroundModule {
    fn default() -> Self {
        Self { kind: 0, place: 0.5, rate: 1.0, mix: 1.0 }
    }
}

struct SurroundVoice {
    kind: Kind,
    fx: Surround,
}

impl ModuleSpec for ElectraSurroundModule {
    fn name(&self) -> &'static str {
        "surround (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting { category: "", name: "type", value: SettingValue::Choice { chosen: self.kind, options: TYPES } }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "type" => changed.kind = change.choice(TYPES)?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("place", self.place, Combines::Adds).range(0.0, 1.0),
            Input::parameter("rate", self.rate, Combines::Adds).unit("Hz").range(0.0, 12.0).nudged_by(0.05),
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
        Each::<SurroundVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        let kind = [Kind::Still, Kind::Turning, Kind::Widener][self.kind.min(2)];
        Each::build(numbering.count, move || SurroundVoice { kind, fx: Surround::new(rate) })
    }
}

impl Voice for SurroundVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type M = ElectraSurroundModule;
        let [in_left, in_right] = inputs.stereo(M::AUDIO);
        let (place, rate, mix) = (inputs.mono(M::PLACE), inputs.mono(M::RATE), inputs.mono(M::MIX));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let [l, r] = self.fx.next([in_left[at], in_right[at]], self.kind, place[at], rate[at], mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.fx.clear();
    }
}

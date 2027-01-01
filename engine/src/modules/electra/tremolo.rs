//! The tremolo (Electra X): Electra X's two Tremolos. The arithmetic is calmsynth_dsp::electra::tremolo, which says
//! what was measured; here are the module's ports.
//!
//! Tested in dsp/src/electra/tremolo.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::tremolo::Tremolo;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const SIDES_OPTIONS: &[&str] = &["together", "opposite"];

/// Electra X's two Tremolos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraTremoloModule {
    pub rate: f32,
    pub mix: f32,
    pub sides: usize,
}

impl ElectraTremoloModule {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const MIX: usize = 2;
}

impl Default for ElectraTremoloModule {
    fn default() -> Self {
        Self { rate: 6.0, mix: 1.0, sides: 0 }
    }
}

struct TremoloVoice {
    fx: Tremolo,
    sides: usize,
}

impl ModuleSpec for ElectraTremoloModule {
    fn name(&self) -> &'static str {
        "tremolo (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting { category: "", name: "sides", value: SettingValue::Choice { chosen: self.sides, options: SIDES_OPTIONS } },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "sides" => changed.sides = change.choice(SIDES_OPTIONS)?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("rate", self.rate, Combines::Adds).unit("Hz").range(0.1, 30.0).nudged_by(0.1),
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
        Each::<TremoloVoice>::memory(voices) + voices * Tremolo::bytes(config.sample_rate as f32)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        let sides = self.sides;
        Each::build(numbering.count, move || TremoloVoice { fx: Tremolo::new(rate), sides })
    }
}

impl Voice for TremoloVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type M = ElectraTremoloModule;
        let [in_left, in_right] = inputs.stereo(M::AUDIO);
        let rate = inputs.mono(M::RATE);
        let mix = inputs.mono(M::MIX);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let x = [in_left[at], in_right[at]];
            let [l, r] = self.fx.next(x, rate[at], self.sides == 1, mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.fx.clear();
    }
}

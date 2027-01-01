//! The EQ (Electra X): Electra X's master EQ and sound modes, and its Equalizer effect, the same
//! EQ with its mid band's frequency on a control of its own. The arithmetic is
//! calmsynth_dsp::electra::eq, which says what was measured; here are the module's ports.
//!
//! Tested in dsp/src/electra/eq.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::eq::{ElectraEq, MODE_NAMES};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Electra X's EQ and sound mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraEqModule {
    pub mode: usize,
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    pub place: f32,
}

impl ElectraEqModule {
    pub const AUDIO: usize = 0;
    pub const LOW: usize = 1;
    pub const MID: usize = 2;
    pub const HIGH: usize = 3;
    pub const PLACE: usize = 4;
}

impl Default for ElectraEqModule {
    fn default() -> Self {
        Self { mode: 0, low: 0.5, mid: 0.5, high: 0.5, place: 0.5 }
    }
}

struct EqVoice {
    eq: ElectraEq,
}

impl ModuleSpec for ElectraEqModule {
    fn name(&self) -> &'static str {
        "EQ (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting { category: "", name: "sound mode", value: SettingValue::Choice { chosen: self.mode, options: &MODE_NAMES } }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "sound mode" => changed.mode = change.choice(&MODE_NAMES)?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("low", self.low, Combines::Adds).range(0.0, 1.0),
            Input::parameter("mid", self.mid, Combines::Adds).range(0.0, 1.0),
            Input::parameter("high", self.high, Combines::Adds).range(0.0, 1.0),
            Input::parameter("mid frequency", self.place, Combines::Adds).range(0.0, 1.0),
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
        Each::<EqVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (rate, mode) = (config.sample_rate as f32, self.mode);
        Each::build(numbering.count, move || EqVoice { eq: ElectraEq::new(rate, mode) })
    }
}

impl Voice for EqVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type E = ElectraEqModule;
        let [in_left, in_right] = inputs.stereo(E::AUDIO);
        let (low, mid, high) = (inputs.mono(E::LOW), inputs.mono(E::MID), inputs.mono(E::HIGH));
        let place = inputs.mono(E::PLACE);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let [l, r] = self.eq.next_placed([in_left[at], in_right[at]], low[at], mid[at], place[at], high[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.eq.clear();
    }
}

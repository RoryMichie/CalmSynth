//! The saturate (Electra X): Electra X's Saturate. The arithmetic is calmsynth_dsp::electra::saturate, which says
//! what was measured; here are the module's ports.
//!
//! Tested in dsp/src/electra/saturate.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::saturate::{Curve, Saturate};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Its types: Electra's Saturate (52), Soft Clip (53), Hard Clip (54), Rectify (55), Bitcrush (56),
/// and Degrader (63).
const TYPE_OPTIONS: &[&str] = &["saturate", "soft clip", "hard clip", "rectify", "bitcrush", "degrader"];


/// Electra X's Saturate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraSaturateModule {
    pub drive: f32,
    pub mix: f32,
    pub kind: usize,
}

impl ElectraSaturateModule {
    pub const AUDIO: usize = 0;
    pub const DRIVE: usize = 1;
    pub const MIX: usize = 2;
}

impl Default for ElectraSaturateModule {
    fn default() -> Self {
        Self { drive: 0.5, mix: 1.0, kind: 0 }
    }
}

struct SaturateVoice {
    fx: Saturate,
    curve: Curve,
}

impl ModuleSpec for ElectraSaturateModule {
    fn name(&self) -> &'static str {
        "saturate (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting { category: "", name: "type", value: SettingValue::Choice { chosen: self.kind, options: TYPE_OPTIONS } }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "type" => changed.kind = change.choice(TYPE_OPTIONS)?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("drive", self.drive, Combines::Adds).range(0.0, 1.0),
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
        Each::<SaturateVoice>::memory(voices) + voices * Saturate::bytes(config.sample_rate as f32)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        let curve = [Curve::Saturate, Curve::Soft, Curve::Hard, Curve::Rectify, Curve::Bitcrush, Curve::Degrader][self.kind.min(5)];
        Each::build(numbering.count, move || SaturateVoice { fx: Saturate::new(rate), curve })
    }
}

impl Voice for SaturateVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type M = ElectraSaturateModule;
        let [in_left, in_right] = inputs.stereo(M::AUDIO);
        let drive = inputs.mono(M::DRIVE);
        let mix = inputs.mono(M::MIX);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let x = [in_left[at], in_right[at]];
            let [l, r] = self.fx.next_curve(self.curve, x, drive[at], mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.fx.clear();
    }
}

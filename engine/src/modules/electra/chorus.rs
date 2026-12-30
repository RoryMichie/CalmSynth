//! The chorus (Electra X): Electra X's choruses as its insert and master effects have them. The
//! arithmetic is calmsynth_dsp::electra::chorus, which says what was measured; here are the
//! module's ports.
//!
//! Tested in dsp/src/electra/chorus.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::chorus::{Chorus, ChorusWide, Ensemble};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const KINDS: &[&str] = &["wide", "ensemble", "chorus"];

/// Electra X's chorus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraChorusModule {
    pub kind: usize,
    pub rate: f32,
    pub depth: f32,
    pub feedback: f32,
    pub mix: f32,
}

impl ElectraChorusModule {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const DEPTH: usize = 2;
    pub const FEEDBACK: usize = 3;
    pub const MIX: usize = 4;
}

impl Default for ElectraChorusModule {
    fn default() -> Self {
        Self { kind: 0, rate: 1.0, depth: 0.5, feedback: 0.35, mix: 0.5 }
    }
}

struct ChorusVoice {
    kind: usize,
    wide: ChorusWide,
    ensemble: Ensemble,
    chorus: Chorus,
}

impl ModuleSpec for ElectraChorusModule {
    fn name(&self) -> &'static str {
        "chorus (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting { category: "", name: "type", value: SettingValue::Choice { chosen: self.kind, options: KINDS } }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "type" => changed.kind = change.choice(KINDS)?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("rate", self.rate, Combines::Adds).unit("Hz").range(0.0, 20.0).nudged_by(0.05),
            Input::parameter("depth", self.depth, Combines::Adds).range(0.0, 1.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-0.95, 0.95),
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
        let rate = config.sample_rate as f32;
        Each::<ChorusVoice>::memory(voices) + voices * (ChorusWide::bytes(rate) + Ensemble::bytes(rate) + Chorus::bytes(rate))
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        let kind = self.kind;
        Each::build(numbering.count, move || ChorusVoice {
            kind,
            wide: ChorusWide::new(rate),
            ensemble: Ensemble::new(rate),
            chorus: Chorus::new(rate),
        })
    }
}

impl Voice for ChorusVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type C = ElectraChorusModule;
        let [in_left, in_right] = inputs.stereo(C::AUDIO);
        let (rate, depth, feedback, mix) =
            (inputs.mono(C::RATE), inputs.mono(C::DEPTH), inputs.mono(C::FEEDBACK), inputs.mono(C::MIX));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let x = [in_left[at], in_right[at]];
            let [l, r] = if self.kind == 1 {
                self.ensemble.next(x, rate[at], depth[at], mix[at])
            } else if self.kind == 2 {
                self.chorus.next(x, rate[at], depth[at], mix[at])
            } else {
                self.wide.next(x, rate[at], depth[at], feedback[at], mix[at])
            };
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.wide.clear();
        self.ensemble.clear();
        self.chorus.clear();
    }
}

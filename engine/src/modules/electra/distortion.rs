//! The distortion (Electra X): Electra X's filter distortion, a waveshaper of its types, Tube,
//! Soft, Fuzz, Asym, Crush, the shapers, Selfsync, Degrade, the two noises, and Scream, at its
//! drive. The arithmetic is
//! calmsynth_dsp::electra::drive, which says what was measured; here are the module's ports.
//! Electra puts one after each filter, and a DC blocker after it.
//!
//! Tested in dsp/src/electra/drive.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::drive::{DcBlock, Distorter, Kind};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const TYPES: &[&str] = &[
    "off",
    "tube",
    "soft",
    "fuzz",
    "asym",
    "crush",
    "shape sine",
    "shape tri",
    "shape asym",
    "shape pulse",
    "shape warp",
    "shape half",
    "shape zap",
    "shape sym",
    "selfsync",
    "degrade",
    "noise",
    "noise RM",
    "scream",
];

/// Electra X's distortion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraDistortion {
    pub kind: usize,
    pub drive: f32,
}

impl ElectraDistortion {
    pub const AUDIO: usize = 0;
    pub const DRIVE: usize = 1;
}

impl Default for ElectraDistortion {
    fn default() -> Self {
        Self { kind: 2, drive: 0.5 }
    }
}

struct DistortionVoice {
    kind: Kind,
    /// A side each, for the types that keep a state.
    sides: [Distorter; 2],
    /// Electra's DC blocker after it, a side each.
    blocks: [DcBlock; 2],
}

impl ModuleSpec for ElectraDistortion {
    fn name(&self) -> &'static str {
        "distortion (Electra X)"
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
        vec![Input::audio("audio"), Input::parameter("drive", self.drive, Combines::Adds).range(0.0, 1.0)]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<DistortionVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let kind = Kind::ALL[self.kind.min(Kind::ALL.len() - 1)];
        let block = DcBlock::new(config.sample_rate);
        let mut voice = 0;
        Each::build(numbering.count, || {
            let seed = (numbering.seed(voice) as u32) ^ numbering.module.wrapping_mul(0x9E37_79B9);
            voice += 1;
            let sides = [Distorter::new(config.sample_rate, seed), Distorter::new(config.sample_rate, seed.rotate_left(16) ^ 0x5bd1_e995)];
            DistortionVoice { kind, sides, blocks: [block; 2] }
        })
    }
}

impl Voice for DistortionVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type D = ElectraDistortion;
        let [in_left, in_right] = inputs.stereo(D::AUDIO);
        let drive = inputs.mono(D::DRIVE);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            left[at] = self.blocks[0].next(self.sides[0].next(self.kind, drive[at], in_left[at]));
            right[at] = self.blocks[1].next(self.sides[1].next(self.kind, drive[at], in_right[at]));
        }
    }

    fn ended(&mut self) {
        for b in &mut self.blocks {
            b.reset();
        }
        for s in &mut self.sides {
            s.reset();
        }
    }
}

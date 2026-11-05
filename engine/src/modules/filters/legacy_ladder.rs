//! The legacy ladder: Surge XT's "Lowpass - Legacy Ladder" (fut_lpmoog), the Moog-style ladder
//! Surge has had since it was first open sourced: four one-pole stages, the first soft-clipped,
//! fed back from the last, taken after the first, second, third, or fourth stage for 6 to 24 dB an
//! octave. The arithmetic is calmsynth_dsp::surge::ladders; it runs as every Surge filter here
//! runs (sxt_filter.rs): at twice the rate between Surge's halfbands, its coefficients once every
//! 32 samples counted from the voice, eased across each block.
//!
//! The controls, for the importer: cutoff in semitones from 440 Hz, Surge's cutoff; key tracking a
//! share of the note's distance from the A at 440 Hz, Surge's keytrack (an importer adds keytrack ×
//! (69 − root key) semitones to the cutoff); resonance 0 to 1, Surge's 0% to 100%; the slope Surge's
//! subtype, 0 for 6 dB to 3 for 24 dB.
//!
//! Tested in calmsynth_dsp::surge::ladders, and in testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::ladders::LegacyLadder as Design;

use calmsynth_dsp::surge::filter_types::Model;

use super::surge_unit::{AUDIO, CUTOFF, RESONANCE, UnitVoice, unit_inputs};
use super::tracking_setting;
use crate::document::EditError;
use crate::module::{Each, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Its slopes, Surge's subtypes in order.
const SLOPES: &[&str] = &["6 dB", "12 dB", "18 dB", "24 dB"];

/// Surge's legacy ladder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LegacyLadder {
    /// Surge's subtype: the stage heard, 0 for 6 dB to 3 for 24 dB.
    pub subtype: usize,
    /// Semitones from 440 Hz.
    pub cutoff: f32,
    pub resonance: f32,
    pub tracking: f64,
}

impl LegacyLadder {
    pub const AUDIO: usize = AUDIO;
    pub const CUTOFF: usize = CUTOFF;
    pub const RESONANCE: usize = RESONANCE;
}

impl Default for LegacyLadder {
    /// 24 dB, at Surge's default cutoff, 523 Hz, without resonance.
    fn default() -> Self {
        Self { subtype: 3, cutoff: 3.0, resonance: 0.0, tracking: 0.0 }
    }
}

impl LegacyLadder {
    fn unit_model(&self) -> Model {
        Model::LegacyLadder(Design { subtype: self.subtype.min(3) })
    }
}

impl ModuleSpec for LegacyLadder {
    fn name(&self) -> &'static str {
        "filters/surge xt/legacy ladder"
    }

    fn short_name(&self) -> &'static str {
        "legacy ladder"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "slope",
                value: SettingValue::Choice { chosen: self.subtype.min(3), options: SLOPES },
            },
            tracking_setting(self.tracking),
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "slope" => changed.subtype = change.choice(SLOPES)?,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        unit_inputs(self.cutoff, self.resonance, self.tracking)
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        UnitVoice::memory(self.unit_model(), voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let model = self.unit_model();
        Each::build(numbering.count, || UnitVoice::new(model, None, config))
    }
}

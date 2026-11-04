//! The SXT sample and hold: Surge XT's "Effect - Sample & Hold" (fut_SNH), a filter slot that
//! takes a sample of the sound at the rate its cutoff sets and holds it until the next, its
//! resonance feeding what it holds back against what it takes, all through a soft clip: a
//! sample-rate reducer with a pitch. The arithmetic is calmsynth_dsp::surge::comb; it runs as every
//! Surge filter here runs (sxt_filter.rs): at twice the rate between Surge's halfbands, its
//! coefficients once every 32 samples counted from the voice, eased across each block.
//!
//! The controls are named as Surge names them, for the importer: cutoff in semitones from 440 Hz,
//! Surge's cutoff, which is how many samples a second it takes; key tracking a share of the note's
//! distance from the A at 440 Hz, Surge's keytrack (an importer adds keytrack × (69 − root key)
//! semitones to the cutoff); resonance, Surge's 0% to 100% as 0 to 1, how much of what it holds is
//! taken away from each new sample.
//!
//! Tested in calmsynth_dsp::surge::comb, and in testing/tests/surge.rs.

use std::sync::Arc;


use calmsynth_dsp::surge::filter_types::Model;

use super::surge_unit::{AUDIO, CUTOFF, RESONANCE, UnitVoice, unit_inputs};
use super::tracking_setting;
use crate::document::EditError;
use crate::module::{Each, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::settings::{Setting, SettingChange};

/// Surge's sample and hold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeSampleAndHold {
    /// Semitones from 440 Hz: the rate it takes samples at.
    pub cutoff: f32,
    pub resonance: f32,
    pub tracking: f64,
}

impl SurgeSampleAndHold {
    pub const AUDIO: usize = AUDIO;
    pub const CUTOFF: usize = CUTOFF;
    pub const RESONANCE: usize = RESONANCE;
}

impl Default for SurgeSampleAndHold {
    /// Taking samples at 3520 Hz, three octaves above 440, where it is plainly heard; no resonance,
    /// and with key tracking at 1, so the steps follow the note.
    fn default() -> Self {
        Self { cutoff: 36.0, resonance: 0.0, tracking: 1.0 }
    }
}

impl SurgeSampleAndHold {
    fn unit_model(&self) -> Model {
        Model::SampleAndHold
    }
}

impl ModuleSpec for SurgeSampleAndHold {
    fn name(&self) -> &'static str {
        "SXT sample and hold"
    }

    fn short_name(&self) -> &'static str {
        "SXT hold"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![tracking_setting(self.tracking)]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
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
        Each::build(numbering.count, || UnitVoice::new(model, None, config.sample_rate))
    }
}

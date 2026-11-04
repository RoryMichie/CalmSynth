//! The SXT comb: Surge XT's "Effect - Comb +" and "Comb -" (fut_comb_pos, fut_comb_neg), a delay
//! line a period of the cutoff long, read between samples by Surge's windowed sinc and fed back
//! into itself through a soft clip, positively (peaks at the cutoff and its harmonics) or
//! negatively (peaks an octave down, at the odd harmonics of half the cutoff), heard half and half
//! with the input or wet alone. The arithmetic is calmsynth_dsp::surge::comb; it runs as every
//! Surge filter here runs (sxt_filter.rs): at twice the rate between Surge's halfbands, its
//! coefficients once every 32 samples counted from the voice, eased across each block.
//!
//! The controls, for the importer: cutoff in semitones from 440 Hz, Surge's cutoff (the delay held
//! from 12 to 4084 samples at the twice rate, so its lowest pitch is about 24 Hz at a 48 kHz host);
//! key tracking a share of the note's distance from the A at 440 Hz, Surge's keytrack (an importer
//! adds keytrack × (69 − root key) semitones to the cutoff); resonance 0 to 1, Surge's 0% to 100%,
//! the feedback. Surge's type is the feedback, + positive and - negative; its subtype the mix, 50%
//! or 100% wet. Legacy tuning is Surge's patch-wide "correctlyTunedCombFilter" off, which patches
//! saved before streaming revision 14 (Surge 1.8) have unless told otherwise.
//!
//! Tested in calmsynth_dsp::surge::comb, and in testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::comb::Comb as Design;

use calmsynth_dsp::surge::filter_types::Model;

use super::surge_unit::{AUDIO, CUTOFF, RESONANCE, UnitVoice, unit_inputs};
use super::tracking_setting;
use crate::document::EditError;
use crate::module::{Each, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::settings::{Setting, SettingChange, SettingValue};

const FEEDBACKS: &[&str] = &["positive", "negative"];
const MIXES: &[&str] = &["50% wet", "100% wet"];

/// Surge's comb filters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeComb {
    pub negative: bool,
    pub all_wet: bool,
    pub legacy_tuning: bool,
    /// Semitones from 440 Hz.
    pub cutoff: f32,
    pub resonance: f32,
    pub tracking: f64,
}

impl SurgeComb {
    pub const AUDIO: usize = AUDIO;
    pub const CUTOFF: usize = CUTOFF;
    pub const RESONANCE: usize = RESONANCE;
}

impl Default for SurgeComb {
    /// Comb +, half wet, tuned as Surge tunes it now, at Surge's default cutoff, 523 Hz; its
    /// resonance at half, so that it is heard as a comb.
    fn default() -> Self {
        Self { negative: false, all_wet: false, legacy_tuning: false, cutoff: 3.0, resonance: 0.5, tracking: 0.0 }
    }
}

impl SurgeComb {
    fn unit_model(&self) -> Model {
        Model::Comb(Design { negative: self.negative, all_wet: self.all_wet, legacy_tuning: self.legacy_tuning })
    }
}

impl ModuleSpec for SurgeComb {
    fn name(&self) -> &'static str {
        "SXT comb"
    }

    fn short_name(&self) -> &'static str {
        "SXT comb"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "feedback",
                value: SettingValue::Choice { chosen: usize::from(self.negative), options: FEEDBACKS },
            },
            Setting {
                category: "",
                name: "mix",
                value: SettingValue::Choice { chosen: usize::from(self.all_wet), options: MIXES },
            },
            Setting { category: "", name: "legacy tuning", value: SettingValue::Switch(self.legacy_tuning) },
            tracking_setting(self.tracking),
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "feedback" => changed.negative = change.choice(FEEDBACKS)? == 1,
            "mix" => changed.all_wet = change.choice(MIXES)? == 1,
            "legacy tuning" => changed.legacy_tuning = change.switch()?,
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

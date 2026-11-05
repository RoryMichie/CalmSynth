//! The Cytomic state variable filters, ported from Surge XT's sst-filters: two modules, as Surge
//! has two entries, sharing calmsynth_dsp::surge::cytomic.
//!
//! * The fast SVF filter, Surge's "Fast SVF" under Multi (fut_cytomic_svf), Andrew Simper's
//!   trapezoidal state variable filter, its subtypes a response: low pass, high pass, band pass,
//!   notch, peak, allpass, and the bell, low shelf, and high shelf that sst-filters has and
//!   Surge's synth does not offer, with a gain input for those three.
//! * The cascade SVF filter, Surge's "Cascade SVF" under each of its low pass, high pass, band
//!   pass, and notch menus and its effects for the peak and allpass (fut_cytomic_cascade_lp, _hp,
//!   _bp, _n, _pk, _ap): one filter read six ways, so one module with a response; its subtypes
//!   driven and, for the low pass only, compensated, as two switches.
//!
//! Each runs at twice the host's rate with Surge's coefficient smoothing (super::surge_unit).
//!
//! For the importer (cutoff, resonance, and key tracking as super::surge_unit says).
//! The fast SVF's response is its subtype 0
//! to 5 in order (6 to 8 are not Surge's synth's). The cascade's response is its type in the
//! order lp, hp, bp, n, pk, ap; its subtype s is driven s & 1 and compensated s & 2. Key tracking
//!
//! Tested in dsp/src/surge/cytomic.rs and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::cytomic::{CascadeMode, CascadeSetup, SvfMode};
use calmsynth_dsp::surge::filter_types::Model;

use super::surge_unit::{UnitVoice, unit_inputs, unit_tracking};
use crate::document::EditError;
use crate::module::{Combines, Each, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::settings::{Setting, SettingChange, SettingValue};

pub const FAST_SVF_RESPONSES: &[&str] =
    &["low pass", "high pass", "band pass", "notch", "peak", "allpass", "bell", "low shelf", "high shelf"];
pub const CASCADE_SVF_RESPONSES: &[&str] = &["low pass", "high pass", "band pass", "notch", "peak", "allpass"];

/// The bell and shelves' gain in dB as Simper's amplitude A, whose square is the gain.
fn amplitude_of(db: f32) -> f32 {
    libm::powf(10.0, db.clamp(-60.0, 60.0) / 40.0)
}

/// The fast SVF: a new one is a low pass at Surge's 3 semitones above 440 Hz (523 Hz) without resonance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FastSvfFilter {
    pub response: usize,
    pub cutoff: f32,
    pub resonance: f32,
    /// The bell and shelves' gain, in dB.
    pub gain: f32,
    pub tracking: f64,
}

impl Default for FastSvfFilter {
    fn default() -> Self {
        Self { response: 0, cutoff: 3.0, resonance: 0.0, gain: 0.0, tracking: 0.0 }
    }
}

impl FastSvfFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const RESONANCE: usize = 2;
    pub const GAIN: usize = 3;

    pub fn mode(&self) -> SvfMode {
        use SvfMode::*;
        [LowPass, HighPass, BandPass, Notch, Peak, AllPass, Bell, LowShelf, HighShelf][self.response.min(8)]
    }
}

impl ModuleSpec for FastSvfFilter {
    fn name(&self) -> &'static str {
        "filters/surge xt/fast svf"
    }

    fn short_name(&self) -> &'static str {
        "fast SVF"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice { chosen: self.response.min(8), options: FAST_SVF_RESPONSES },
            },
            unit_tracking(self.tracking),
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "response" => changed.response = change.choice(FAST_SVF_RESPONSES)?,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = unit_inputs(self.cutoff, self.resonance, self.tracking);
        inputs.push(
            Input::parameter("gain", self.gain, Combines::Adds)
                .unit("dB")
                .range(-24.0, 24.0)
                .depth(-6.0, 6.0)
                .nudged_by(1.0)
                .used(self.response >= 6),
        );
        inputs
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
        UnitVoice::memory(Model::FastSvf(self.mode()), voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mode = self.mode();
        Each::build(numbering.count, || {
            UnitVoice::new(Model::FastSvf(mode), Some(amplitude_of), config)
        })
    }
}

/// The cascade SVF: a new one is a low pass, neither driven nor compensated, at Surge's 3 semitones above 440 Hz (523 Hz)
/// without resonance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CascadeSvfFilter {
    pub response: usize,
    pub driven: bool,
    pub compensated: bool,
    pub cutoff: f32,
    pub resonance: f32,
    pub tracking: f64,
}

impl Default for CascadeSvfFilter {
    fn default() -> Self {
        Self { response: 0, driven: false, compensated: false, cutoff: 3.0, resonance: 0.0, tracking: 0.0 }
    }
}

impl CascadeSvfFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const RESONANCE: usize = 2;

    pub fn setup(&self) -> CascadeSetup {
        use CascadeMode::*;
        let mode = [LowPass, HighPass, BandPass, Notch, Peak, AllPass][self.response.min(5)];
        CascadeSetup { mode, driven: self.driven, compensated: self.compensated && mode == LowPass }
    }
}

impl ModuleSpec for CascadeSvfFilter {
    fn name(&self) -> &'static str {
        "filters/surge xt/cascade svf"
    }

    fn short_name(&self) -> &'static str {
        "cascade SVF"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice { chosen: self.response.min(5), options: CASCADE_SVF_RESPONSES },
            },
            Setting { category: "", name: "driven", value: SettingValue::Switch(self.driven) },
            Setting { category: "", name: "compensated", value: SettingValue::Switch(self.compensated) },
            unit_tracking(self.tracking),
        ]
    }

    /// Only the low pass is compensated.
    fn unused_settings(&self) -> Vec<&'static str> {
        if self.response == 0 { Vec::new() } else { vec!["compensated"] }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "response" => changed.response = change.choice(CASCADE_SVF_RESPONSES)?,
            "driven" => changed.driven = change.switch()?,
            "compensated" => changed.compensated = change.switch()?,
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
        UnitVoice::memory(Model::CascadeSvf(self.setup()), voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let setup = self.setup();
        Each::build(numbering.count, || UnitVoice::new(Model::CascadeSvf(setup), None, config))
    }
}

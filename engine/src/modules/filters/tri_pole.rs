//! The tri-pole filter, ported from Surge XT's sst-filters TriPoleFilter.h (Surge's "Tri-pole"
//! under Multi, fut_tripole): an emulation of Ian Fritz's Threeler, three one-pole stages, low or
//! high pass each, in a resonant loop. The arithmetic is calmsynth_dsp::surge::tripole. Surge's
//! twelve subtypes are a mode and an output packed together; here they are two settings, the
//! mode (low-low-low, low-high-low, high-low-high, high-high-high) and the stage it is heard
//! after.
//!
//! It runs at twice the host's rate with Surge's coefficient smoothing (super::surge_unit).
//!
//! For the importer: the cutoff is hertz, Surge's cutoff c in semitones from 440 Hz being
//! 440 * 2^(c / 12); the resonance is Surge's, 0 to 1. Surge's subtype s is mode s % 4 and output
//! s / 4 + 1. Key tracking is Surge's keytrack about A 440.
//!
//! Tested in dsp/src/surge/tripole.rs and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::tripole::{TriPoleMode, TriPoleSetup, TriPoleState};

use super::surge_unit::UnitVoice;
use super::{analog_inputs, tracking_setting};
use crate::document::EditError;
use crate::module::{Each, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::settings::{Setting, SettingChange, SettingValue};

pub const TRI_POLE_MODES: &[&str] = &["low low low", "low high low", "high low high", "high high high"];
pub const TRI_POLE_OUTPUTS: &[&str] = &["first", "second", "third"];

/// A tri-pole: a new one is low-low-low heard after the third stage, at Surge's 523 Hz without
/// resonance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TriPoleFilter {
    pub mode: usize,
    /// The stage it is heard after, 0 to 2.
    pub output: usize,
    pub cutoff: f32,
    pub resonance: f32,
    pub tracking: f64,
}

impl Default for TriPoleFilter {
    fn default() -> Self {
        Self { mode: 0, output: 2, cutoff: 523.25, resonance: 0.0, tracking: 0.0 }
    }
}

impl TriPoleFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const RESONANCE: usize = 2;

    pub fn setup(&self) -> TriPoleSetup {
        use TriPoleMode::*;
        TriPoleSetup {
            mode: [LowLowLow, LowHighLow, HighLowHigh, HighHighHigh][self.mode.min(3)],
            output: self.output.min(2) + 1,
        }
    }
}

impl ModuleSpec for TriPoleFilter {
    fn name(&self) -> &'static str {
        "tri-pole filter"
    }

    fn short_name(&self) -> &'static str {
        "tri-pole"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "mode",
                value: SettingValue::Choice { chosen: self.mode.min(3), options: TRI_POLE_MODES },
            },
            Setting {
                category: "",
                name: "output",
                value: SettingValue::Choice { chosen: self.output.min(2), options: TRI_POLE_OUTPUTS },
            },
            tracking_setting(self.tracking),
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "mode" => changed.mode = change.choice(TRI_POLE_MODES)?,
            "output" => changed.output = change.choice(TRI_POLE_OUTPUTS)?,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        analog_inputs(self.cutoff, self.resonance)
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
        Each::<UnitVoice<TriPoleState>>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let setup = self.setup();
        Each::build(numbering.count, || UnitVoice::<TriPoleState>::new(setup, self.tracking, None, config.sample_rate))
    }
}

//! The oversampler and the undersampler (Rory, 29 November 2026): metamodules that change the
//! rate the modules they govern are built and run at. Each is a builder: what it does is done as
//! the patch is planned, so its amounts are settings, and it gives and hears no signal.
//!
//! The oversampler's modules are a zone, as an oversampled flow's are (docs/engine/flows.md,
//! section 9): built and run at 2, 4, or 8 times the host's rate as one stretch, crossing back
//! where a connection leaves them ([`Document::zone_factor`](crate::Document::zone_factor)). A
//! module in an oversampled flow as well runs at the higher of the two.
//!
//! The undersampler's are built at the host's rate over a whole number from 2 to 64 and run once
//! in so many samples (engine/src/slowed.rs), with or without antialiasing, as its setting says.
//! A module that is oversampled is not undersampled.
//!
//! Tested in testing/tests/metamodules.rs.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Antialiasing, EngineConfig, Governs, Input, Inputs, Module, ModuleSpec, Numbering, Output, Outputs, Voices, Voicing,
};
use crate::modules::Oversampling;
use crate::settings::{Setting, SettingChange, SettingValue};
use crate::slowed::{LEAST_DIVISOR, MOST_DIVISOR};

/// A builder as it is run: it does nothing.
struct Idle;

impl Module for Idle {
    fn process(&mut self, _: &Voices<'_>, _: Inputs<'_>, _: Outputs<'_>) {}
}

const OVERSAMPLINGS: &[&str] = &["2x", "4x", "8x"];
const FACTORS: [Oversampling; 3] = [Oversampling::Two, Oversampling::Four, Oversampling::Eight];

/// The oversampler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Oversampler {
    pub factor: Oversampling,
}

impl Default for Oversampler {
    fn default() -> Self {
        Self { factor: Oversampling::Two }
    }
}

impl ModuleSpec for Oversampler {
    fn name(&self) -> &'static str {
        "oversampler"
    }

    fn governs(&self) -> Option<Governs> {
        Some(Governs::Faster(self.factor))
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "oversampling",
            value: SettingValue::Choice {
                chosen: FACTORS.iter().position(|&factor| factor == self.factor).unwrap_or(0),
                options: OVERSAMPLINGS,
            },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "oversampling" => Ok(Arc::new(Self { factor: FACTORS[change.choice(OVERSAMPLINGS)?] })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<Output> {
        Vec::new()
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, _: usize) -> usize {
        0
    }

    fn build(&self, _: &EngineConfig, _: Numbering) -> Box<dyn Module> {
        Box::new(Idle)
    }
}

const ANTIALIASING_OPTIONS: &[&str] = &["off", "gentle", "steep", "brickwall"];
const ANTIALIASINGS: [Antialiasing; 4] =
    [Antialiasing::Off, Antialiasing::Gentle, Antialiasing::Steep, Antialiasing::Brickwall];

/// The undersampler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Undersampler {
    /// What the host's rate is divided by.
    pub divisor: usize,
    pub antialiasing: Antialiasing,
}

impl Default for Undersampler {
    fn default() -> Self {
        Self { divisor: 4, antialiasing: Antialiasing::Off }
    }
}

impl ModuleSpec for Undersampler {
    fn name(&self) -> &'static str {
        "undersampler"
    }

    fn governs(&self) -> Option<Governs> {
        Some(Governs::Slower { divisor: self.divisor, antialiasing: self.antialiasing })
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "divide by",
                value: SettingValue::Whole {
                    value: self.divisor as i64,
                    least: LEAST_DIVISOR as i64,
                    most: MOST_DIVISOR as i64,
                },
            },
            Setting {
                category: "",
                name: "antialiasing",
                value: SettingValue::Choice {
                    chosen: ANTIALIASINGS.iter().position(|&each| each == self.antialiasing).unwrap_or(0),
                    options: ANTIALIASING_OPTIONS,
                },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "divide by" => Ok(Arc::new(Self {
                divisor: change.whole(LEAST_DIVISOR as i64, MOST_DIVISOR as i64)? as usize,
                ..*self
            })),
            // A switch, as it was on the day it was made (29 November 2026): on is gentle.
            "antialiasing" => Ok(Arc::new(Self {
                antialiasing: match change {
                    SettingChange::Switch(on) => ANTIALIASINGS[usize::from(*on)],
                    _ => ANTIALIASINGS[change.choice(ANTIALIASING_OPTIONS)?],
                },
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<Output> {
        Vec::new()
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, _: usize) -> usize {
        0
    }

    fn build(&self, _: &EngineConfig, _: Numbering) -> Box<dyn Module> {
        Box::new(Idle)
    }
}

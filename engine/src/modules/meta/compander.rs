//! The compander (Rory, 29 November 2026): a metamodule that compresses sound as it enters the
//! modules it applies to and expands it as it leaves them (engine/src/companded.rs). A builder:
//! its ratio, attack, and release are settings.
//!
//! Tested in testing/tests/metamodules.rs.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    EngineConfig, Governs, Input, Inputs, Module, ModuleSpec, Numbering, Output, Outputs, Voices, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

struct Idle;

impl Module for Idle {
    fn process(&mut self, _: &Voices<'_>, _: Inputs<'_>, _: Outputs<'_>) {}
}

/// The compander.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Compander {
    /// How many dB coming in are one dB between: 2 halves the range in dB, and doubles it again.
    pub ratio: f64,
    /// The followers' attack and release, time constants in seconds.
    pub attack: f64,
    pub release: f64,
}

impl Default for Compander {
    fn default() -> Self {
        Self { ratio: 2.0, attack: 0.001, release: 0.05 }
    }
}

impl Compander {
    pub const MOST_RATIO: f64 = 8.0;
}

impl ModuleSpec for Compander {
    fn name(&self) -> &'static str {
        "compander"
    }

    fn governs(&self) -> Option<Governs> {
        Some(Governs::Compand { ratio: self.ratio as f32, attack: self.attack as f32, release: self.release as f32 })
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting { category: "", name: "ratio", value: SettingValue::Number { value: self.ratio, unit: "" } },
            Setting {
                category: "",
                name: "attack",
                value: SettingValue::Number { value: self.attack, unit: "seconds" },
            },
            Setting {
                category: "",
                name: "release",
                value: SettingValue::Number { value: self.release, unit: "seconds" },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let within = |least: f64, most: f64| {
            let value = change.number()?;
            if (least..=most).contains(&value) { Ok(value) } else { Err(EditError::OutOfRange) }
        };
        match name {
            "ratio" => Ok(Arc::new(Self { ratio: within(1.0, Self::MOST_RATIO)?, ..*self })),
            "attack" => Ok(Arc::new(Self { attack: within(0.00001, 10.0)?, ..*self })),
            "release" => Ok(Arc::new(Self { release: within(0.00001, 10.0)?, ..*self })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn setting_nudge(&self, name: &str) -> Option<f64> {
        match name {
            "ratio" => Some(0.1),
            "attack" => Some(0.001),
            "release" => Some(0.01),
            _ => None,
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

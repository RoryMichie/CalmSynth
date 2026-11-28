//! The autostack metamodule (Rory, 29 November 2026: "the advanced autostack is unique because
//! it lets you do a bunch of weird and whacky stuff. It could have multiple modes; serial,
//! alternating serial (useful for making your own custom filters with saturation stages in
//! them), and parallel (just adds them all together, possibly with another parallel average
//! mode)"): the modules it applies to are played as so many copies of themselves
//! (engine/src/grouped.rs). A builder: its count and its mode are settings.
//!
//! The setting every module that works on sound has, autostack, is its shorthand for one module
//! in a row, and is kept.
//!
//! Tested in testing/tests/metamodules.rs.

use std::sync::Arc;

use crate::document::EditError;
use crate::grouped::{MOST_COPIES, Mode};
use crate::module::{
    EngineConfig, Governs, Input, Inputs, Module, ModuleSpec, Numbering, Output, Outputs, Voices, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

struct Idle;

impl Module for Idle {
    fn process(&mut self, _: &Voices<'_>, _: Inputs<'_>, _: Outputs<'_>) {}
}

const MODE_OPTIONS: &[&str] = &["serial", "alternating serial", "parallel", "parallel average"];
const MODES: [Mode; 4] = [Mode::Serial, Mode::Alternating, Mode::Parallel, Mode::ParallelMean];

/// The autostack metamodule.
#[derive(Clone, Debug, PartialEq)]
pub struct Stacker {
    /// How many copies of each module it applies to are played.
    pub count: usize,
    pub mode: Mode,
}

impl Default for Stacker {
    fn default() -> Self {
        Self { count: 2, mode: Mode::Serial }
    }
}

impl ModuleSpec for Stacker {
    fn name(&self) -> &'static str {
        "autostack"
    }

    fn governs(&self) -> Option<Governs> {
        Some(Governs::Stack)
    }

    fn as_stacker(&self) -> Option<&Stacker> {
        Some(self)
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "count",
                value: SettingValue::Whole { value: self.count as i64, least: 1, most: MOST_COPIES as i64 },
            },
            Setting {
                category: "",
                name: "mode",
                value: SettingValue::Choice {
                    chosen: MODES.iter().position(|&mode| mode == self.mode).unwrap_or(0),
                    options: MODE_OPTIONS,
                },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "count" => Ok(Arc::new(Self { count: change.whole(1, MOST_COPIES as i64)? as usize, ..self.clone() })),
            "mode" => Ok(Arc::new(Self { mode: MODES[change.choice(MODE_OPTIONS)?], ..self.clone() })),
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

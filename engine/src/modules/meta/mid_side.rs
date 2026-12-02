//! The mid side processor (Rory, 2 December 2026): a metamodule that has the modules it applies
//! to work on the mid of the sound alone, or the side alone, the other going by untouched
//! (engine/src/mid_sided.rs). A builder: which part is a setting.
//!
//! Tested in testing/tests/metamodules.rs.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    EngineConfig, Governs, Input, Inputs, Module, ModuleSpec, Numbering, Output, Outputs, Voices, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

struct Idle;

impl Module for Idle {
    fn process(&mut self, _: &Voices<'_>, _: Inputs<'_>, _: Outputs<'_>) {}
}

/// The mid side processor: the mid, unless `side`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MidSideProcessor {
    pub side: bool,
}

impl ModuleSpec for MidSideProcessor {
    fn name(&self) -> &'static str {
        "mid side processor"
    }

    fn short_name(&self) -> &'static str {
        "midside"
    }

    fn governs(&self) -> Option<Governs> {
        Some(Governs::Part { side: self.side })
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "process",
            value: SettingValue::Choice { chosen: usize::from(self.side), options: options::MID_SIDE },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "process" => Ok(Arc::new(Self { side: change.choice(options::MID_SIDE)? == 1 })),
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

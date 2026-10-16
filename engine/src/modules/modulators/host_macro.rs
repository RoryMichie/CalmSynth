//! The macro.

use std::sync::Arc;


use crate::document::EditError;
use crate::module::{
    EngineConfig, Input, Inputs, Module, ModuleSpec, Numbering,
    Output as OutputPort, Outputs, Voices, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// A macro: what the host has set one of the [`MACROS`](crate::MACROS) to, from 0 to 1, or
/// from -1 to 1 where its range says, gliding to each new value over a few milliseconds so that
/// turning it does not click. It has no inputs, and is global and cannot be told otherwise;
/// connect it, by way of a modulation, to whatever the macro is to move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Macro {
    /// Which macro, from 0.
    pub index: usize,
    /// Whether it gives out -1 to 1, the host's 0 to 1 taken as 2 v - 1, so that the middle of
    /// the host's travel is 0.
    pub bipolar: bool,
}

impl Macro {
    /// Macro `index`, from 0, giving out 0 to 1.
    pub fn new(index: usize) -> Self {
        Macro {
            index,
            bipolar: false,
        }
    }

    /// What it gives out when the host has it at `value`, from 0 to 1.
    pub fn heard(&self, value: f32) -> f32 {
        if self.bipolar { 2.0 * value - 1.0 } else { value }
    }

    /// Where the host has it to give out `heard`, the inverse of [`Macro::heard`], held to 0
    /// to 1.
    pub fn host_value(&self, heard: f32) -> f32 {
        let value = if self.bipolar { (heard + 1.0) / 2.0 } else { heard };
        value.clamp(0.0, 1.0)
    }
}

struct MacroState {
    index: usize,
    bipolar: bool,
    /// Where it is and where it is going, in a straight line over the time a rest takes, so that
    /// a macro and a rest turned alike move alike; nothing before its first sample, which takes
    /// the macro's value at once.
    value: Option<crate::module::Rest>,
    /// Samples a new value takes to arrive.
    glide: u32,
}

impl ModuleSpec for Macro {
    fn name(&self) -> &'static str {
        "macro"
    }

    fn short_name(&self) -> &'static str {
        "macro"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "macro",
                value: SettingValue::Whole {
                    value: self.index as i64 + 1,
                    least: 1,
                    most: crate::MACROS as i64,
                },
            },
            Setting {
                category: "",
                name: "range",
                value: SettingValue::Choice {
                    chosen: usize::from(self.bipolar),
                    options: options::MACRO_RANGES,
                },
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "macro" => Ok(Arc::new(Macro {
                index: change.whole(1, crate::MACROS as i64)? as usize - 1,
                ..*self
            })),
            "range" => Ok(Arc::new(Macro {
                bipolar: change.choice(options::MACRO_RANGES)? == 1,
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn modulations_follow_range(&self) -> bool {
        true
    }

    fn inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<OutputPort> {
        let lowest = if self.bipolar { -1.0 } else { 0.0 };
        vec![OutputPort::mono("value", lowest, 1.0).sound()]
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
        size_of::<MacroState>()
    }

    fn build(&self, config: &EngineConfig, _: Numbering) -> Box<dyn Module> {
        Box::new(MacroState {
            index: self.index.min(crate::MACROS - 1),
            bipolar: self.bipolar,
            value: None,
            glide: crate::module::rest_glide_samples(config.sample_rate),
        })
    }
}

impl Module for MacroState {
    fn process(&mut self, voices: &Voices<'_>, _: Inputs<'_>, mut outputs: Outputs<'_>) {
        let target = voices.macro_value(self.index);
        let target = if self.bipolar { 2.0 * target - 1.0 } else { target };
        let mut value = self.value.unwrap_or(crate::module::Rest::at(target));
        if value.target() != target {
            value.set(target, self.glide);
        }
        let samples = outputs.mono(0, 0);
        let length = samples.len();
        for (ahead, sample) in samples.iter_mut().enumerate() {
            *sample = value.ahead(ahead);
        }
        value.advance(length);
        self.value = Some(value);
    }
}

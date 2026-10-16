//! The macro: one of the host's 1024 macros as a signal, from 0 to 1, or from -1 to 1 with 0 in the
//! middle of the host's travel, gliding to each new value so that turning it does not click.
//! Connect it, by way of a modulation, to whatever it is to move. Always global, and its voicing
//! cannot be changed. Two macro modules on the same number move together. How the macros reach the
//! host as parameters, their IDs, and how a macro is named in the host after the module that reads
//! it, are docs/plugin/clap.md; plugin/src/params.rs is the host's side.
//!
//! Its value is set in the host, in the controller on its "value" line (docs/controller/tree.md,
//! section 4), or by `--macro` on the command line, in its own range. A patch file keeps where the
//! host had it, and opening the file puts it there again (docs/files/patchfile.md, section 1). The
//! host's values reach the engine as events timed to a sample, as notes do (`Voices::macro_value`).
//!
//! The host's parameter runs from 0 to 1 whatever the range, so the range is a setting the host
//! need not restart for. Changing it keeps every modulation's line as a function of what the macro
//! gives out (`Document::follow_range`, through `modulations_follow_range`): each modulation takes
//! the new ends and the minimum and maximum its line reaches at them, so "adds 0 to 0.1875" becomes
//! "adds -0.1875 to 0.1875", and turned back, the line is as it was. A range changed puts the macro
//! where the patch is as designed, the middle of -1 to 1 or 0 of 0 to 1, and tells the host; the
//! host is told a default of 0.5 for a macro from -1 to 1 (docs/plugin/clap.md, section 4.2).
//!
//! Tested in testing/tests/signals.rs: `a_macro_glides_to_what_the_host_sets_it_to` (the first
//! value at once, a new one halfway at 2.5 ms and there at 5 ms),
//! `a_macro_from_minus_1_to_1_gives_out_twice_the_host_s_value_less_1`, and
//! `a_macro_s_range_changed_keeps_what_each_modulation_from_it_gives_at_each_value`.
//!
//! Open: inserting a macro does not yet say whether its number is already in use elsewhere in the
//! patch, nor keep a number chosen for it.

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
    /// Where it is and where it is going, in a straight line over the time a rest takes
    /// (`REST_GLIDE_SECONDS`, 5 ms), so that a macro and a rest turned alike move alike; a new value
    /// while it moves starts a fresh line from where it is. Nothing before its first sample, which
    /// takes the macro's value at once, so a patch does not glide up from 0 when it starts.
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
        glide_to(&mut self.value, target, self.glide, outputs.mono(0, 0));
    }
}

/// Fills `samples` from where `value` is on its way to `target`, a new target taking `glide`
/// samples to reach in a straight line, as a rest set does, and keeps where it got to; with no
/// value yet, it is the target at once. The macro's glide, which the MIDI controller and the
/// note's wheel and pressures share, so that their seven-bit steps do not click.
pub(crate) fn glide_to(value: &mut Option<crate::module::Rest>, target: f32, glide: u32, samples: &mut [f32]) {
    let mut gliding = value.unwrap_or(crate::module::Rest::at(target));
    if gliding.target() != target {
        gliding.set(target, glide);
    }
    for (ahead, sample) in samples.iter_mut().enumerate() {
        *sample = gliding.ahead(ahead);
    }
    gliding.advance(samples.len());
    *value = Some(gliding);
}

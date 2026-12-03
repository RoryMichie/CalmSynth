//! The autostack metamodule (Rory, 29 November 2026: "the advanced autostack is unique because
//! it lets you do a bunch of weird and whacky stuff. It could have multiple modes; serial,
//! alternating serial (useful for making your own custom filters with saturation stages in
//! them), and parallel (just adds them all together, possibly with another parallel average
//! mode)"): the modules it applies to are played as so many copies of themselves
//! (engine/src/grouped.rs). A builder: its count and its mode are settings, and so is what a
//! module stacked side by side gives to what is outside the stack, "outside hears" (Rory, 3
//! December 2026: "either first copy, total, or average"), where the mode does not say: sound
//! from a stack side by side is its copies added, or their mean, as the mode is.
//!
//! Its functions (Rory, 29 November 2026: "a weird kind of output from one of its 'functions'
//! (you could choose how many of them there were, starting at 0). You would enter a formula for
//! the function, where k is the copy from 1 to however-many, and m is which module this is if
//! there are more than one, in the order of signal flow") tell the copies apart: each is a
//! formula and an output, and an input of a module it applies to that the output is connected
//! to is multiplied, for each copy, by the formula's value at that copy and module. A formula
//! has the count too, `n` (Rory, 3 December 2026: "let's add n, and keep m and k the same"), so
//! that a spread may be even whatever the count, `(k - 1) / (n - 1)`. The engine knows no
//! formulas: it is handed the values at every count ([`FormulaAbout::Copies`]), and the count
//! changed reads another part of them. While the patch plays, the output itself gives 1, so
//! that connected to anything else it changes nothing, and the autostack as played
//! ([`Factors`](crate::grouped::Factors)) has an output more for each value a copy hears.
//!
//! The setting every module that works on sound has, autostack, is its shorthand for one module
//! in a row, and is kept.
//!
//! Tested in testing/tests/metamodules.rs.

use std::sync::Arc;

use crate::document::EditError;
use crate::grouped::{MOST_COPIES, MOST_MEMBERS, Mode, Outward};
use crate::module::{
    EngineConfig, Governs, Input, Inputs, Module, ModuleSpec, Numbering, Output, Outputs, Voices, Voicing, lasting,
};
use crate::settings::{FormulaAbout, Setting, SettingChange, SettingValue};

/// The autostack as it is run: each function's output gives 1.
struct Ones {
    outputs: usize,
}

impl Module for Ones {
    fn process(&mut self, voices: &Voices<'_>, _: Inputs<'_>, mut outputs: Outputs<'_>) {
        for &voice in voices.sounding() {
            for port in 0..self.outputs.min(outputs.ports()) {
                outputs.mono(port, voice).fill(1.0);
            }
        }
    }
}

/// The most functions an autostack has.
pub const MOST_FUNCTIONS: usize = 8;

/// One of an autostack's functions: its formula as typed, and its value at each count for each
/// member's each copy, the member's copies together.
#[derive(Clone, Debug, PartialEq)]
pub struct StackFunction {
    pub text: Arc<str>,
    pub table: Arc<[f32]>,
}

impl Default for StackFunction {
    fn default() -> Self {
        Self { text: Arc::from("1"), table: Arc::from(vec![1.0; FormulaAbout::Copies.places()]) }
    }
}

impl StackFunction {
    /// Its value at copy `k` of member `m`, each from 0, of `n` copies; 1 past what it was
    /// worked out for.
    pub fn at(&self, k: usize, m: usize, n: usize) -> f32 {
        if k < MOST_COPIES && m < MOST_MEMBERS && (1..=MOST_COPIES).contains(&n) {
            self.table[((n - 1) * MOST_MEMBERS + m) * MOST_COPIES + k]
        } else {
            1.0
        }
    }
}

const MODE_OPTIONS: &[&str] = &["serial", "alternating serial", "parallel", "parallel average"];
const MODES: [Mode; 4] = [Mode::Serial, Mode::Alternating, Mode::Parallel, Mode::ParallelMean];
const OUTWARD_OPTIONS: &[&str] = &["first copy", "total", "average"];
const OUTWARDS: [Outward; 3] = [Outward::First, Outward::Total, Outward::Mean];

/// The autostack metamodule.
#[derive(Clone, Debug, PartialEq)]
pub struct Stacker {
    /// How many copies of each module it applies to are played.
    pub count: usize,
    pub mode: Mode,
    /// What a member not in a row or in turn gives to what is outside the stack, where the mode
    /// does not say.
    pub outward: Outward,
    pub functions: Vec<StackFunction>,
}

impl Default for Stacker {
    fn default() -> Self {
        Self { count: 2, mode: Mode::Serial, outward: Outward::First, functions: Vec::new() }
    }
}

impl Stacker {
    /// The name of function `number`'s formula setting, and of its output, from 1.
    fn formula_name(number: usize) -> &'static str {
        lasting(&format!("function {number} formula"))
    }

    fn output_name(number: usize) -> &'static str {
        lasting(&format!("function {number}"))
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
        let mut settings = vec![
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
            Setting {
                category: "",
                name: "outside hears",
                value: SettingValue::Choice {
                    chosen: OUTWARDS.iter().position(|&outward| outward == self.outward).unwrap_or(0),
                    options: OUTWARD_OPTIONS,
                },
            },
            Setting {
                category: "",
                name: "functions",
                value: SettingValue::Whole {
                    value: self.functions.len() as i64,
                    least: 0,
                    most: MOST_FUNCTIONS as i64,
                },
            },
        ];
        settings.extend(self.functions.iter().enumerate().map(|(at, function)| Setting {
            category: "",
            name: Self::formula_name(at + 1),
            value: SettingValue::Formula { text: function.text.to_string(), about: FormulaAbout::Copies },
        }));
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "count" => Ok(Arc::new(Self { count: change.whole(1, MOST_COPIES as i64)? as usize, ..self.clone() })),
            "mode" => Ok(Arc::new(Self { mode: MODES[change.choice(MODE_OPTIONS)?], ..self.clone() })),
            "outside hears" => {
                Ok(Arc::new(Self { outward: OUTWARDS[change.choice(OUTWARD_OPTIONS)?], ..self.clone() }))
            }
            "functions" => {
                let mut changed = self.clone();
                changed.functions.resize(change.whole(0, MOST_FUNCTIONS as i64)? as usize, StackFunction::default());
                Ok(Arc::new(changed))
            }
            _ => {
                let at = (0..self.functions.len())
                    .find(|&at| Self::formula_name(at + 1) == name)
                    .ok_or(EditError::NoSuchSetting)?;
                let mut changed = self.clone();
                changed.functions[at] = match change {
                    SettingChange::Formula(table, text) if table.len() == FormulaAbout::Copies.places() => {
                        StackFunction { text: Arc::from(text.as_str()), table: Arc::clone(table) }
                    }
                    SettingChange::Formula(..) => return Err(EditError::OutOfRange),
                    _ => return Err(EditError::WrongKindOfValue),
                };
                Ok(Arc::new(changed))
            }
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<Output> {
        (1..=self.functions.len()).map(|number| Output::mono(Self::output_name(number), 0.0, 2.0)).collect()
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
        size_of::<Ones>()
    }

    fn build(&self, _: &EngineConfig, _: Numbering) -> Box<dyn Module> {
        Box::new(Ones { outputs: self.functions.len() })
    }
}

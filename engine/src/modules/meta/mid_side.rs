//! The mid side processor (Rory, 2 December 2026): a metamodule that has the modules it applies
//! to work on the mid of the sound alone, or the side alone, the other going by untouched
//! (engine/src/mid_sided.rs). A builder: which part is a setting.
//!
//! Or on both (Rory, 8 December 2026: "double mid side mode. It makes two instances, split, mid
//! to one and side to the other, join, yada yada. It also has an output in this mode, like the
//! autostack does; if this is the mid instance, it outputs 0, and if it is the side instance, it
//! outputs 1"): it is then a stack of two side by side as well, the modules themselves on the
//! mid and a copy of each on the side, and has an output, "side". A modulation from it to a
//! module it applies to is copied with the module, and hears 0 where it moves the mid's copy and
//! 1 where it moves the side's, so its minimum is the mid's and its maximum the side's. Anything
//! else hears 0.
//!
//! Tested in testing/tests/metamodules.rs.

use std::sync::{Arc, LazyLock};

use crate::document::EditError;
use crate::grouped::{MOST_COPIES, Mode, Outward};
use crate::module::{
    EngineConfig, Governs, Input, Inputs, Module, ModuleSpec, Numbering, Output, Outputs, Voices, Voicing,
};
use crate::modules::{StackFunction, Stacker};
use crate::settings::{FormulaAbout, Setting, SettingChange, SettingValue, options};

/// The processor as it is run: its output, where it has one, gives 0.
struct Idle;

impl Module for Idle {
    fn process(&mut self, voices: &Voices<'_>, _: Inputs<'_>, mut outputs: Outputs<'_>) {
        for &voice in voices.sounding() {
            for port in 0..outputs.ports() {
                outputs.mono(port, voice).fill(0.0);
            }
        }
    }
}

/// The stack a processor working on both parts is: two side by side, their sound added, and one
/// function, 0 at the first copy and 1 at the second.
static BOTH: LazyLock<Stacker> = LazyLock::new(|| Stacker {
    count: 2,
    mode: Mode::Parallel,
    outward: Outward::First,
    functions: vec![StackFunction {
        text: Arc::from("k - 1"),
        table: (0..FormulaAbout::Copies.places()).map(|at| (at % MOST_COPIES).min(1) as f32).collect(),
    }],
});

/// The mid side processor: the mid, unless `side`; or, where `both`, the two, each by a copy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MidSideProcessor {
    pub side: bool,
    pub both: bool,
}

impl ModuleSpec for MidSideProcessor {
    fn name(&self) -> &'static str {
        "mid side processor"
    }

    fn short_name(&self) -> &'static str {
        "midside"
    }

    fn governs(&self) -> Option<Governs> {
        Some(if self.both { Governs::Parts } else { Governs::Part { side: self.side } })
    }

    fn as_stacker(&self) -> Option<&Stacker> {
        self.both.then(|| &*BOTH)
    }

    fn settings(&self) -> Vec<Setting> {
        let chosen = if self.both { 2 } else { usize::from(self.side) };
        vec![Setting {
            category: "",
            name: "process",
            value: SettingValue::Choice { chosen, options: options::MID_SIDE },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "process" => {
                let chosen = change.choice(options::MID_SIDE)?;
                Ok(Arc::new(Self { side: chosen == 1, both: chosen == 2 }))
            }
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<Output> {
        if self.both { vec![Output::mono("side", 0.0, 1.0)] } else { Vec::new() }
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

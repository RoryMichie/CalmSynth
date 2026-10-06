//! A number of a patch that a sweep or the fitter turns: an input's rest, a setting that is a
//! number, or a macro, found by its words and set on a copy of the patch.

use calmsynth_engine::Document;
use calmsynth_protocol::{Command, Patch, SettingChange, SettingValue};

use crate::show;

#[derive(Clone, Debug)]
pub enum Knob {
    Rest { module: u32, port: u32 },
    Number { module: u32, setting: String },
    Macro(usize),
}

/// A knob found, with what it is called and where it stands.
#[derive(Clone, Debug)]
pub struct Found {
    pub knob: Knob,
    /// The input or setting, as a step is said: "cutoff", "macro 3".
    pub short: String,
    /// With its module: "ladder1 cutoff".
    pub full: String,
    pub unit: String,
    /// Where it stands now.
    pub now: f64,
}

/// The knob a module's input or number setting is, or for the module "macro", the macro of that
/// number; none where the setting is there but not a number, which a sweep takes by its values.
pub fn find(
    patch: &Patch,
    macros: &[(usize, f32)],
    module: &str,
    what: &str,
) -> Result<Option<Found>, String> {
    let what = what.trim();
    if module.trim().eq_ignore_ascii_case("macro") {
        let number: usize = what
            .parse()
            .ok()
            .filter(|n| (1..=calmsynth_engine::MACROS).contains(n))
            .ok_or_else(|| format!("a macro is named by its number, from 1 to {}", calmsynth_engine::MACROS))?;
        let now = macros.iter().find(|(n, _)| *n == number).map_or(0.0, |m| f64::from(m.1));
        return Ok(Some(Found {
            knob: Knob::Macro(number),
            short: format!("macro {number}"),
            full: format!("macro {number}"),
            unit: String::new(),
            now,
        }));
    }
    let module = show::find_module(patch, module)?;
    if let Some(port) = module.inputs.iter().position(|i| i.name.eq_ignore_ascii_case(what)) {
        let input = &module.inputs[port];
        return Ok(Some(Found {
            knob: Knob::Rest {
                module: module.id,
                port: port as u32,
            },
            short: input.name.clone(),
            full: format!("{} {}", module.name, input.name),
            unit: input.unit.clone(),
            now: f64::from(input.rest),
        }));
    }
    let Some(setting) = module.settings.iter().find(|s| s.name.eq_ignore_ascii_case(what)) else {
        let names: Vec<_> = module
            .inputs
            .iter()
            .map(|i| i.name.as_str())
            .chain(module.settings.iter().map(|s| s.name.as_str()))
            .collect();
        return Err(format!(
            "\"{}\" has no input or setting called \"{what}\"; it has {}",
            module.name,
            names.join(", ")
        ));
    };
    Ok(match &setting.value {
        SettingValue::Number { value, unit } => Some(Found {
            knob: Knob::Number {
                module: module.id,
                setting: setting.name.clone(),
            },
            short: setting.name.clone(),
            full: format!("{} {}", module.name, setting.name),
            unit: unit.clone(),
            now: *value,
        }),
        _ => None,
    })
}

impl Knob {
    /// The edit that sets it, or none for a macro, which is the host's and not the patch's.
    pub fn edit(&self, value: f64) -> Option<Command> {
        match self {
            Knob::Rest { module, port } => Some(Command::SetRest {
                module: *module,
                port: *port,
                value: value as f32,
            }),
            Knob::Number { module, setting } => Some(Command::SetSetting {
                module: *module,
                setting: setting.clone(),
                value: SettingChange::Number { value },
            }),
            Knob::Macro(_) => None,
        }
    }

    /// Sets the knob on a copy of the patch, or among the macros it is played with.
    pub fn set(&self, document: &mut Document, macros: &mut Vec<(usize, f32)>, value: f64) -> Result<(), String> {
        match (self, self.edit(value)) {
            (_, Some(command)) => {
                calmsynth_editing::edit(document, command)?;
            }
            (Knob::Macro(number), None) => {
                macros.retain(|(n, _)| n != number);
                macros.push((*number, value as f32));
            }
            _ => {}
        }
        Ok(())
    }

    /// The command that sets it in a patch, as typed: `set`, `setting`, or a macro's.
    pub fn command(&self, found: &Found, value: f64) -> String {
        let quoted = |s: &str| if s.contains(' ') { format!("\"{s}\"") } else { s.to_string() };
        let module = found.full.strip_suffix(&found.short).unwrap_or(&found.full).trim();
        match self {
            Knob::Rest { .. } => format!("set {} {} {}", quoted(module), quoted(&found.short), crate::sweep::number(value)),
            Knob::Number { .. } => {
                format!("setting {} {} {}", quoted(module), quoted(&found.short), crate::sweep::number(value))
            }
            Knob::Macro(number) => format!("--macro {number}={}", crate::sweep::number(value)),
        }
    }
}

/// Whether a knob is heard by ratios, as hertz and seconds are, so that it is turned evenly in
/// octaves.
pub fn by_ratio(unit: &str, low: f64) -> bool {
    low > 0.0 && matches!(unit, "Hz" | "seconds" | "ms")
}

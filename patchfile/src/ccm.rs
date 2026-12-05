//! .ccm files: a code module as a file of its own, its code as it is typed, with what the module
//! is said above it in lines beginning `#!`, which the code takes for comments, so that the
//! whole file is code too:
//!
//! ```text
//! #! calmsynth code 1
//! #! oversampling 2 times
//! #! input f: hz, given in semitones
//! #! state ph: phase
//! #! input width: rest 0.25
//! #! output y
//! #! use polyblep
//! ph = ph + f / sr
//! y = pulse(ph, f / sr, width)
//! ```
//!
//! * `#! calmsynth code 1` says the file is one, and of which version of this.
//! * `#! input`, `#! state`, or `#! output`, a name, and after a colon what it is, separated by
//!   commas: its type, its unit, and then any of its settings by the name the module shows and a
//!   value, as `time 0.05` or `given in semitones`; and, for an input, `rest` and where it rests.
//!   `values` takes the rest of the line, commas and all. The variables are in the order of their
//!   lines.
//! * `#!` and one of the module's own settings and a value: `oversampling 2 times`, `channels
//!   together`, `seed 7`, `reset never`, `window 4096`, `overlap 8`, `sections bands`, `bands per
//!   octave 12`.
//! * `#! spectrum`, alone: what follows is the spectrum's code.
//! * `#! use`: the code's own, kept with it (calmsynth_wavetables::code::uses).
//!
//! What is not said is as a new code module has it. A file is written saying only what is not.

use std::sync::Arc;

use calmsynth_engine::ModuleSpec;
use calmsynth_engine::modules::{CodeModule, VariableKind};
use calmsynth_engine::settings::{SettingChange, SettingValue};

/// The version of the format this writes, and the newest it reads.
pub const VERSION: u32 = 1;

/// The module's own settings a file may say.
const MODULE_SETTINGS: &[&str] =
    &["oversampling", "channels", "seed", "reset", "window", "overlap", "sections", "bands per octave"];

const KINDS: [&str; 3] = ["input", "state", "output"];

/// A .ccm file read: what it says of the module and of each variable, by line, and the code.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ccm {
    /// The module's own settings: name, value, and line.
    pub module: Vec<(String, String, usize)>,
    pub variables: Vec<Declaration>,
    pub code: String,
    pub spectrum: String,
}

/// A variable as a line says it.
#[derive(Clone, Debug, PartialEq)]
pub struct Declaration {
    pub line: usize,
    pub kind: String,
    pub name: String,
    /// What follows the colon, separated by commas.
    pub items: Vec<String>,
}

/// A code module built from a file, and where its inputs rest where the file says.
pub struct Built {
    pub spec: Arc<dyn ModuleSpec>,
    pub rests: Vec<(String, f32)>,
}

fn at(line: usize, words: impl std::fmt::Display) -> String {
    format!("line {line}: {words}")
}

/// Reads a .ccm file, or says in words, by line, why it cannot be.
pub fn parse(text: &str) -> Result<Ccm, String> {
    let mut ccm = Ccm::default();
    let (mut code, mut spectrum) = (Vec::new(), Vec::new());
    let mut in_spectrum = false;
    for (number, raw) in text.lines().enumerate() {
        let number = number + 1;
        let Some(pragma) = raw.trim().strip_prefix("#!") else {
            if in_spectrum { &mut spectrum } else { &mut code }.push(raw);
            continue;
        };
        let pragma = pragma.trim();
        let lower = pragma.to_lowercase();
        if let Some(version) = lower.strip_prefix("calmsynth code") {
            let version: u32 = version.trim().parse().map_err(|_| at(number, "the version is a whole number"))?;
            if version > VERSION {
                return Err(at(
                    number,
                    format!("this is a file of version {version}, newer than this CalmSynth reads"),
                ));
            }
            continue;
        }
        if lower == "spectrum" {
            in_spectrum = true;
            continue;
        }
        if lower == "use" || lower.starts_with("use ") {
            if in_spectrum { &mut spectrum } else { &mut code }.push(raw);
            continue;
        }
        if let Some(kind) = KINDS.iter().find(|kind| lower.starts_with(&format!("{kind} "))) {
            let rest = pragma[kind.len()..].trim();
            let (name, items) = match rest.split_once(':') {
                Some((name, items)) => (name.trim(), items.trim()),
                None => (rest, ""),
            };
            if name.is_empty() || name.contains(char::is_whitespace) {
                return Err(at(number, format!("a variable is #! {kind}, its name, and after a colon what it is")));
            }
            // `values` takes the rest of the line, commas and all.
            let mut list = Vec::new();
            let mut left = items;
            while !left.is_empty() {
                if left.to_lowercase().starts_with("values ") {
                    list.push(left.trim().to_string());
                    break;
                }
                let (item, after) = left.split_once(',').unwrap_or((left, ""));
                if !item.trim().is_empty() {
                    list.push(item.trim().to_string());
                }
                left = after.trim();
            }
            ccm.variables.push(Declaration { line: number, kind: (*kind).into(), name: name.into(), items: list });
            continue;
        }
        if let Some(setting) =
            MODULE_SETTINGS.iter().filter(|s| lower.starts_with(&format!("{s} "))).max_by_key(|s| s.len())
        {
            ccm.module.push(((*setting).into(), pragma[setting.len()..].trim().into(), number));
            continue;
        }
        return Err(at(
            number,
            format!("\"#! {pragma}\" is not a variable, a setting of the module, spectrum, or use"),
        ));
    }
    let joined = |lines: Vec<&str>| {
        let text = lines.join("\n");
        text.trim_matches(|c| c == '\n' || c == '\r').to_string()
    };
    ccm.code = joined(code);
    ccm.spectrum = joined(spectrum);
    Ok(ccm)
}

/// A setting's value in words, as a file says it.
fn words(value: &SettingValue) -> String {
    match value {
        SettingValue::Number { value, .. } => format!("{value}"),
        SettingValue::Whole { value, .. } => format!("{value}"),
        SettingValue::Choice { chosen, options } => options.get(*chosen).copied().unwrap_or_default().to_string(),
        SettingValue::Switch(on) => if *on { "on" } else { "off" }.into(),
        SettingValue::Text { text } => text.clone(),
        _ => String::new(),
    }
}

/// The change that gives a setting now `value` the value `said` says.
fn change(value: &SettingValue, said: &str) -> Result<SettingChange, String> {
    let said = said.trim();
    Ok(match value {
        SettingValue::Number { .. } => {
            SettingChange::Number(said.parse().map_err(|_| format!("\"{said}\" is not a number"))?)
        }
        SettingValue::Whole { .. } => {
            SettingChange::Whole(said.parse().map_err(|_| format!("\"{said}\" is not a whole number"))?)
        }
        SettingValue::Choice { options, .. } => SettingChange::Choice(
            options
                .iter()
                .position(|option| option.eq_ignore_ascii_case(said))
                .ok_or_else(|| format!("\"{said}\" is not one of {}", options.join(", ")))?,
        ),
        SettingValue::Switch(_) => SettingChange::Switch(match said.to_lowercase().as_str() {
            "on" => true,
            "off" => false,
            _ => return Err(format!("\"{said}\" is not on or off")),
        }),
        SettingValue::Text { .. } => SettingChange::Text(said.to_string()),
        _ => return Err("that setting is not said in a file".into()),
    })
}

fn setting(spec: &dyn ModuleSpec, name: &str) -> Option<SettingValue> {
    spec.settings().into_iter().find(|s| s.name == name).map(|s| s.value)
}

fn set(spec: Arc<dyn ModuleSpec>, name: &str, said: &str) -> Result<Arc<dyn ModuleSpec>, String> {
    let value = setting(&*spec, name).ok_or_else(|| format!("there is no setting {name}"))?;
    let change = change(&value, said)?;
    spec.with_setting(name, &change).map_err(|error| error.to_string())
}

/// The parts of a variable's settings, as the module names them after "variable 1 ".
fn parts(spec: &dyn ModuleSpec) -> Vec<String> {
    spec.settings().into_iter().filter_map(|s| s.name.strip_prefix("variable 1 ").map(str::to_string)).collect()
}

/// The first of a code module's inputs that may take sound, by its place among its variables.
fn first_for_sound(spec: &dyn ModuleSpec) -> Option<usize> {
    let variables = spec.code_source()?.variables;
    variables.iter().position(|v| v.kind == VariableKind::Input && v.may_take_sound())
}

/// The code module a file says, its code uncompiled, its library none.
pub fn build(ccm: &Ccm) -> Result<Built, String> {
    let mut spec: Arc<dyn ModuleSpec> = Arc::new(CodeModule::default());
    spec = spec
        .with_setting("variables", &SettingChange::Whole(ccm.variables.len() as i64))
        .map_err(|_| format!("a code module has at most {} variables", calmsynth_engine::modules::MOST_VARIABLES))?;
    let part_names = parts(&*spec);
    let mut rests = Vec::new();
    for (k, variable) in ccm.variables.iter().enumerate() {
        let line = variable.line;
        let name = |part: &str| format!("variable {} {part}", k + 1);
        spec = set(spec, &name("name"), &variable.name).map_err(|e| at(line, e))?;
        spec = set(spec, &name("kind"), &variable.kind).map_err(|e| at(line, e))?;
        for item in &variable.items {
            let lower = item.to_lowercase();
            if let Some(rest) = lower.strip_prefix("rest ") {
                if variable.kind != "input" {
                    return Err(at(line, format!("{} is not an input, and rests nowhere", variable.name)));
                }
                let rest: f32 = rest.trim().parse().map_err(|_| at(line, format!("\"{rest}\" is not a number")))?;
                rests.push((variable.name.clone(), rest));
                continue;
            }
            let is_option = |part: &str| {
                setting(&*spec, &name(part)).is_some_and(|value| match value {
                    SettingValue::Choice { options, .. } => options.iter().any(|o| o.eq_ignore_ascii_case(item)),
                    _ => false,
                })
            };
            let (part, said) = if is_option("type") {
                ("type".to_string(), item.as_str())
            } else if is_option("unit") {
                ("unit".to_string(), item.as_str())
            } else {
                let part = part_names
                    .iter()
                    .filter(|part| lower.starts_with(&format!("{part} ")))
                    .max_by_key(|part| part.len())
                    .ok_or_else(|| {
                        at(line, format!("\"{item}\" is not a type, a unit, rest, or a variable's setting and a value"))
                    })?;
                (part.clone(), item[part.len()..].trim())
            };
            if matches!(part.as_str(), "name" | "kind") {
                return Err(at(line, format!("a variable's {part} is said before its colon")));
            }
            spec = set(spec, &name(&part), said).map_err(|e| at(line, format!("{part}: {e}")))?;
        }
    }
    // Where no variable says whether it takes sound, the first that may does.
    let says = ccm.variables.iter().flat_map(|v| &v.items).any(|item| item.to_lowercase().starts_with("takes sound "));
    if !says {
        let first = first_for_sound(&*spec);
        for k in 0..ccm.variables.len() {
            let on = if first == Some(k) { "on" } else { "off" };
            spec = set(spec, &format!("variable {} takes sound", k + 1), on)?;
        }
    }
    for (name, said, line) in &ccm.module {
        spec = set(spec, name, said).map_err(|e| at(*line, format!("{name}: {e}")))?;
    }
    for (name, text) in [(CodeModule::CODE, &ccm.code), (CodeModule::SPECTRUM, &ccm.spectrum)] {
        spec = spec
            .with_setting(name, &SettingChange::Code { text: text.clone(), compiled: None })
            .map_err(|error| error.to_string())?;
    }
    Ok(Built { spec, rests })
}

/// A code module as a .ccm file, saying what is not as a new one has it; `rest` gives where
/// each input rests, by its name.
pub fn write(spec: &dyn ModuleSpec, rest: impl Fn(&str) -> Option<f32>) -> Result<String, String> {
    let source = spec.code_source().ok_or("only a code module is written as a .ccm file")?;
    let settings = spec.settings();
    let unused = spec.unused_settings();
    let count = source.variables.len();
    let fresh: Arc<dyn ModuleSpec> = Arc::new(CodeModule::default());
    let fresh =
        fresh.with_setting("variables", &SettingChange::Whole(count.max(1) as i64)).map_err(|e| e.to_string())?;
    let fresh_settings = fresh.settings();
    let said = |name: &str| settings.iter().find(|s| s.name == name).map(|s| words(&s.value));
    let fresh_said = |name: &str| fresh_settings.iter().find(|s| s.name == name).map(|s| words(&s.value));
    let mut lines = vec![format!("#! calmsynth code {VERSION}")];
    for name in MODULE_SETTINGS {
        if !unused.contains(name)
            && let Some(now) = said(name)
            && Some(&now) != fresh_said(name).as_ref()
        {
            lines.push(format!("#! {name} {now}"));
        }
    }
    let part_names = parts(&*fresh);
    let first = first_for_sound(spec);
    for k in 0..count {
        let name = |part: &str| format!("variable {} {part}", k + 1);
        let variable = &source.variables[k];
        let mut items = Vec::new();
        for part in ["type", "unit"] {
            if let Some(now) = said(&name(part))
                && Some(&now) != fresh_said(&format!("variable 1 {part}")).as_ref()
            {
                items.push(now);
            }
        }
        let unit = said(&name("unit")).unwrap_or_default();
        for part in &part_names {
            if matches!(part.as_str(), "name" | "kind" | "type" | "unit" | "values")
                || unused.iter().any(|u| *u == name(part))
            {
                continue;
            }
            let default = match part.as_str() {
                "given in" => Some(unit.clone()),
                "takes sound" => Some(words(&SettingValue::Switch(first == Some(k)))),
                _ => fresh_said(&format!("variable 1 {part}")),
            };
            if let Some(now) = said(&name(part))
                && Some(&now) != default.as_ref()
            {
                items.push(format!("{part} {now}"));
            }
        }
        if variable.kind == VariableKind::Input
            && let Some(rest) = rest(&variable.name)
            && rest != 0.0
        {
            items.push(format!("rest {rest}"));
        }
        if !unused.iter().any(|u| *u == name("values")) && !variable.values.is_empty() {
            items.push(format!("values {}", variable.values));
        }
        let kind = said(&name("kind")).unwrap_or_default();
        lines.push(if items.is_empty() {
            format!("#! {kind} {}", variable.name)
        } else {
            format!("#! {kind} {}: {}", variable.name, items.join(", "))
        });
    }
    let mut text = lines.join("\n");
    text.push('\n');
    if !source.text.trim().is_empty() {
        text.push_str(source.text.trim_end());
        text.push('\n');
    }
    if !source.spectrum.trim().is_empty() {
        text.push_str("#! spectrum\n");
        text.push_str(source.spectrum.trim_end());
        text.push('\n');
    }
    Ok(text)
}

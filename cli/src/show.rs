//! The patch as lines of text, each whole in itself, so that a line read alone says what it is
//! about; and finding modules, ports, and connections by the names the lines give them.

use calmsynth_protocol::{Combines, Connection, Input, Module, Patch, SettingValue, Side, Voicing};

/// A number as short as says it exactly.
pub fn number(value: f64) -> String {
    let value = if value == 0.0 { 0.0 } else { value };
    format!("{value}")
}

/// A single-precision number as short as says it exactly in single precision.
pub fn single(value: f32) -> f64 {
    format!("{value}").parse().unwrap_or(f64::from(value))
}

/// A number and its unit, the unit singular at one.
pub fn amount(value: f64, unit: &str) -> String {
    if unit.is_empty() {
        number(value)
    } else if value.abs() == 1.0 {
        format!("{} {}", number(value), unit.strip_suffix('s').unwrap_or(unit))
    } else {
        format!("{} {unit}", number(value))
    }
}

/// A modulation shown as one connection, as the controller shows it: one thing into it, and it
/// into one input.
pub struct Through<'a> {
    pub modulation: &'a Module,
    pub into: &'a Connection,
    pub out: &'a Connection,
}

/// The modulation whose one connection in or out is `connection`, where it has one of each.
pub fn through<'a>(patch: &'a Patch, connection: u32) -> Option<Through<'a>> {
    let connection = patch.connections.iter().find(|c| c.id == connection)?;
    let module = [connection.from.module, connection.to.module]
        .into_iter()
        .filter_map(|id| module_by_id(patch, id))
        .find(|module| module.modulation)?;
    simple_modulation(patch, module)
}

fn simple_modulation<'a>(patch: &'a Patch, modulation: &'a Module) -> Option<Through<'a>> {
    let into: Vec<_> = patch.connections.iter().filter(|c| c.to.module == modulation.id).collect();
    let out: Vec<_> = patch.connections.iter().filter(|c| c.from.module == modulation.id).collect();
    match (&into[..], &out[..]) {
        ([into], [out]) if into.to.port == 0 => Some(Through { modulation, into, out }),
        _ => None,
    }
}

pub fn module_by_id(patch: &Patch, id: u32) -> Option<&Module> {
    patch.modules.iter().find(|module| module.id == id)
}

fn name_of(patch: &Patch, id: u32) -> String {
    module_by_id(patch, id).map_or_else(|| format!("module {id}"), |m| m.name.clone())
}

fn output_name(patch: &Patch, module: u32, port: u32) -> String {
    module_by_id(patch, module)
        .and_then(|m| m.outputs.get(port as usize))
        .map_or_else(|| format!("output {port}"), |o| o.name.clone())
}

fn input_of(patch: &Patch, module: u32, port: u32) -> Option<&Input> {
    module_by_id(patch, module).and_then(|m| m.inputs.get(port as usize))
}

fn input_name(patch: &Patch, module: u32, port: u32) -> String {
    input_of(patch, module, port).map_or_else(|| format!("input {port}"), |i| i.name.clone())
}

/// What follows an input's name where a connection reaches one side of it alone.
fn side(side: Side) -> &'static str {
    match side {
        Side::Both => "",
        Side::Left => " left",
        Side::Right => " right",
    }
}

fn combines(combines: Combines) -> &'static str {
    match combines {
        Combines::Adds => "adds",
        Combines::Multiplies => "multiplies",
    }
}

pub fn voicing(voicing: Voicing) -> &'static str {
    match voicing {
        Voicing::PerVoice => "per voice",
        Voicing::Global => "all voices",
        Voicing::Follow => "follows its inputs",
        Voicing::PerInputNote => "per input note",
    }
}

/// What a setting is set to, alone.
fn spoken(value: &SettingValue) -> String {
    match value {
        SettingValue::Number { value, unit } => amount(*value, unit),
        SettingValue::Whole { value, .. } => value.to_string(),
        SettingValue::Choice { chosen, options } => options.get(*chosen as usize).cloned().unwrap_or_default(),
        SettingValue::Switch { on } => (if *on { "on" } else { "off" }).into(),
        other => setting_value(other),
    }
}

/// What a setting is set to, with what it could be.
pub fn setting_value(value: &SettingValue) -> String {
    match value {
        SettingValue::Number { value, unit } => amount(*value, unit),
        SettingValue::Whole { value, least, most } => format!("{value} (from {least} to {most})"),
        // A long list, such as the polyphony's 67, is said by its ends.
        SettingValue::Choice { chosen, options } if options.len() > 16 => format!(
            "{} (of {} to {}, {} in all)",
            options.get(*chosen as usize).map_or("?", String::as_str),
            options[0],
            options[options.len() - 1],
            options.len()
        ),
        SettingValue::Choice { chosen, options } => {
            format!("{} (of {})", options.get(*chosen as usize).map_or("?", String::as_str), options.join(", "))
        }
        SettingValue::Switch { on } => (if *on { "on" } else { "off" }).into(),
        SettingValue::Table { name } => format!("wavetable {name}"),
        SettingValue::Key { value } => format!("{} (key {value})", calmsynth_dsp::pitch::key_name(*value)),
        SettingValue::Formula { text, .. } => format!("formula {text}"),
        SettingValue::Text { text } => format!("\"{text}\""),
        SettingValue::Code { text, problem, conversions } => {
            let lines: Vec<String> = text.lines().map(|line| format!("    {line}")).collect();
            let problem =
                problem.as_ref().map_or(String::new(), |problem| format!("\n    (does not compile: {problem})"));
            let conversions: String = conversions.iter().map(|c| format!("\n    (converted, {c})")).collect();
            format!("code:\n{}{problem}{conversions}", lines.join("\n"))
        }
        SettingValue::Sample { name, missing, .. } => {
            if *missing {
                format!("sample {name}, missing")
            } else {
                format!("sample {name}")
            }
        }
    }
}

/// The patch's own line: its name, its author, and its polyphony. Its description follows it, a
/// line to a line.
fn patch_line(patch: &Patch) -> String {
    let mut line = format!("patch {}", patch.name.as_deref().map_or("unnamed".into(), |n| format!("\"{n}\"")));
    if let Some(author) = &patch.author {
        line += &format!(" by \"{author}\"");
    }
    if let Some(tag) = &patch.author_tag {
        line += &format!(" tagged {tag}");
    }
    line += ": ";
    // How the notes become voices, as the patch's note holds it, what is in use of it.
    let voices: Vec<String> = patch
        .modules
        .iter()
        .find(|module| module.kind == "note")
        .map(|note| {
            note.settings
                .iter()
                .filter(|setting| setting.category == "polyphony" && !setting.unused)
                .map(|setting| format!("{} {}", setting.name, spoken(&setting.value)))
                .collect()
        })
        .unwrap_or_default();
    line += &if voices.is_empty() { "no note".to_string() } else { voices.join(", ") };
    // The instance's, not the patch's: said only where it does something.
    if patch.velocity_add != 0 {
        line += &format!(", MIDI velocity add {}", patch.velocity_add);
    }
    line
}

/// Every line of the patch, or only those about one module.
pub fn lines(patch: &Patch, only: Option<u32>) -> Vec<String> {
    let mut lines = Vec::new();
    if only.is_none() {
        lines.push(patch_line(patch));
        for line in patch.description.as_deref().unwrap_or("").lines() {
            lines.push(format!("description: {line}"));
        }
    }
    // Modulations shown as connections are not shown as modules.
    let folded: Vec<u32> =
        patch.modules.iter().filter(|m| m.modulation && simple_modulation(patch, m).is_some()).map(|m| m.id).collect();
    for module in &patch.modules {
        if only.is_some_and(|only| only != module.id) || (only.is_none() && folded.contains(&module.id)) {
            continue;
        }
        let name = &module.name;
        let mut line = format!("module \"{name}\": {}, {}", module.kind, voicing(module.voicing));
        if module.core {
            line += ", core";
        }
        // Stacked (engine/src/stacked.rs), as the controller's tree says it.
        let stacked = module.settings.iter().find(|setting| setting.name == "autostack").map(|setting| &setting.value);
        if let Some(SettingValue::Whole { value, .. }) = stacked
            && *value > 1
        {
            line += &format!(", x{value}");
        }
        if module.bypassed {
            line += ", bypassed";
        }
        if module.muted {
            line += ", muted";
        }
        if module.soloed {
            line += ", soloed";
        }
        if module.silenced {
            line += ", silenced";
        }
        if let Some(flow) = module.flow {
            line += &format!(", in flow \"{}\"", name_of(patch, flow));
        }
        if let Some(face) = &module.face {
            let category =
                if face.category.is_empty() { String::new() } else { format!(" under {}", face.category.join(", ")) };
            line += &format!(", shown as \"{}\"{category}", face.label);
        }
        lines.push(line);
        for output in &module.outputs {
            lines.push(format!(
                "\"{name}\" output {}: {}, from {} to {}{}",
                output.name,
                if output.partials {
                    "partials"
                } else if output.audio {
                    "sound"
                } else {
                    "signal"
                },
                number(single(output.lowest)),
                number(single(output.highest)),
                if output.stereo { ", stereo" } else { "" },
            ));
        }
        for input in &module.inputs {
            // A label a setting gave it, as the controller says it; commands still take the name.
            let label = if input.label.is_empty() { String::new() } else { format!(" ({})", input.label) };
            let mut line = format!("\"{name}\" input {}{label}: ", input.name);
            if input.partials {
                line += "partials";
            } else if input.audio {
                line += "sound";
            } else {
                // A choice rests on an option, said by its name and its number.
                let rest = match input.options.get(input.rest.round().clamp(0.0, 255.0) as usize) {
                    Some(option) if !input.options.is_empty() => {
                        format!("{option} ({}), a choice of {}", number(single(input.rest)), input.options.join(", "))
                    }
                    _ => amount(single(input.rest), &input.unit),
                };
                line += &format!("rests at {rest}, connections {}", combines(input.usually));
            }
            if input.stereo {
                line += ", stereo";
            }
            if !input.used {
                line += ", not used as set";
            }
            lines.push(line);
        }
        for setting in &module.settings {
            // A code module's library is said by its files' names, which `#! use` reads.
            if module.kind == "DSP code" && setting.name == "library" {
                if let SettingValue::Text { text } = &setting.value {
                    let names: Vec<String> =
                        calmsynth_engine::modules::library_from(text).into_iter().map(|(name, _)| name).collect();
                    if !names.is_empty() {
                        lines.push(format!("\"{name}\" library: {}", names.join(", ")));
                    }
                }
                continue;
            }
            lines.push(format!(
                "\"{name}\" setting {}: {}{}",
                setting.name,
                setting_value(&setting.value),
                if setting.unused { ", not used as set" } else { "" }
            ));
        }
    }
    for connection in &patch.connections {
        let touches = |c: &Connection| only.is_none_or(|only| c.from.module == only || c.to.module == only);
        if let Some(through) = folded
            .iter()
            .find(|&&id| id == connection.from.module || id == connection.to.module)
            .and_then(|&id| simple_modulation(patch, module_by_id(patch, id)?))
        {
            // Said once, at the connection into the modulation.
            if connection.id != through.into.id || !(touches(through.into) || touches(through.out)) {
                continue;
            }
            lines.push(modulation_line(patch, &through));
            continue;
        }
        if !touches(connection) {
            continue;
        }
        lines.push(format!(
            "connection {}: \"{}\" {} to \"{}\" {}{}, {}{}",
            connection.id,
            name_of(patch, connection.from.module),
            output_name(patch, connection.from.module, connection.from.port),
            name_of(patch, connection.to.module),
            input_name(patch, connection.to.module, connection.to.port),
            side(connection.side),
            combines(connection.combines),
            if connection.delayed { ", delayed" } else { "" },
        ));
    }
    // What each metamodule governs: its meta output to the other's meta input.
    for governing in &patch.governings {
        if only.is_some_and(|only| governing.from != only && governing.to != only) {
            continue;
        }
        lines.push(format!(
            "connection {}: \"{}\" meta to \"{}\" meta{}",
            governing.id,
            name_of(patch, governing.from),
            name_of(patch, governing.to),
            if governing.delayed { ", delayed" } else { "" },
        ));
    }
    lines
}

fn modulation_line(patch: &Patch, through: &Through) -> String {
    let rest = |port: usize| through.modulation.inputs.get(port).map_or(0.0, |input| single(input.rest));
    let (into, out) = (through.into, through.out);
    // A multiplier is a plain number, whatever the input's unit.
    let unit = match out.combines {
        Combines::Adds => input_of(patch, out.to.module, out.to.port).map_or("", |input| input.unit.as_str()),
        Combines::Multiplies => "",
    };
    format!(
        "connection {} and {}: \"{}\" {} to \"{}\" {}{}, {} {} to {}, by \"{}\"{}",
        into.id,
        out.id,
        name_of(patch, into.from.module),
        output_name(patch, into.from.module, into.from.port),
        name_of(patch, out.to.module),
        input_name(patch, out.to.module, out.to.port),
        side(out.side),
        combines(out.combines),
        number(rest(1)),
        amount(rest(2), unit),
        through.modulation.name,
        if into.delayed || out.delayed { ", delayed" } else { "" },
    )
}

/// The module a player names: by its name, whatever the case, or by `#` and its number.
pub fn find_module<'a>(patch: &'a Patch, name: &str) -> Result<&'a Module, String> {
    if let Some(id) = name.strip_prefix('#').and_then(|n| n.parse().ok()) {
        return module_by_id(patch, id).ok_or_else(|| format!("there is no module #{id}"));
    }
    patch.modules.iter().find(|module| module.name.eq_ignore_ascii_case(name.trim())).ok_or_else(|| {
        let names: Vec<_> = patch.modules.iter().map(|m| format!("\"{}\"", m.name)).collect();
        format!("there is no module called \"{name}\"; there are {}", names.join(", "))
    })
}

/// The number of a module's input by its name.
pub fn find_input(module: &Module, name: &str) -> Result<u32, String> {
    find_port(module.inputs.iter().map(|i| i.name.as_str()), name, &module.name, "input")
}

/// The number of a module's output by its name.
pub fn find_output(module: &Module, name: &str) -> Result<u32, String> {
    find_port(module.outputs.iter().map(|o| o.name.as_str()), name, &module.name, "output")
}

fn find_port<'a>(
    names: impl Iterator<Item = &'a str> + Clone,
    name: &str,
    module: &str,
    which: &str,
) -> Result<u32, String> {
    if let Some(found) = names.clone().position(|n| n.eq_ignore_ascii_case(name.trim())) {
        return Ok(found as u32);
    }
    let all: Vec<_> = names.collect();
    if all.is_empty() {
        Err(format!("\"{module}\" has no {which}s"))
    } else {
        Err(format!("\"{module}\" has no {which} called \"{name}\"; it has {}", all.join(", ")))
    }
}

pub fn find_connection(patch: &Patch, id: u32) -> Result<&Connection, String> {
    patch.connections.iter().find(|c| c.id == id).ok_or_else(|| format!("there is no connection {id}"))
}

/// A connection, by its number or by the name of the modulation it goes through, which stays
/// put as other connections come and go: named, it is the modulation's connection into what it
/// moves.
pub fn connection_named(patch: &Patch, name: &str) -> Result<u32, String> {
    if let Ok(id) = name.trim().parse::<u32>() {
        if patch.governings.iter().any(|governing| governing.id == id) {
            return Ok(id);
        }
        return find_connection(patch, id).map(|c| c.id);
    }
    // "<module> to <module>": the plain connection from the one straight to the other, which
    // a script can name without its number.
    if find_module(patch, name).is_err() {
        if let Some((from, to)) = name.split_once(" to ") {
            let (from, to) = (find_module(patch, from.trim())?, find_module(patch, to.trim())?);
            // A metamodule to what it governs.
            if let Some(governing) = patch.governings.iter().find(|g| g.from == from.id && g.to == to.id) {
                return Ok(governing.id);
            }
            return patch
                .connections
                .iter()
                .find(|c| c.from.module == from.id && c.to.module == to.id)
                .map(|c| c.id)
                .ok_or_else(|| format!("nothing goes from \"{}\" straight to \"{}\"", from.name, to.name));
        }
    }
    let module = find_module(patch, name)?;
    if !module.modulation {
        return Err(format!(
            "\"{}\" is not a modulation; a connection is named by its number or by its modulation",
            module.name
        ));
    }
    patch
        .connections
        .iter()
        .find(|c| c.from.module == module.id)
        .map(|c| c.id)
        .ok_or_else(|| format!("\"{}\" moves nothing", module.name))
}

/// A line without its connection's numbers, which a patch file gives afresh when it is loaded.
fn unnumbered(line: &str) -> &str {
    if line.starts_with("connection ") { line.split_once(": ").map_or(line, |(_, rest)| rest) } else { line }
}

/// What changed between two sets of lines: what went, then what came, each in its order. Lines
/// are compared without their connections' numbers, so that numbers given afresh are not heard
/// as changes.
pub fn changes(before: &[String], after: &[String]) -> Vec<String> {
    let has = |lines: &[String], line: &String| lines.iter().any(|other| unnumbered(other) == unnumbered(line));
    let gone = before.iter().filter(|l| !has(after, l)).map(|l| format!("was: {l}"));
    let came = after.iter().filter(|l| !has(before, l)).map(|l| format!("now: {l}"));
    gone.chain(came).collect()
}

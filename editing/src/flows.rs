//! Flows as files and as gestures (docs/engine/flows.md): a flow saved to a flow file and
//! inserted from one, brought up to date from its file, made from modules and dissolved; and
//! the descriptions of controls, whose formulas in braces are worked out when the patch is sent.

use std::collections::BTreeMap;
use std::sync::Arc;

use calmsynth_engine::flows::{self, Face, faces_in};
use calmsynth_engine::modules::{ControlType, Flow};
use calmsynth_engine::settings::{SettingChange, SettingValue};
use calmsynth_engine::{Connection, Document, End, ModuleId};
use calmsynth_protocol as protocol;

use crate::graft::{Graft, Grafted, graft_into};

/// The patch a flow file holds: the flow, everything within it, the note, the voice sum, and the
/// output, and the connections among them; what joined the flow to the rest of the patch is
/// left behind.
pub fn flow_document(document: &Document, flow: ModuleId) -> Result<Document, String> {
    if !document.is_flow(flow) {
        return Err("that module is not a flow".into());
    }
    let mut kept = document.within(flow);
    kept.push(flow);
    let mut alone = document.clone();
    let gone: Vec<ModuleId> = document
        .modules()
        .filter(|&(id, spec)| !kept.contains(&id) && !spec.is_core())
        .map(|(id, _)| id)
        .collect();
    for id in gone {
        // A flow inside another goes with it; one already gone is passed over.
        if alone.module(id).is_some() {
            alone.remove(id).map_err(|e| e.to_string())?;
        }
    }
    alone.set_flow(flow, None).map_err(|e| e.to_string())?;
    // A modulation left moving nothing, or moved by nothing, goes too.
    loop {
        let idle: Vec<ModuleId> = alone
            .modules()
            .filter(|&(id, spec)| {
                spec.is_modulation()
                    && (!alone.connections().any(|(_, c)| c.from.module == id)
                        || !alone.connections().any(|(_, c)| c.to == id.port(0)))
            })
            .map(|(id, _)| id)
            .collect();
        if idle.is_empty() {
            break;
        }
        for id in idle {
            alone.remove(id).map_err(|e| e.to_string())?;
        }
    }
    Ok(alone)
}

/// Writes a flow to a flow file, and has it remember the file.
pub fn save_flow(document: &mut Document, flow: ModuleId, path: &str) -> Result<(), String> {
    set_text(document, flow, "file", path)?;
    let alone = flow_document(document, flow)?;
    let name = document.name(flow).map(str::to_string);
    let saved = calmsynth_patchfile::save(&alone, name.as_deref());
    let text = calmsynth_patchfile::to_text(&saved);
    std::fs::write(path, text).map_err(|error| format!("could not write the file: {error}"))
}

fn set_text(document: &mut Document, module: ModuleId, setting: &str, text: &str) -> Result<(), String> {
    let spec = document.spec(module).ok_or("there is no such module")?;
    let changed = spec
        .with_setting(setting, &SettingChange::Text(text.to_string()))
        .map_err(|e| e.to_string())?;
    document.replace(module, changed).map_err(|e| e.to_string())
}

/// The flows of a patch that no flow holds.
fn outermost_flows(document: &Document) -> Vec<ModuleId> {
    document
        .modules()
        .filter(|&(id, _)| document.is_flow(id) && document.flow(id).is_none())
        .map(|(id, _)| id)
        .collect()
}

/// Adds the flow a flow file holds into `into`, or into the patch itself, and has it remember
/// the file. Its connections to the note, the voice sum, and the output are made to this
/// patch's own.
pub fn insert_flow(document: &mut Document, path: &str, into: Option<ModuleId>) -> Result<Grafted, String> {
    if let Some(into) = into
        && !document.is_flow(into)
    {
        return Err("that module is not a flow".into());
    }
    let from = crate::read_patch(path)?;
    let flows = outermost_flows(&from);
    let [_] = flows[..] else {
        return Err("that file holds no flow; save one with Save flow".into());
    };
    let chosen: Vec<ModuleId> = from
        .modules()
        .filter(|(_, spec)| !spec.is_core() && !spec.is_modulation())
        .map(|(id, _)| id)
        .collect();
    let mut grafted = graft_into(document, &from, &chosen, Graft::Insert(calmsynth_engine::gestures::Insert::Free), Some(into))?;
    let made = grafted
        .made
        .iter()
        .copied()
        .find(|&id| document.is_flow(id) && document.flow(id) == into)
        .ok_or("the flow was not made")?;
    // The flow first, as the reply's module.
    grafted.made.retain(|&id| id != made);
    grafted.made.insert(0, made);
    set_text(document, made, "file", path)?;
    Ok(grafted)
}

/// The text of a flow's setting by name, or nothing.
fn flow_setting(document: &Document, flow: ModuleId, name: &str) -> SettingValue {
    document
        .settings(flow)
        .into_iter()
        .find(|setting| setting.name == name)
        .map_or(SettingValue::Text { text: String::new() }, |setting| setting.value)
}

/// What joins a control to the rest of the patch, from outside, kept to be made again.
struct Joined {
    /// The other end, outside the flow.
    other: End,
    connection: Connection,
    /// Whether the control's end is the connection's `to`.
    into_control: bool,
}

/// Replaces what a flow holds with what its file holds now. The flow keeps its name and its
/// place among the flows; each control found again by its label, of the same type, keeps where
/// it was set and what was connected to it. What is said: the versions, and the controls come
/// and gone.
pub fn update_flow(document: &mut Document, flow: ModuleId) -> Result<Vec<String>, String> {
    if !document.is_flow(flow) {
        return Err("that module is not a flow".into());
    }
    let SettingValue::Text { text: path } = flow_setting(document, flow, "file") else {
        return Err("the flow has no file".into());
    };
    if path.is_empty() {
        return Err("the flow has no file to update from; save it with Save flow first".into());
    }
    let version = |document: &Document, flow| match flow_setting(document, flow, "version") {
        SettingValue::Whole { value, .. } => value,
        _ => 0,
    };
    let was_version = version(document, flow);
    let name = document.name(flow).unwrap_or_default().to_string();
    let into = document.flow(flow);
    let faces = flows::interface(document, flow);
    let mut kept: BTreeMap<String, (ControlType, f32, Vec<Joined>)> = BTreeMap::new();
    for face in &faces {
        let rest = value_of(document, face.control);
        let joined = document
            .connections()
            .filter_map(|(_, c)| {
                let into_control = c.to == face.outside() && faces_in(face.kind);
                let out_of_control = c.from == face.outside() && !faces_in(face.kind);
                if into_control {
                    Some(Joined { other: c.from, connection: c, into_control })
                } else if out_of_control {
                    Some(Joined { other: c.to, connection: c, into_control })
                } else {
                    None
                }
            })
            .collect();
        kept.insert(face.label.clone(), (face.kind, rest, joined));
    }
    // Read before anything is removed, so that a file that cannot be read leaves the flow.
    crate::read_patch(&path)?;
    let mut trial = document.clone();
    trial.remove(flow).map_err(|e| e.to_string())?;
    let grafted = insert_flow(&mut trial, &path, into)?;
    let made = grafted.made[0];
    let mut said = Vec::new();
    trial.rename(made, &name).map_err(|e| e.to_string())?;
    let now_version = version(&trial, made);
    said.push(format!("{name} from version {was_version} to {now_version}."));
    let new_faces = flows::interface(&trial, made);
    let mut come = Vec::new();
    for face in &new_faces {
        let Some((kind, rest, joined)) = kept.remove(&face.label) else {
            come.push(face.label.clone());
            continue;
        };
        if kind != face.kind {
            said.push(format!("{} is now another kind of control, and starts afresh.", face.label));
            continue;
        }
        if faces_in(kind) && kind != ControlType::SoundIn {
            trial.set_rest(face.control.port(0), rest).map_err(|e| e.to_string())?;
        }
        // An exposed input keeps where it was set.
        if kind == ControlType::Exposed
            && let Some((target, part)) = flows::exposed(&trial, made, face.control)
            && let Some(port) = trial.module(target).and_then(|spec| spec.inputs().iter().position(|input| input.name == part))
        {
            trial.set_rest(target.port(port), rest).map_err(|e| e.to_string())?;
        }
        for joined in joined {
            // A modulation into the control was left when the old control went; it is joined
            // to the new one, and anything else made again as it was.
            if trial.module(joined.other.module).is_none() {
                continue;
            }
            let (from, to) = if joined.into_control {
                (joined.other, face.outside())
            } else {
                (face.outside(), joined.other)
            };
            if let Ok(made) = trial.connect_side(from, to, joined.connection.side) {
                let _ = trial.set_combines(made.id, joined.connection.combines);
                if joined.connection.delayed && !made.delayed {
                    let _ = trial.set_delayed(made.id, true);
                }
            }
        }
    }
    if !come.is_empty() {
        said.push(format!("New: {}.", come.join(", ")));
    }
    if !kept.is_empty() {
        let gone: Vec<String> = kept.into_keys().collect();
        said.push(format!("Gone: {}.", gone.join(", ")));
    }
    // A modulation left moving nothing goes.
    let idle: Vec<ModuleId> = trial
        .modules()
        .filter(|&(id, spec)| spec.is_modulation() && !trial.connections().any(|(_, c)| c.from.module == id))
        .map(|(id, _)| id)
        .collect();
    for id in idle {
        let _ = trial.remove(id);
    }
    *document = trial;
    Ok(said)
}

/// Makes a new flow holding `modules`, all in the same flow or none, and the new flow in that
/// one; a modulation whose ends are all within it goes in with them.
pub fn make_flow(document: &mut Document, modules: &[ModuleId]) -> Result<ModuleId, String> {
    let Some(&first) = modules.first() else {
        return Err("nothing is chosen".into());
    };
    let around = document.flow(first);
    for &module in modules {
        let spec = document.module(module).ok_or("there is no such module")?;
        if spec.is_core() {
            return Err(format!("{} is in every patch, and stays outside every flow", document.name(module).unwrap_or_default()));
        }
        if document.flow(module) != around {
            return Err("every module chosen must be in the same flow".into());
        }
    }
    let name = document.first_free_name("flow");
    let flow = document.add_named(Arc::new(Flow::default()), name);
    document.set_flow(flow, around).map_err(|e| e.to_string())?;
    for &module in modules {
        document.set_flow(module, Some(flow)).map_err(|e| e.to_string())?;
    }
    settle_modulations(document);
    Ok(flow)
}

/// Takes everything out of a flow into the flow around it, and deletes the flow.
pub fn dissolve_flow(document: &mut Document, flow: ModuleId) -> Result<(), String> {
    if !document.is_flow(flow) {
        return Err("that module is not a flow".into());
    }
    let around = document.flow(flow);
    for member in document.members(flow) {
        document.set_flow(member, around).map_err(|e| e.to_string())?;
    }
    document.remove(flow).map_err(|e| e.to_string())?;
    settle_modulations(document);
    Ok(())
}

/// Puts every modulation into the nearest flow that holds everything it joins.
fn settle_modulations(document: &mut Document) {
    let modulations: Vec<ModuleId> = document
        .modules()
        .filter(|(_, spec)| spec.is_modulation())
        .map(|(id, _)| id)
        .collect();
    for modulation in modulations {
        let joined: Vec<ModuleId> = document
            .connections()
            .filter_map(|(_, c)| {
                (c.from.module == modulation)
                    .then_some(c.to.module)
                    .or((c.to.module == modulation).then_some(c.from.module))
            })
            .filter(|&other| !document.module(other).is_some_and(|s| s.is_modulation()))
            .collect();
        let Some((&first, rest)) = joined.split_first() else {
            continue;
        };
        let mut shared = document.flow(first);
        for &other in rest {
            shared = shared.and_then(|flow| {
                let around = document.flows_around(other);
                std::iter::once(flow)
                    .chain(document.flows_around(flow))
                    .find(|candidate| around.contains(candidate))
            });
        }
        let _ = document.set_flow(modulation, shared);
    }
}

/// A control's face, as the protocol has it, its description worked out.
pub fn face(document: &Document, flow: ModuleId, control: ModuleId) -> Option<protocol::Face> {
    let faces = flows::interface(document, flow);
    let face = faces.iter().find(|face| face.control == control)?;
    let options = document
        .module(control)
        .map(|spec| match spec.settings().into_iter().find(|s| s.name == "options").map(|s| s.value) {
            Some(SettingValue::Text { text }) if face.kind == ControlType::Choice => options_of(&text),
            _ => Vec::new(),
        })
        .unwrap_or_default();
    Some(protocol::Face {
        label: face.label.clone(),
        category: face.category.clone(),
        kind: match face.kind {
            ControlType::Number => protocol::FaceKind::Number,
            ControlType::Choice => protocol::FaceKind::Choice,
            ControlType::SoundIn => protocol::FaceKind::SoundIn,
            ControlType::Out => protocol::FaceKind::Out,
            ControlType::Exposed => protocol::FaceKind::Exposed,
        },
        description: worked(&face.description, document, &faces, control),
        options,
        exposes: flows::exposed(document, flow, control).map(|(target, _)| target.number()),
        part: flows::exposed(document, flow, control).map(|(_, part)| part).unwrap_or_default(),
    })
}

/// A choice's options as its text has them, as the control reads them.
fn options_of(text: &str) -> Vec<String> {
    calmsynth_engine::modules::Control::choice("", text).option_names()
}

/// A name a formula may call a control by: its label with every run of what is not a letter or
/// a digit made one underscore.
pub fn formula_name(label: &str) -> String {
    let mut name = String::new();
    for c in label.trim().chars() {
        if c.is_alphanumeric() {
            name.push(c.to_ascii_lowercase());
        } else if !name.ends_with('_') {
            name.push('_');
        }
    }
    name.trim_matches('_').to_string()
}

/// A description with each formula in braces worked out: of `value`, the control's own value as
/// it rests, and of every other control of the flow by its label made a name ([`formula_name`]).
/// A formula that cannot be worked out is left as it was written, in braces.
pub fn worked(text: &str, document: &Document, faces: &[Face], control: ModuleId) -> String {
    let value = |control: ModuleId| f64::from(value_of(document, control));
    let values: Vec<(String, f64)> = faces
        .iter()
        .map(|face| (formula_name(&face.label), value(face.control)))
        .chain(std::iter::once(("value".to_string(), value(control))))
        .collect();
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let formula = &after[..close];
        match work_out(formula, &values) {
            Some(number) => out.push_str(&figures(number)),
            None => {
                out.push('{');
                out.push_str(formula);
                out.push('}');
            }
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

/// What a control is set to, for its description: its own rest, or for one that exposes an input,
/// that input's rest.
fn value_of(document: &Document, control: ModuleId) -> f32 {
    let exposed = document.flow(control).and_then(|flow| flows::exposed(document, flow, control));
    if let Some((target, part)) = exposed {
        let port = document
            .module(target)
            .and_then(|spec| spec.inputs().iter().position(|input| input.name == part));
        return port.and_then(|port| document.rest(target.port(port))).unwrap_or(0.0);
    }
    document.rest(control.port(0)).unwrap_or(0.0)
}

/// A formula worked out, each name in `values` standing for its number; none where it cannot be
/// read or is not a number.
pub fn work_out(formula: &str, values: &[(String, f64)]) -> Option<f64> {
    let mut text = String::new();
    let chars: Vec<char> = formula.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        if c.is_alphabetic() || c == '_' {
            let start = at;
            while at < chars.len() && (chars[at].is_alphanumeric() || chars[at] == '_') {
                at += 1;
            }
            let word: String = chars[start..at].iter().collect();
            let called = chars[at..].iter().find(|c| !c.is_whitespace()) == Some(&'(');
            match values.iter().rev().find(|(name, _)| *name == word.to_lowercase()) {
                Some((_, value)) if !called => text.push_str(&format!("({value:?})")),
                _ => text.push_str(&word),
            }
        } else {
            text.push(c);
            at += 1;
        }
    }
    let parsed = calmsynth_wavetables::Formula::parse(&text, calmsynth_wavetables::About::Function).ok()?;
    let value = parsed.value(&Nothing);
    value.is_finite().then_some(value)
}

/// A formula's scope with nothing in it: every variable 0.
struct Nothing;

impl calmsynth_wavetables::formula::Scope for Nothing {
    fn variable(&self, _: calmsynth_wavetables::formula::Variable) -> f64 {
        0.0
    }
    fn wave(&self, _: f64, _: Option<f64>) -> f64 {
        0.0
    }
    fn amplitude(&self, _: f64, _: Option<f64>) -> f64 {
        0.0
    }
    fn phase(&self, _: f64, _: Option<f64>) -> f64 {
        0.0
    }
    fn random(&self) -> f64 {
        0.0
    }
}

/// A number as a description says it: to three significant figures, and whole from 100 up, with
/// no exponent and no trailing zeros.
pub fn figures(number: f64) -> String {
    if number == 0.0 {
        return "0".into();
    }
    let size = number.abs().log10().floor() as i32;
    let places = (2 - size).max(0) as usize;
    let text = format!("{number:.places$}");
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text };
    if text == "-0" { "0".into() } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_said_to_three_figures() {
        assert_eq!(figures(1234.6), "1235");
        assert_eq!(figures(261.6256), "262");
        assert_eq!(figures(12.345), "12.3");
        assert_eq!(figures(0.5), "0.5");
        assert_eq!(figures(0.012345), "0.0123");
        assert_eq!(figures(-3.0), "-3");
        assert_eq!(figures(0.0), "0");
    }

    #[test]
    fn a_label_is_a_name_formulas_can_call() {
        assert_eq!(formula_name("Filter cutoff"), "filter_cutoff");
        assert_eq!(formula_name(" Osc 2: range "), "osc_2_range");
    }

    #[test]
    fn a_formula_names_controls_and_keeps_functions() {
        let values = vec![("value".to_string(), 5.0), ("exp".to_string(), 100.0)];
        assert_eq!(work_out("2 ^ value", &values), Some(32.0));
        // A function keeps its name though a control has it.
        assert_eq!(work_out("exp(0) + exp", &values), Some(101.0));
        assert_eq!(work_out("2 +", &values), None);
    }
}

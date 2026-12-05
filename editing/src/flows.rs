//! Flows as files and as gestures (docs/engine/flows.md): a flow saved to a flow file and
//! inserted from one, brought up to date from its file, made from modules and dissolved; and
//! the descriptions of controls, whose formulas in braces are worked out when the patch is sent.

use std::collections::BTreeMap;
use std::sync::Arc;

use calmsynth_engine::flows::{self, Face, faces_in};
use calmsynth_engine::gestures::{self, Insert};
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
    // A modulation from the note into the flow belongs to the patch, which holds both its ends,
    // and comes with the flow: every module it joins is kept or core.
    let core = |id: ModuleId| document.is_core(id);
    let joins_only_kept = |id: ModuleId| {
        document
            .connections()
            .filter(|(_, c)| c.from.module == id || c.to.module == id)
            .map(|(_, c)| if c.from.module == id { c.to.module } else { c.from.module })
            .all(|m| kept.contains(&m) || core(m))
    };
    let carried: Vec<ModuleId> = document
        .modules()
        .filter(|&(id, spec)| spec.is_modulation() && !kept.contains(&id) && joins_only_kept(id))
        .filter(|&(id, _)| document.connections().any(|(_, c)| c.from.module == id && kept.contains(&c.to.module)))
        .map(|(id, _)| id)
        .collect();
    kept.extend(carried);
    let mut alone = document.clone();
    let gone: Vec<ModuleId> =
        document.modules().filter(|&(id, _)| !kept.contains(&id) && !document.is_core(id)).map(|(id, _)| id).collect();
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

/// Writes a flow to a flow file, and has it remember the file. The file itself records none:
/// inserting it records where it is inserted from.
pub fn save_flow(document: &mut Document, flow: ModuleId, path: &str) -> Result<(), String> {
    set_text(document, flow, "file", path)?;
    let mut alone = flow_document(document, flow)?;
    set_text(&mut alone, flow, "file", "")?;
    let name = document.name(flow).map(str::to_string);
    let saved = calmsynth_patchfile::save(&alone, name.as_deref());
    let text = calmsynth_patchfile::to_text(&saved);
    std::fs::write(path, text).map_err(|error| format!("could not write the file: {error}"))
}

fn set_text(document: &mut Document, module: ModuleId, setting: &str, text: &str) -> Result<(), String> {
    let spec = document.spec(module).ok_or("there is no such module")?;
    let changed = spec.with_setting(setting, &SettingChange::Text(text.to_string())).map_err(|e| e.to_string())?;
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

/// Adds the flow a flow file holds into `into`, or into the patch itself, free, and has it
/// remember the file. Its connections to the note, the voice sum, and the output are made to
/// this patch's own.
pub fn insert_flow(document: &mut Document, path: &str, into: Option<ModuleId>) -> Result<Grafted, String> {
    insert_flow_at(document, path, Some(into), Insert::Free)
}

/// As [`insert_flow`], joined where `place` says, into the flow `into` says (its inner `None`
/// the patch itself) or, where it says none, the flow the place is in. Sound comes into the
/// flow through its sound in controls and leaves through its out controls: between two modules
/// the sound goes through them; before an input for sound the out controls go to it and what
/// came there goes to the sound in controls, and before a parameter they modulate it; beside a
/// module the out controls go wherever it goes. In a place, the out controls' connections to
/// the voice sum and the output as the file has them, and the sound in controls' from the note
/// or the voice sum, are not made, the place standing for them. A flow with no out control
/// joins nothing beside, its sound going where it was saved to go, and is refused between and
/// before.
pub fn insert_flow_at(
    document: &mut Document,
    path: &str,
    into: Option<Option<ModuleId>>,
    place: Insert,
) -> Result<Grafted, String> {
    let into = into.unwrap_or_else(|| gestures::flow_for(document, place));
    let mut grafted = insert_free(document, path, into)?;
    join_flow(document, grafted.made[0], place)?;
    grafted.made.dedup();
    Ok(grafted)
}

/// The flow a flow file holds in place of `module`, in its flow: what came into the module's
/// first input for sound goes to the flow's sound in controls, and where each of its outputs
/// went goes from the flow's out controls, the first output's from the first, and so on, the
/// last taking the rest; the module is then deleted, with the modulations it alone took part
/// in. A flow with no out control keeps its sound where it was saved to go. What is said: what
/// came in and is left unconnected, for a flow with no sound in.
pub fn replace_with_flow(document: &mut Document, path: &str, module: ModuleId) -> Result<Grafted, String> {
    let spec = document.module(module).ok_or("there is no such module")?;
    if document.is_core(module) {
        return Err("a module every patch has is not replaced".into());
    }
    let word = |e: calmsynth_engine::EditError| e.to_string();
    let sound_in = spec.inputs().iter().position(|input| input.audio);
    let arriving: Vec<(calmsynth_engine::ConnectionId, Connection)> =
        document.connections().filter(|(_, c)| Some(c.to) == sound_in.map(|port| module.port(port))).collect();
    let leaving: Vec<(calmsynth_engine::ConnectionId, Connection)> =
        document.connections().filter(|(_, c)| c.from.module == module).collect();
    let name = document.name(module).unwrap_or_default().to_string();
    let mut grafted = insert_free(document, path, document.flow(module))?;
    let flow = grafted.made[0];
    let faces = flows::interface(document, flow);
    let starts: Vec<End> = faces.iter().filter(|f| f.kind == ControlType::SoundIn).map(Face::outside).collect();
    let ends: Vec<End> = faces.iter().filter(|f| f.kind == ControlType::Out).map(Face::outside).collect();
    let is_core = |document: &Document, module: ModuleId| document.is_core(module);
    let standing: Vec<calmsynth_engine::ConnectionId> = document
        .connections()
        .filter(|(_, c)| {
            (!leaving.is_empty() && ends.contains(&c.from) && is_core(document, c.to.module))
                || (!arriving.is_empty() && starts.contains(&c.to) && is_core(document, c.from.module))
        })
        .map(|(id, _)| id)
        .collect();
    for id in standing {
        document.disconnect(id).map_err(word)?;
    }
    for &(id, came) in &arriving {
        document.disconnect(id).map_err(word)?;
        for &start in &starts {
            document.connect(came.from, start).map_err(word)?;
        }
    }
    if !arriving.is_empty() && starts.is_empty() {
        grafted.said.push(format!("what came into {name} is left unconnected."));
    }
    if !ends.is_empty() {
        for &(id, went) in &leaving {
            document.disconnect(id).map_err(word)?;
            let end = ends[(went.from.port).min(ends.len() - 1)];
            if let Ok(made) = document.connect_side(end, went.to, went.side) {
                document.set_combines(made.id, went.combines).map_err(word)?;
            }
        }
    }
    gestures::remove_module(document, module).map_err(word)?;
    Ok(grafted)
}

/// Joins a flow just inserted free where `place` says, by its sound in and out controls.
pub(crate) fn join_flow(document: &mut Document, flow: ModuleId, place: Insert) -> Result<(), String> {
    if place == Insert::Free {
        return Ok(());
    }
    let word = |e: calmsynth_engine::EditError| e.to_string();
    let faces = flows::interface(document, flow);
    let starts: Vec<End> = faces.iter().filter(|f| f.kind == ControlType::SoundIn).map(Face::outside).collect();
    let ends: Vec<End> = faces.iter().filter(|f| f.kind == ControlType::Out).map(Face::outside).collect();
    let is_core = |document: &Document, module: ModuleId| document.is_core(module);
    let standing: Vec<calmsynth_engine::ConnectionId> = document
        .connections()
        .filter(|(_, c)| {
            (ends.contains(&c.from) && is_core(document, c.to.module))
                || (starts.contains(&c.to) && is_core(document, c.from.module))
        })
        .map(|(id, _)| id)
        .collect();
    for id in standing {
        document.disconnect(id).map_err(word)?;
    }
    let nothing_out = "the flow has no out control, so nothing comes out of it to go there; insert it beside or free";
    match place {
        Insert::Free => {}
        Insert::Beside(module) => {
            let leaving: Vec<Connection> =
                document.connections().map(|(_, c)| c).filter(|c| c.from.module == module).collect();
            for &end in &ends {
                for went in &leaving {
                    if let Ok(made) = document.connect_side(end, went.to, went.side) {
                        document.set_combines(made.id, went.combines).map_err(word)?;
                    }
                }
            }
        }
        Insert::Between(connection) => {
            if ends.is_empty() {
                return Err(nothing_out.into());
            }
            if starts.is_empty() {
                return Err(
                    "the flow has no sound in control, so nothing goes into it; insert it before, beside, or free"
                        .into(),
                );
            }
            let was = document.connection(connection).ok_or("there is no such connection")?;
            document.disconnect(connection).map_err(word)?;
            for &start in &starts {
                document.connect(was.from, start).map_err(word)?;
            }
            for &end in &ends {
                let made = document.connect_side(end, was.to, was.side).map_err(word)?;
                document.set_combines(made.id, was.combines).map_err(word)?;
            }
        }
        Insert::Before(input) => {
            if ends.is_empty() {
                return Err(nothing_out.into());
            }
            let audio = document
                .module(input.module)
                .and_then(|spec| spec.inputs().get(input.port).copied())
                .ok_or("there is no such input")?
                .audio;
            if audio {
                if !starts.is_empty() {
                    let arriving: Vec<(calmsynth_engine::ConnectionId, Connection)> =
                        document.connections().filter(|(_, c)| c.to == input).collect();
                    for (id, came) in arriving {
                        document.disconnect(id).map_err(word)?;
                        for &start in &starts {
                            document.connect(came.from, start).map_err(word)?;
                        }
                    }
                }
                for &end in &ends {
                    document.connect(end, input).map_err(word)?;
                }
            } else {
                for &end in &ends {
                    gestures::connect(document, end, input).map_err(word)?;
                }
            }
        }
        Insert::Leaving(output) => {
            if ends.is_empty() {
                return Err(nothing_out.into());
            }
            document
                .module(output.module)
                .filter(|spec| output.port < spec.outputs().len())
                .ok_or("there is no such output")?;
            let leaving: Vec<(calmsynth_engine::ConnectionId, Connection)> =
                document.connections().filter(|(_, c)| c.from == output).collect();
            for (id, went) in leaving {
                if !starts.is_empty() {
                    document.disconnect(id).map_err(word)?;
                }
                for &end in &ends {
                    let made = document.connect_side(end, went.to, went.side).map_err(word)?;
                    document.set_combines(made.id, went.combines).map_err(word)?;
                }
            }
            for &start in &starts {
                document.connect(output, start).map_err(word)?;
            }
        }
    }
    Ok(())
}

/// [`insert_flow`] itself: the flow free in `into`.
fn insert_free(document: &mut Document, path: &str, into: Option<ModuleId>) -> Result<Grafted, String> {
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
    let chosen: Vec<ModuleId> =
        from.modules().filter(|&(id, spec)| !from.is_core(id) && !spec.is_modulation()).map(|(id, _)| id).collect();
    let fed = fed_by_voices(document);
    let mut grafted = graft_into(document, &from, &chosen, Graft::Insert(Insert::Free), Some(into))?;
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
    after_voices(document, made, &fed)?;
    Ok(grafted)
}

/// The voice sum, where the patch has one.
fn voice_sum(document: &Document) -> Option<ModuleId> {
    document.modules().find(|&(id, spec)| document.is_core(id) && spec.short_name() == "voice sum").map(|(id, _)| id)
}

/// The sound the voice sum gives straight to modules, not to modulations.
fn fed_by_voices(document: &Document) -> Vec<(calmsynth_engine::ConnectionId, Connection)> {
    let Some(sum) = voice_sum(document) else { return Vec::new() };
    document
        .connections()
        .filter(|(_, c)| c.from == sum.port(0) && document.module(c.to.module).is_some_and(|s| !s.is_modulation()))
        .collect()
}

/// A flow that carries the voice sum to the output, as an ensemble after the voices does, is put
/// between the voice sum and what it fed (`fed`, its connections before the flow came): what
/// within the flow went to the output goes there instead, so the voices are not heard both
/// through the flow and past it. Where the voice sum fed nothing, the flow's way to the output
/// stands.
fn after_voices(
    document: &mut Document,
    flow: ModuleId,
    fed: &[(calmsynth_engine::ConnectionId, Connection)],
) -> Result<(), String> {
    let word = |e: calmsynth_engine::EditError| e.to_string();
    let Some(sum) = voice_sum(document) else { return Ok(()) };
    let output = document.output();
    let within = document.within(flow);
    let takes = document.connections().any(|(_, c)| c.from.module == sum && within.contains(&c.to.module));
    let gives: Vec<(calmsynth_engine::ConnectionId, Connection)> =
        document.connections().filter(|(_, c)| within.contains(&c.from.module) && c.to.module == output).collect();
    if !takes || gives.is_empty() || fed.is_empty() {
        return Ok(());
    }
    for &(id, _) in &gives {
        document.disconnect(id).map_err(word)?;
    }
    for &(id, went) in fed {
        document.disconnect(id).map_err(word)?;
        for &(_, gave) in &gives {
            if let Ok(made) = document.connect_side(gave.from, went.to, went.side) {
                document.set_combines(made.id, went.combines).map_err(word)?;
            }
        }
    }
    Ok(())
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
    let path = calmsynth_patchfile::local_path(&path);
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
    // The player's pins, which an update keeps by label.
    let pinned: Vec<String> = faces
        .iter()
        .filter(|face| document.module(face.control).and_then(|spec| spec.as_control()).is_some_and(|c| c.pinned))
        .map(|face| face.label.clone())
        .collect();
    // What governs a module within from outside, or is governed from within, by the names within.
    let inside = document.within(flow);
    let governed: Vec<(calmsynth_engine::Governing, String)> = document
        .governings()
        .map(|(_, governing)| governing)
        .filter(|g| inside.contains(&g.from) != inside.contains(&g.to))
        .map(|g| {
            let within = if inside.contains(&g.from) { g.from } else { g.to };
            (g, document.name(within).unwrap_or_default().to_string())
        })
        .collect();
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
        if pinned.contains(&face.label)
            && let Some(spec) = trial.spec(face.control)
            && let Ok(changed) = spec.with_setting("pinned", &SettingChange::Switch(true))
        {
            trial.replace(face.control, changed).map_err(|e| e.to_string())?;
        }
        // An exposed input keeps where it was set.
        if kind == ControlType::Exposed
            && let Some((target, part)) = flows::exposed(&trial, made, face.control)
            && let Some(port) =
                trial.module(target).and_then(|spec| spec.inputs().iter().position(|input| input.name == part))
        {
            trial.set_rest(target.port(port), rest).map_err(|e| e.to_string())?;
        }
        for joined in joined {
            // A modulation into the control was left when the old control went; it is joined
            // to the new one, and anything else made again as it was.
            if trial.module(joined.other.module).is_none() {
                continue;
            }
            let (from, to) =
                if joined.into_control { (joined.other, face.outside()) } else { (face.outside(), joined.other) };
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
    // Governed again across the flow's edge, each module within found by its name.
    let now_inside = trial.within(made);
    for (was, name) in governed {
        let Some(&within) = now_inside.iter().find(|&&id| trial.name(id) == Some(name.as_str())) else {
            continue;
        };
        let (from, to) = if inside.contains(&was.from) { (within, was.to) } else { (was.from, within) };
        if let Ok(made) = trial.govern(from, to)
            && was.delayed
            && !made.delayed
        {
            let _ = trial.set_delayed(made.id, true);
        }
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
        document.module(module).ok_or("there is no such module")?;
        if document.is_core(module) {
            return Err(format!(
                "{} is in every patch, and stays outside every flow",
                document.name(module).unwrap_or_default()
            ));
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
    let modulations: Vec<ModuleId> =
        document.modules().filter(|(_, spec)| spec.is_modulation()).map(|(id, _)| id).collect();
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
                std::iter::once(flow).chain(document.flows_around(flow)).find(|candidate| around.contains(candidate))
            });
        }
        let _ = document.set_flow(modulation, shared);
    }
}

/// Puts a wavetable control's chosen table into the oscillator it names, where one of its tables
/// is chosen and the oscillator has a table setting; custom leaves the oscillator's own.
pub fn apply_wavetable_choice(document: &mut Document, control: ModuleId) -> Result<(), String> {
    let Some(flow) = document.flow(control) else {
        return Ok(());
    };
    let Some((target, _)) = flows::exposed(document, flow, control) else {
        return Ok(());
    };
    let spec = document.module(control).ok_or("there is no such module")?;
    if flows::control_type(spec) != Some(ControlType::Wavetable) {
        return Ok(());
    }
    let chosen = spec.settings().into_iter().find_map(|s| match s.value {
        SettingValue::Choice { chosen, .. } if s.name == "chosen" => Some(chosen),
        _ => None,
    });
    let tables = spec.tables();
    let Some((setting, table)) = chosen.and_then(|chosen| tables.get(chosen).cloned()) else {
        return Ok(());
    };
    let name = spec
        .settings()
        .into_iter()
        .find_map(|s| match s.value {
            SettingValue::Table { name } if s.name == setting => Some(name),
            _ => None,
        })
        .unwrap_or_default();
    let target_spec = document.module(target).ok_or("there is no such module")?;
    if !target_spec.settings().iter().any(|s| s.name == "table") {
        return Ok(());
    }
    let changed = target_spec
        .with_setting("table", &calmsynth_engine::settings::SettingChange::Table(table, name))
        .map_err(|e| e.to_string())?;
    document.replace(target, changed).map_err(|e| e.to_string())
}

/// A control's face, as the protocol has it, its description worked out.
pub fn face(document: &Document, flow: ModuleId, control: ModuleId) -> Option<protocol::Face> {
    let faces = flows::interface(document, flow);
    let face = faces.iter().find(|face| face.control == control)?;
    let options = document
        .module(control)
        .map(|spec| match spec.settings().into_iter().find(|s| s.name == "options").map(|s| s.value) {
            Some(SettingValue::Text { text }) if face.kind == ControlType::Choice => options_of(&text),
            _ => spec
                .settings()
                .into_iter()
                .find_map(|s| match s.value {
                    SettingValue::Choice { options, .. }
                        if s.name == "chosen" && face.kind == ControlType::Wavetable =>
                    {
                        Some(options.iter().map(|o| o.to_string()).collect())
                    }
                    _ => None,
                })
                .unwrap_or_default(),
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
            ControlType::Wavetable => protocol::FaceKind::Wavetable,
            ControlType::Section => protocol::FaceKind::Section,
        },
        description: worked(&face.description, document, &faces, control),
        options,
        exposes: flows::exposed(document, flow, control).map(|(target, _)| target.number()),
        part: flows::exposed(document, flow, control).map(|(_, part)| part).unwrap_or_default(),
        shown_by: document
            .module(control)
            .map(|spec| flows::text_setting(spec, "shown by").trim().to_string())
            .unwrap_or_default(),
        shown_on: document
            .module(control)
            .map(|spec| flows::categories(&flows::text_setting(spec, "shown on")))
            .unwrap_or_default(),
        fit: fit(document, flow, control, face.kind),
    })
}

/// What the fitter chooses at first of a control, where its maker set `fitted`: a number's rest in
/// its own range, or an exposed input's in the input's; nothing for an exposed setting or module.
fn fit(document: &Document, flow: ModuleId, control: ModuleId, kind: ControlType) -> Option<protocol::FaceFit> {
    let spec = document.module(control)?;
    let setting = |name: &str| spec.settings().into_iter().find(|s| s.name == name).map(|s| s.value);
    let confidence = match setting("fitted")? {
        SettingValue::Choice { chosen: 1, .. } => protocol::Confidence::Low,
        SettingValue::Choice { chosen: 2, .. } => protocol::Confidence::Middle,
        SettingValue::Choice { chosen: 3, .. } => protocol::Confidence::High,
        _ => return None,
    };
    let (lowest, highest) = match kind {
        ControlType::Number => match (setting("lowest")?, setting("highest")?) {
            (SettingValue::Number { value: a, .. }, SettingValue::Number { value: b, .. }) => {
                (a.min(b) as f32, a.max(b) as f32)
            }
            _ => return None,
        },
        ControlType::Exposed => {
            let (target, part) = flows::exposed(document, flow, control)?;
            let input = document.module(target)?.inputs().into_iter().find(|i| i.name == part && !i.audio)?;
            input.automation_range()
        }
        _ => return None,
    };
    (lowest < highest).then_some(protocol::FaceFit { confidence, lowest, highest })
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
        let port = document.module(target).and_then(|spec| spec.inputs().iter().position(|input| input.name == part));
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

/// A stream of numbers drawn from a seed: splitmix64, whose every seed gives a sequence of its
/// own, so a randomize given the same seed draws the same values.
pub(crate) struct Draws(pub(crate) u64);

impl Draws {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// From 0 up to 1.
    pub(crate) fn uniform(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// From the normal distribution of mean 0 and deviation 1, by Box and Muller.
    fn normal(&mut self) -> f64 {
        let u = 1.0 - self.uniform();
        let v = self.uniform();
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }

    /// One of the options by their weights; none where they are all 0.
    fn weighted(&mut self, weights: &[f64]) -> Option<usize> {
        let total: f64 = weights.iter().sum();
        let mut at = self.uniform() * total;
        if total <= 0.0 {
            return None;
        }
        for (k, &weight) in weights.iter().enumerate() {
            if at < weight {
                return Some(k);
            }
            at -= weight;
        }
        weights.iter().rposition(|&w| w > 0.0)
    }
}

/// Rolls the controls of a flow, or of one category of it, `category` its path outermost
/// first, empty for the whole flow (docs/engine/flows.md, section 7). Each control its maker
/// lets be randomized and the player has not pinned, hidden or not, is moved `amount` of the
/// way, from 0 to 1, towards a value drawn as its maker says: a number uniformly or by a normal
/// truncated to its range (drawn again until it falls inside, not held to the ends, which would
/// heap the ends), in equal ratios for hertz, times, and multipliers; a choice by its weights,
/// taken with a chance of `amount`. How many were moved.
pub fn randomize(
    document: &mut Document,
    flow: ModuleId,
    category: &[String],
    amount: f64,
    seed: u64,
) -> Result<usize, String> {
    roll(document, flow, category, amount, &mut Draws(seed), &mut Vec::new())
}

/// As [`randomize`], drawing from `draws`, and adding what it moved to `changes`.
pub(crate) fn roll(
    document: &mut Document,
    flow: ModuleId,
    category: &[String],
    amount: f64,
    draws: &mut Draws,
    changes: &mut Vec<crate::randomize::Change>,
) -> Result<usize, String> {
    use crate::randomize::Change;
    if !document.is_flow(flow) {
        return Err("that module is not a flow".into());
    }
    let amount = amount.clamp(0.0, 1.0);
    let mut moved = 0;
    let within = |path: &[String]| {
        path.len() >= category.len() && path.iter().zip(category).all(|(a, b)| a.eq_ignore_ascii_case(b.trim()))
    };
    for face in flows::interface(document, flow) {
        if !within(&face.category) {
            continue;
        }
        let Some(control) = document.module(face.control).and_then(|spec| spec.as_control()).cloned() else {
            continue;
        };
        if !control.randomized || control.pinned {
            continue;
        }
        match control.kind {
            ControlType::Number => {
                let (low, high) = control.random_range();
                let ratios = control.random_in_ratios();
                let into = |x: f64| if ratios { x.ln() } else { x };
                let out = |y: f64| if ratios { y.exp() } else { y };
                let (a, b) = (into(low), into(high));
                let drawn = match control.distribution {
                    calmsynth_engine::modules::Distribution::Uniform => a + draws.uniform() * (b - a),
                    calmsynth_engine::modules::Distribution::Normal => {
                        let (mean, sigma) = (a + control.mean * (b - a), control.sigma * (b - a));
                        let mut drawn = None;
                        for _ in 0..64 {
                            let y = mean + sigma * draws.normal();
                            if (a..=b).contains(&y) {
                                drawn = Some(y);
                                break;
                            }
                        }
                        // A mean far outside the range, or no sigma: as near as the range lets.
                        drawn.unwrap_or(mean.clamp(a, b))
                    }
                };
                let rest = f64::from(document.rest(face.control.port(0)).unwrap_or(low as f32));
                let was = if ratios && rest <= 0.0 { a } else { into(rest) };
                let value = out(was + amount * (drawn - was)) as f32;
                let before = document.rest_set(face.control.port(0));
                document.set_rest(face.control.port(0), value).map_err(|e| e.to_string())?;
                changes.push(Change::Rest { input: face.control.port(0), before, after: value });
                moved += 1;
            }
            ControlType::Choice => {
                let weights = control.option_weights(control.option_names().len());
                let (take, pick) = (draws.uniform(), draws.weighted(&weights));
                if let Some(pick) = pick.filter(|_| take < amount) {
                    let before = document.rest_set(face.control.port(0));
                    document.set_rest(face.control.port(0), (pick + 1) as f32).map_err(|e| e.to_string())?;
                    changes.push(Change::Rest { input: face.control.port(0), before, after: (pick + 1) as f32 });
                    moved += 1;
                }
            }
            ControlType::Wavetable => {
                let weights = control.option_weights(control.table_options().len());
                let (take, pick) = (draws.uniform(), draws.weighted(&weights));
                if let Some(pick) = pick.filter(|_| take < amount) {
                    set_chosen(document, face.control, pick)?;
                    changes.push(Change::Chosen { control: face.control, before: control.chosen, after: pick });
                    moved += 1;
                }
            }
            _ => {}
        }
    }
    Ok(moved)
}

/// A wavetable control's table chosen, put into its oscillator.
pub(crate) fn set_chosen(document: &mut Document, control: ModuleId, chosen: usize) -> Result<(), String> {
    let spec = document.spec(control).ok_or("there is no such module")?;
    let changed = spec.with_setting("chosen", &SettingChange::Choice(chosen)).map_err(|e| e.to_string())?;
    document.replace(control, changed).map_err(|e| e.to_string())?;
    apply_wavetable_choice(document, control)
}

/// Sets controls where a randomize found them: a number's or a choice's rest, or a wavetable
/// control's table chosen.
pub fn set_controls(document: &mut Document, values: &[(ModuleId, f32)]) -> Result<(), String> {
    for &(control, value) in values {
        let kind = document.module(control).and_then(|spec| spec.as_control()).map(|c| c.kind);
        match kind {
            Some(ControlType::Wavetable) => set_chosen(document, control, value.max(0.0) as usize)?,
            Some(_) => document.set_rest(control.port(0), value).map_err(|e| e.to_string())?,
            None => return Err("that module is not a control".into()),
        }
    }
    Ok(())
}

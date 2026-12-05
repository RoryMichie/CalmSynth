//! Inserting from another patch (docs/controller/dialogs.md, section 4): modules chosen from a patch
//! in a file are added to this one with their settings, rests, voicing, and the connections among
//! them, and joined where the insert says, as a module of the catalogue is.
//!
//! What is chosen is a set of modules; neither the note, the voice sum, nor the output may be
//! chosen, nor a modulation, which comes with the chosen modules when everything it joins comes
//! too. The chosen modules' connections to the note, the voice sum, and the output are made to
//! this patch's own. An end is a chosen module that feeds nothing chosen, but by a delayed
//! connection, which closes a cycle and so leads back; and every end is joined
//! to where the insert is; a start is a chosen module whose sound input nothing chosen feeds, and
//! where the insert is in a path of sound, every start takes what came into the place. So two
//! filters and the oscillator feeding them, inserted before the voice sum, are the oscillator
//! into both filters and both into the voice sum. Where the insert is in a path, the ends'
//! connections to the voice sum and the output are not made, and the starts' from the note or
//! the voice sum to their sound input, the place standing for them.
//!
//! What fed a chosen module from a module not chosen is lost, and said, but for a start's sound
//! where the place stands for it; so is a module renamed, and a macro already used here.

use std::collections::{BTreeMap, BTreeSet};

use calmsynth_engine::gestures::{self, Insert};
use calmsynth_engine::settings::SettingValue;
use calmsynth_engine::{Connection, ConnectionId, Document, End, ModuleId, ModuleSpec, Side, Signal, minimixer};

/// Where the chosen modules go: as an insert of one module would, or in place of a module.
#[derive(Clone, Copy, Debug)]
pub enum Graft {
    Insert(Insert),
    Replace(ModuleId),
}

/// What an insert from a patch made: the modules added, not the modulations, in the order the
/// other patch had them; and what is to be said of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grafted {
    pub made: Vec<ModuleId>,
    pub said: Vec<String>,
    /// Whether the sound at the place now goes through what was added, rather than what was
    /// added only joining it.
    pub(crate) through: bool,
    /// Where each module of the other patch that was added is here, modulations too.
    pub(crate) added: BTreeMap<ModuleId, ModuleId>,
}

/// The first input of a module for sound that it listens to.
fn sound_input(spec: &dyn ModuleSpec) -> Option<usize> {
    spec.inputs().iter().position(|input| input.audio && input.used)
}

/// The module of this patch that is the core module `spec` is in another: the note, the voice
/// sum, or the output.
fn core_here(document: &Document, spec: &dyn ModuleSpec) -> Option<ModuleId> {
    document.modules().find(|&(id, here)| document.is_core(id) && here.name() == spec.name()).map(|(id, _)| id)
}

/// Whether `name` is what a module of its kind is called with a number, "VA1", and so is numbered
/// afresh here.
fn numbered(name: &str, spec: &dyn ModuleSpec) -> bool {
    [spec.short_name().to_string(), format!("free {}", spec.short_name())].iter().any(|stem| {
        name.strip_prefix(stem.as_str())
            .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
    })
}

fn macro_number(spec: &dyn ModuleSpec) -> Option<i64> {
    (spec.name() == "macro")
        .then(|| {
            spec.settings().into_iter().find_map(|setting| match setting.value {
                SettingValue::Whole { value, .. } if setting.name == "macro" => Some(value),
                _ => None,
            })
        })
        .flatten()
}

/// Adds `chosen`, modules of `from`, to `document` where `graft` says. Everything is checked
/// before anything is added, and the caller keeps the document only where it is done.
pub fn graft(document: &mut Document, from: &Document, chosen: &[ModuleId], graft: Graft) -> Result<Grafted, String> {
    graft_into(document, from, chosen, graft, None)
}

/// As [`graft`], into the flow `into` says where it says one (its inner `None` the patch
/// itself), and otherwise into the flow the place is in. A module a flow held in the other patch
/// goes into that flow's copy, where the flow comes too.
pub fn graft_into(
    document: &mut Document,
    from: &Document,
    chosen: &[ModuleId],
    graft: Graft,
    into: Option<Option<ModuleId>>,
) -> Result<Grafted, String> {
    let into = into.unwrap_or_else(|| match graft {
        Graft::Insert(how) => gestures::flow_for(document, how),
        Graft::Replace(module) => document.flow(module),
    });
    let name_of = |id: ModuleId| from.name(id).unwrap_or_default().to_string();
    let mut picked = BTreeSet::new();
    for &id in chosen {
        let spec = from.module(id).ok_or("that patch has no such module")?;
        if from.is_core(id) {
            return Err(format!("{} is in every patch, and cannot be inserted", name_of(id)));
        }
        if spec.is_modulation() {
            return Err("a modulation comes with what it joins, and is not chosen".into());
        }
        picked.insert(id);
    }
    if picked.is_empty() {
        return Err("nothing is chosen".into());
    }
    let connections: Vec<(ConnectionId, Connection)> = from.connections().collect();
    let is_core = |id: ModuleId| from.is_core(id);
    let is_modulation = |id: ModuleId| from.module(id).is_some_and(|s| s.is_modulation());
    // The modulations that come: those all of whose ends come, chosen, core, or another that
    // comes, with at least one chosen module among what they join, found until none is added.
    let mut brought: BTreeSet<ModuleId> = picked.clone();
    loop {
        let mut added = false;
        for (id, spec) in from.modules() {
            if !spec.is_modulation() || brought.contains(&id) {
                continue;
            }
            let joined: Vec<ModuleId> = connections
                .iter()
                .filter_map(|(_, c)| {
                    (c.from.module == id).then_some(c.to.module).or((c.to.module == id).then_some(c.from.module))
                })
                .collect();
            if !joined.is_empty()
                && joined.iter().all(|&m| brought.contains(&m) || is_core(m))
                && joined.iter().any(|&m| brought.contains(&m))
            {
                brought.insert(id);
                added = true;
            }
        }
        if !added {
            break;
        }
    }
    // What each chosen module feeds among the chosen, through modulations that come.
    let feeds_chosen = |start: ModuleId| {
        let mut seen = BTreeSet::new();
        let mut going = vec![start];
        while let Some(at) = going.pop() {
            // A delayed connection closes a cycle, and does not make what it leaves from feed
            // what it reaches: the patch without its delayed connections has no cycle, so
            // something chosen always feeds nothing chosen.
            for (_, c) in connections.iter().filter(|(_, c)| c.from.module == at && !c.delayed) {
                let to = c.to.module;
                if picked.contains(&to) && to != start {
                    return true;
                }
                if is_modulation(to) && brought.contains(&to) && seen.insert(to) {
                    going.push(to);
                }
            }
        }
        false
    };
    let ends: Vec<ModuleId> = picked.iter().copied().filter(|&m| !feeds_chosen(m)).collect();
    if ends.is_empty() {
        return Err("everything chosen feeds something else chosen, so nothing comes out".into());
    }
    // A start's sound input, where nothing that comes feeds it.
    let starts: Vec<(ModuleId, usize)> = picked
        .iter()
        .filter_map(|&m| {
            let spec = from.module(m)?;
            // What makes sound, inserted, takes none from the place: its inputs for sound are a
            // way back into it.
            if matches!(graft, Graft::Insert(_)) && minimixer::makes_sound(spec.name()) {
                return None;
            }
            let input = sound_input(spec)?;
            let fed = connections.iter().any(|(_, c)| c.to == m.port(input) && brought.contains(&c.from.module));
            (!fed).then_some((m, input))
        })
        .collect();

    // Where it goes, checked before anything is added.
    let (placed, takes_sound) = match graft {
        Graft::Insert(Insert::Free) => (false, false),
        Graft::Insert(Insert::Beside(module)) => {
            document.module(module).ok_or("there is no such module here")?;
            (true, false)
        }
        Graft::Insert(Insert::Between(connection)) => {
            document.connection(connection).ok_or("there is no such connection here")?;
            if starts.is_empty() {
                return Err("nothing chosen takes sound in, to go between".into());
            }
            (true, true)
        }
        Graft::Insert(Insert::Before(end)) => {
            let input = document
                .module(end.module)
                .ok_or("there is no such module here")?
                .inputs()
                .get(end.port)
                .copied()
                .ok_or("there is no such input here")?;
            (true, input.audio)
        }
        Graft::Insert(Insert::Leaving(end)) => {
            document
                .module(end.module)
                .ok_or("there is no such module here")?
                .outputs()
                .get(end.port)
                .ok_or("there is no such output here")?;
            (true, true)
        }
        Graft::Replace(module) => {
            document.module(module).ok_or("there is no such module here")?;
            if document.is_core(module) {
                return Err("a module every patch has is not replaced".into());
            }
            (true, true)
        }
    };

    let mut said = Vec::new();
    // The modules, in the other patch's order, each named as it was where it can be.
    let mut here: BTreeMap<ModuleId, ModuleId> = BTreeMap::new();
    let mut made = Vec::new();
    for (id, spec) in from.modules().filter(|(id, _)| brought.contains(id)) {
        let was = name_of(id);
        let name = if spec.is_modulation() {
            document.first_free_name(spec.short_name())
        } else if numbered(&was, spec) {
            let stem = was.trim_end_matches(|c: char| c.is_ascii_digit());
            document.first_free_name(stem)
        } else if document.modules().any(|(m, _)| document.name(m) == Some(was.as_str())) {
            document.first_free_name(&was)
        } else {
            was.clone()
        };
        if !spec.is_modulation() && name != was {
            said.push(format!("{was} is {name} here."));
        }
        if let Some(number) = macro_number(spec) {
            if let Some((user, _)) = document.modules().find(|(_, other)| macro_number(*other) == Some(number)) {
                let user = document.name(user).unwrap_or_default();
                said.push(format!("macro {number} is used here already, by {user}."));
            }
        }
        let added = document.add_named(from.spec(id).expect("the patch's own module"), name);
        if let Some(voicing) = from.voicing(id) {
            let _ = document.set_voicing(added, voicing);
        }
        if from.tempo_synced(id) == Some(true) {
            let _ = document.set_tempo_synced(added, true);
        }
        if from.stacked(id) > 1 {
            let _ = document.set_stacked(added, from.stacked(id));
        }
        for (port, input) in spec.inputs().iter().enumerate() {
            let rest = from.rest_set(id.port(port)).unwrap_or(input.rest);
            document.set_rest(added.port(port), rest).map_err(|e| e.to_string())?;
        }
        here.insert(id, added);
        if !spec.is_modulation() {
            made.push(added);
        }
    }

    // Each into its flow: the copy of the one that held it, or where the graft goes.
    for (&id, &added) in &here {
        let flow = match from.flow(id) {
            Some(flow) if here.contains_key(&flow) => Some(here[&flow]),
            _ => into,
        };
        document.set_flow(added, flow).map_err(|e| e.to_string())?;
    }

    // The connections among them, and to the core modules, as they were.
    let start_inputs: Vec<End> = starts.iter().map(|&(m, input)| m.port(input)).collect();
    let end_set: BTreeSet<ModuleId> = ends.iter().copied().collect();
    for (_, c) in &connections {
        let (from_in, to_in) = (brought.contains(&c.from.module), brought.contains(&c.to.module));
        let map = |end: End| -> Option<End> {
            if let Some(&m) = here.get(&end.module) {
                return Some(m.port(end.port));
            }
            let spec = from.module(end.module)?;
            from.is_core(end.module).then(|| core_here(document, spec)).flatten().map(|m| m.port(end.port))
        };
        match (from_in, to_in) {
            (true, true) => {}
            (true, false) if is_core(c.to.module) => {
                // The place stands for an end's sound into the voice sum or the output.
                let into_sound = from
                    .module(c.to.module)
                    .and_then(|s| s.inputs().get(c.to.port).copied())
                    .is_some_and(|input| input.audio);
                if placed && into_sound && end_set.contains(&c.from.module) {
                    continue;
                }
            }
            (false, true) if is_core(c.from.module) => {
                if takes_sound && start_inputs.contains(&c.to) {
                    continue;
                }
            }
            (false, true) => {
                lost(from, c, &brought, &start_inputs, takes_sound, &mut said);
                continue;
            }
            _ => continue,
        }
        let (Some(a), Some(b)) = (map(c.from), map(c.to)) else {
            continue;
        };
        let made = document.connect_side(a, b, c.side).map_err(|e| e.to_string())?;
        document.set_combines(made.id, c.combines).map_err(|e| e.to_string())?;
        if c.delayed && !made.delayed {
            document.set_delayed(made.id, true).map_err(|e| e.to_string())?;
        }
    }

    // What a metamodule governs, where both came.
    for (_, governing) in from.governings() {
        if let (Some(&a), Some(&b)) = (here.get(&governing.from), here.get(&governing.to))
            && let Ok(made) = document.govern(a, b)
            && governing.delayed
            && !made.delayed
        {
            document.set_delayed(made.id, true).map_err(|e| e.to_string())?;
        }
    }

    // Joined where the insert is.
    let start_here: Vec<End> = starts.iter().map(|&(m, input)| here[&m].port(input)).collect();
    let end_here: Vec<ModuleId> = ends.iter().map(|m| here[m]).collect();
    let word = |e: calmsynth_engine::EditError| e.to_string();
    match graft {
        Graft::Insert(Insert::Free) => {}
        Graft::Insert(Insert::Between(connection)) => {
            let was = document.connection(connection).expect("checked");
            document.disconnect(connection).map_err(word)?;
            for &start in &start_here {
                document.connect(was.from, start).map_err(word)?;
            }
            for end in onward(document, &end_here) {
                let made = document.connect_side(end, was.to, was.side).map_err(word)?;
                document.set_combines(made.id, was.combines).map_err(word)?;
            }
        }
        // An input that takes an oscillator's copies is joined by them alone.
        Graft::Insert(Insert::Before(end)) if takes_copies(document, end) => {
            let signal = document.module(end.module).expect("checked").inputs()[end.port].signal;
            for &module in &end_here {
                let spec = document.module(module).expect("added");
                let port = spec
                    .outputs()
                    .iter()
                    .position(|output| output.signal == signal)
                    .ok_or_else(|| word(calmsynth_engine::EditError::Copies))?;
                document.connect(module.port(port), end).map_err(word)?;
            }
        }
        Graft::Insert(Insert::Before(end)) if !takes_sound => {
            for &module in &end_here {
                gestures::connect(document, module.port(0), end).map_err(word)?;
            }
        }
        Graft::Insert(Insert::Before(end)) => {
            if !start_here.is_empty() {
                let arriving: Vec<(ConnectionId, Connection)> =
                    document.connections().filter(|(_, c)| c.to == end).collect();
                for (id, came) in arriving {
                    document.disconnect(id).map_err(word)?;
                    for &start in &start_here {
                        document.connect(came.from, start).map_err(word)?;
                    }
                }
            }
            for from in onward(document, &end_here) {
                document.connect_side(from, end, Side::Both).map_err(word)?;
            }
        }
        Graft::Insert(Insert::Beside(module)) => {
            let leaving: Vec<Connection> =
                document.connections().map(|(_, c)| c).filter(|c| c.from.module == module).collect();
            for &end in &end_here {
                join(document, end, &leaving);
            }
        }
        Graft::Insert(Insert::Leaving(output)) => {
            let leaving: Vec<(ConnectionId, Connection)> =
                document.connections().filter(|(_, c)| c.from == output).collect();
            for (id, went) in leaving {
                if !start_here.is_empty() {
                    document.disconnect(id).map_err(word)?;
                }
                for end in onward(document, &end_here) {
                    let made = document.connect_side(end, went.to, went.side).map_err(word)?;
                    document.set_combines(made.id, went.combines).map_err(word)?;
                }
            }
            for &start in &start_here {
                document.connect(output, start).map_err(word)?;
            }
        }
        Graft::Replace(module) => {
            let spec = document.module(module).expect("checked");
            let replaced = document.name(module).unwrap_or_default().to_string();
            let input = sound_input(spec);
            let arriving: Vec<(ConnectionId, Connection)> =
                document.connections().filter(|(_, c)| Some(c.to) == input.map(|input| module.port(input))).collect();
            let leaving: Vec<(ConnectionId, Connection)> =
                document.connections().filter(|(_, c)| c.from.module == module).collect();
            // What else came into it goes with it, and is said.
            for (_, c) in document
                .connections()
                .filter(|(_, c)| c.to.module == module && Some(c.to) != input.map(|input| module.port(input)))
            {
                let mut source = c.from.module;
                while document.module(source).is_some_and(|s| s.is_modulation()) {
                    match document.connections().find(|(_, d)| d.to == source.port(0)) {
                        Some((_, d)) => source = d.from.module,
                        None => break,
                    }
                }
                let port = spec.inputs().get(c.to.port).map_or("", |i| i.name);
                let source = document.name(source).unwrap_or_default();
                said.push(format!("{source} no longer reaches {replaced}'s {port}, which goes."));
            }
            for &(id, _) in arriving.iter().chain(&leaving) {
                document.disconnect(id).map_err(word)?;
            }
            if !arriving.is_empty() && start_here.is_empty() {
                said.push(format!("what came into {replaced} is left unconnected."));
            }
            for (_, came) in &arriving {
                for &start in &start_here {
                    document.connect(came.from, start).map_err(word)?;
                }
            }
            let leaving: Vec<Connection> = leaving.into_iter().map(|(_, c)| c).collect();
            for &end in &end_here {
                join(document, end, &leaving);
            }
            gestures::remove_module(document, module).map_err(word)?;
        }
    }
    let through = takes_sound && !start_here.is_empty();
    Ok(Grafted { made, said, through, added: here })
}

/// Whether an input takes an oscillator's copies.
pub(crate) fn takes_copies(document: &Document, end: End) -> bool {
    document
        .module(end.module)
        .and_then(|spec| spec.inputs().get(end.port).map(|input| matches!(input.signal, Signal::Many(_))))
        .unwrap_or(false)
}

/// The outputs the ends give the sound on from, as [`gestures::onward`] has each.
fn onward(document: &Document, ends: &[ModuleId]) -> Vec<End> {
    ends.iter()
        .flat_map(|&end| {
            let ports = document.module(end).map_or_else(|| vec![0], gestures::onward);
            ports.into_iter().map(move |port| end.port(port))
        })
        .collect()
}

/// Joins an end to where `leaving` went, each as it went there; a pair already joined is left.
/// Each of its outputs takes where the same of those left went, or its last, but an end whose
/// outputs are one sound in parts goes there from every part.
fn join(document: &mut Document, end: ModuleId, leaving: &[Connection]) {
    let (outputs, parts) = document
        .module(end)
        .map_or((1, None), |spec| (spec.outputs().len().max(1), spec.gives_parts().then(|| gestures::onward(spec))));
    for went in leaving {
        let ports = parts.clone().unwrap_or_else(|| vec![went.from.port.min(outputs - 1)]);
        for port in ports {
            if let Ok(made) = document.connect_side(end.port(port), went.to, went.side) {
                let _ = document.set_combines(made.id, went.combines);
            }
        }
    }
}

/// Says what a chosen module loses: a connection to it from a module not chosen, or a modulation
/// of it whose modulator is not; but not a start's sound, where the place stands for it.
fn lost(
    from: &Document,
    c: &Connection,
    brought: &BTreeSet<ModuleId>,
    start_inputs: &[End],
    takes_sound: bool,
    said: &mut Vec<String>,
) {
    if takes_sound && start_inputs.contains(&c.to) {
        return;
    }
    let name = |id: ModuleId| from.name(id).unwrap_or_default().to_string();
    let input =
        |end: End| from.module(end.module).and_then(|s| s.inputs().get(end.port).map(|i| i.name)).unwrap_or_default();
    let is_modulation = |id: ModuleId| from.module(id).is_some_and(|s| s.is_modulation());
    if !is_modulation(c.from.module) {
        said.push(format!(
            "{}'s {} loses its connection from {}, which was not chosen.",
            name(c.to.module),
            input(c.to),
            name(c.from.module)
        ));
        return;
    }
    // A modulation not brought: say what moved it, through any modulations before it.
    let mut source = c.from.module;
    let mut seen = BTreeSet::new();
    while is_modulation(source) && seen.insert(source) {
        match from.connections().find(|(_, d)| d.to == source.port(0)) {
            Some((_, d)) => source = d.from.module,
            None => break,
        }
    }
    if brought.contains(&source) {
        return;
    }
    said.push(format!(
        "{}'s {} loses its modulation from {}, which was not chosen.",
        name(c.to.module),
        input(c.to),
        name(source)
    ));
}

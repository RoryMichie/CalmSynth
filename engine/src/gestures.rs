//! The controller's gestures: edits of the patch as a player makes them, each one or a few of the
//! document's own edits with the patch's rules about them, as docs/engine/graph.md, section 7,
//! and docs/controller/tree.md have them: connections make a modulation where they join anything but sound to sound;
//! deleting a module or a connection puts back together what it leaves apart; the output, the
//! voice sum, and the note are part of every patch and are neither deleted nor added; and new
//! modules are inserted between, before, or beside what the player is on, or free of anything.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::document::{ConnectionId, Document, EditError, End, ModuleId, Side};
use crate::module::{Half, ModuleSpec};

/// Where a new module goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Insert {
    /// Into a connection: a to b becomes a to it to b.
    Between(ConnectionId),
    /// Before an input. Before one for sound, everything connected to the input is connected to
    /// it instead, and it to the input; one with no input for sound to take them up, an
    /// oscillator say, is connected to the input beside what is there, which stays (Rory, 30
    /// September 2026). Before a parameter, it is made as [`Insert::Free`] makes it, an
    /// oscillator free running and for all voices, and connected to the parameter as a player
    /// connects it, by a modulation or straight into a gate; what was connected there stays
    /// (Rory, 29 September 2026).
    Before(End),
    /// Before the connections leaving an output (Rory, 25 October 2026): the output is connected
    /// to it, and everything the output was connected to, modulations too, is connected from it
    /// instead, each to the same side, adding or multiplying as it did. One with no input for
    /// sound to take the output up, an oscillator say, is connected beside the output, to
    /// wherever it goes, which stays; an output connected to nothing is connected to it alone.
    Leaving(End),
    /// Beside a module: it is connected to wherever that module is.
    Beside(ModuleId),
    /// Connected to nothing, and named so: "free VA1".
    Free,
}

fn spec(document: &Document, module: ModuleId) -> Result<&dyn ModuleSpec, EditError> {
    document.module(module).ok_or(EditError::NoSuchModule)
}

/// Connects an output to an input: straight, where both are sound or the input takes its signal straight, and
/// otherwise by way of a new modulation, starting at the depth the input declares, and adding or multiplying as the input
/// usually has it.
pub fn connect(document: &mut Document, from: End, to: End) -> Result<(), EditError> {
    connect_side(document, from, to, Side::Both)
}

/// As [`connect`], to one side of an input with two channels, or to both: the left and right of
/// a cutoff, say, each moved by a modulator of its own.
pub fn connect_side(document: &mut Document, from: End, to: End, side: Side) -> Result<(), EditError> {
    let output = *spec(document, from.module)?.outputs().get(from.port).ok_or(EditError::NoSuchPort)?;
    let input = *spec(document, to.module)?.inputs().get(to.port).ok_or(EditError::NoSuchPort)?;
    if output.in_units && !input.audio {
        take_up(document, from, to, side)
    } else if (output.audio && input.audio) || input.straight || output.numbers {
        document.connect_side(from, to, side).map(drop)
    } else {
        let (minimum, maximum) = input.depth;
        document.modulate_side(from, to, side, minimum, maximum).map(drop)
    }
}

/// Connects an output in the units of what it goes to, a morph's target, straight to a parameter,
/// adding. Where nothing went from the output before, the target takes up the input's rest in
/// every snapshot, in its unit and the space that suits it, and the input then rests at 0, so
/// that nothing is heard to change until a snapshot is.
fn take_up(document: &mut Document, from: End, to: End, side: Side) -> Result<(), EditError> {
    let first = !document.connections().any(|(_, c)| c.from == from);
    let made = document.connect_side(from, to, side)?;
    document.set_combines(made.id, crate::module::Combines::Adds)?;
    if !first {
        return Ok(());
    }
    let input = spec(document, to.module)?.inputs()[to.port];
    let rest = document.rest(to).unwrap_or(input.rest);
    let target = from.port + 1;
    let mut morph = document.spec(from.module).ok_or(EditError::NoSuchModule)?;
    let snapshots = morph
        .settings()
        .into_iter()
        .filter(|setting| setting.name.starts_with(&format!("target {target} snapshot ")))
        .map(|setting| setting.name)
        .collect::<Vec<_>>();
    let unit = crate::modules::unit_index(input.unit);
    let changes = snapshots
        .into_iter()
        .map(|name| (name.to_string(), crate::settings::SettingChange::Number(f64::from(rest))))
        .chain([
            (format!("target {target} unit"), crate::settings::SettingChange::Choice(unit)),
            (
                format!("target {target} space"),
                crate::settings::SettingChange::Choice(usize::from(crate::modules::unit_is_exponential(input.unit))),
            ),
        ]);
    for (name, change) in changes {
        // A module of another kind with outputs in units has no snapshots to take up.
        if let Ok(changed) = morph.with_setting(&name, &change) {
            morph = changed;
        }
    }
    document.replace(from.module, morph)?;
    document.set_rest(to, 0.0)
}

/// The connections of a module's sound: those arriving at its inputs for sound, and those
/// leaving its outputs of sound.
fn sound_through(
    document: &Document,
    module: ModuleId,
) -> Result<(Vec<crate::Connection>, Vec<crate::Connection>), EditError> {
    let spec = spec(document, module)?;
    let (inputs, outputs) = (spec.inputs(), spec.outputs());
    let arriving = document
        .connections()
        .map(|(_, connection)| connection)
        .filter(|connection| connection.to.module == module && inputs[connection.to.port].audio)
        .collect();
    let leaving = document
        .connections()
        .map(|(_, connection)| connection)
        .filter(|connection| connection.from.module == module && outputs[connection.from.port].audio)
        .collect();
    Ok((arriving, leaving))
}

/// Whether an output brings a signal for every voice: its module is per voice, is not where the
/// voices are summed, and the output is of its voice half, as [`Document::per_voice`] settles it.
fn brings_voices(document: &Document, per_voice: &BTreeSet<ModuleId>, output: End) -> bool {
    per_voice.contains(&output.module)
        && document.module(output.module).is_some_and(|spec| {
            !spec.sums_voices() && spec.outputs().get(output.port).is_none_or(|port| port.half == Half::Voice)
        })
}

/// Of where a module's sound went, `leaving`, those `from` may be joined to in its place. A
/// source for every voice is joined only to a module per voice: joined to the output or a global
/// module, past the voice sum, its voices would be summed there without the sum's amplitude and
/// what moves it, which is a different sound and not the same one rerouted. `per_voice` is as the
/// patch was before the edit.
fn joinable(
    document: &Document,
    per_voice: &BTreeSet<ModuleId>,
    from: End,
    leaving: &[crate::Connection],
) -> Vec<crate::Connection> {
    let voices = brings_voices(document, per_voice, from);
    leaving.iter().filter(|went| !voices || per_voice.contains(&went.to.module)).copied().collect()
}

/// Joins `from` to where `leaving` went, each as it went there, to the same side, adding or
/// multiplying; a pair already joined is left as it is.
fn join(document: &mut Document, from: End, leaving: &[crate::Connection]) {
    for went in leaving {
        if let Ok(made) = document.connect_side(from, went.to, went.side) {
            let _ = document.set_combines(made.id, went.combines);
        }
    }
}

/// Deletes a modulation, and with it the modulations it leaves moving nothing: those of its
/// minimum and maximum, and those of theirs in their turn.
fn remove_modulation(document: &mut Document, modulation: ModuleId) -> Result<(), EditError> {
    let feeding: Vec<ModuleId> = document
        .connections()
        .filter(|(_, connection)| connection.to.module == modulation)
        .map(|(_, connection)| connection.from.module)
        .collect();
    document.remove(modulation)?;
    for module in feeding {
        if is_idle_modulation(document, module) {
            remove_modulation(document, module)?;
        }
    }
    Ok(())
}

/// Whether the module is a modulation with no modulator to hear or nothing to move: what is
/// left of a connection made through it once the module at either end has gone.
fn is_idle_modulation(document: &Document, module: ModuleId) -> bool {
    document.module(module).is_some_and(|spec| spec.is_modulation())
        && (!document.connections().any(|(_, c)| c.to == module.port(0))
            || !document.connections().any(|(_, c)| c.from.module == module))
}

/// Deletes a module, and puts its sound's path back together: whatever fed its sound is joined
/// to wherever its sound went, so that osc to filter to out becomes osc to out, but a source for
/// every voice only to a module per voice ([`joinable`]). The modulations it moved things
/// through, or was moved through, go with it, as connections do. A modulation
/// is deleted with nothing put back, and the modulations of its minimum and maximum with it;
/// one of the kinds every patch has is not deleted at all.
pub fn remove_module(document: &mut Document, module: ModuleId) -> Result<(), EditError> {
    let spec = spec(document, module)?;
    if document.is_core(module) {
        return Err(EditError::Core);
    }
    if spec.is_modulation() {
        return remove_modulation(document, module);
    }
    let (arriving, leaving) = sound_through(document, module)?;
    let per_voice = document.per_voice();
    let joins: Vec<_> =
        arriving.iter().map(|came| (came.from, joinable(document, &per_voice, came.from, &leaving))).collect();
    // A flow goes with everything within it, and its neighbours are theirs.
    let mut gone = document.within(module);
    gone.push(module);
    let mut neighbours = Vec::new();
    for (_, connection) in document.connections() {
        for end in [connection.from.module, connection.to.module] {
            if (gone.contains(&connection.from.module) || gone.contains(&connection.to.module))
                && !gone.contains(&end)
                && !neighbours.contains(&end)
            {
                neighbours.push(end);
            }
        }
    }
    document.remove(module)?;
    for (from, onward) in joins {
        join(document, from, &onward);
    }
    for neighbour in neighbours {
        if is_idle_modulation(document, neighbour) {
            remove_modulation(document, neighbour)?;
        }
    }
    Ok(())
}

/// Deletes a connection. One to or from a modulation deletes the modulation, with the
/// modulations of its minimum and maximum, and nothing is put back; but one made straight into
/// a modulation's minimum or maximum, by no modulation of its own, is only taken away. One of
/// sound that leaves its source feeding nothing joins the source to wherever the module it fed
/// sent its sound, so that an oscillator unthreaded from a filter is not left alone; but a source
/// for every voice only to a module per voice ([`joinable`]), so a per-voice oscillator cut from
/// the voice sum is left feeding nothing rather than joined to the output.
pub fn remove_connection(document: &mut Document, id: ConnectionId) -> Result<(), EditError> {
    let connection = document.connection(id).ok_or(EditError::NoSuchConnection)?;
    let straight_into_an_end = connection.to.port != crate::modules::Modulation::SIGNAL
        && spec(document, connection.to.module)?.is_modulation()
        && !spec(document, connection.from.module)?.is_modulation();
    if straight_into_an_end {
        return document.disconnect(id);
    }
    for end in [connection.from.module, connection.to.module] {
        if spec(document, end)?.is_modulation() {
            return remove_modulation(document, end);
        }
    }
    let (_, leaving) = sound_through(document, connection.to.module)?;
    let leaving = joinable(document, &document.per_voice(), connection.from, &leaving);
    let sound = spec(document, connection.from.module)?.outputs()[connection.from.port].audio
        && spec(document, connection.to.module)?.inputs()[connection.to.port].audio;
    document.disconnect(id)?;
    let lonely = !document.connections().any(|(_, other)| other.from.module == connection.from.module);
    if sound && lonely {
        join(document, connection.from, &leaving);
    }
    Ok(())
}

/// Splits one of a module's points in two, or takes one out (Rory, 2 October 2026): an MSEG's.
/// What was connected to the points after it moves with them, and what was connected to a point
/// taken out goes with it, a modulation left moving nothing deleted as a connection's is.
pub fn reshape(document: &mut Document, module: ModuleId, change: crate::settings::Reshape) -> Result<(), EditError> {
    let spec = spec(document, module)?;
    let rests: Vec<f32> = spec
        .inputs()
        .iter()
        .enumerate()
        .map(|(port, input)| document.rest_set(module.port(port)).unwrap_or(input.rest))
        .collect();
    let (reshaped, moved) = spec.reshaped(change, &rests)?;
    for from in document.replace_moving(module, reshaped, &moved)? {
        if is_idle_modulation(document, from) {
            remove_modulation(document, from)?;
        }
    }
    Ok(())
}

/// Changes a setting that moves a module's inputs to other places, as
/// [`ModuleSpec::with_setting_moving`] says, carrying their rests and connections as [`reshape`]
/// does; false, changing nothing, for a setting that moves none.
pub fn change_setting_moving(
    document: &mut Document,
    module: ModuleId,
    name: &str,
    change: &crate::settings::SettingChange,
) -> Result<bool, EditError> {
    let spec = spec(document, module)?;
    let rests: Vec<f32> = spec
        .inputs()
        .iter()
        .enumerate()
        .map(|(port, input)| document.rest_set(module.port(port)).unwrap_or(input.rest))
        .collect();
    let Some(changed) = spec.with_setting_moving(name, change, &rests) else {
        return Ok(false);
    };
    let (changed, moved) = changed?;
    for from in document.replace_moving(module, changed, &moved)? {
        if is_idle_modulation(document, from) {
            remove_modulation(document, from)?;
        }
    }
    Ok(true)
}

/// The input a new module is joined by: its first for sound that it listens to, or else its
/// first.
fn main_input(spec: &dyn ModuleSpec) -> Option<usize> {
    let inputs = spec.inputs();
    inputs.iter().position(|input| input.audio && input.used).or((!inputs.is_empty()).then_some(0))
}

/// The flow a module inserted so belongs in: between two modules, the nearest that holds both;
/// before an input or the connections leaving an output, its module's, or the one outside a flow
/// whose control it is; beside
/// a module, that module's; free, the patch itself, the caller putting it into a flow after.
pub fn flow_for(document: &Document, how: Insert) -> Option<ModuleId> {
    match how {
        Insert::Between(connection) => {
            document.connection(connection).and_then(|c| document.shared_flow(c.from.module, c.to.module))
        }
        Insert::Before(end) => crate::flows::flow_feeding(document, end),
        Insert::Leaving(end) => crate::flows::flow_fed_by(document, end),
        Insert::Beside(module) => document.flow(module),
        Insert::Free => None,
    }
}

/// Adds a module and joins it where `how` says, named by its kind and the first free number, or
/// for [`Insert::Free`] with "free" before its kind.
pub fn insert(document: &mut Document, how: Insert, new: Arc<dyn ModuleSpec>) -> Result<ModuleId, EditError> {
    if new.is_core() {
        return Err(EditError::Core);
    }
    // Before a parameter, the new module modulates it, and is made as Insert free makes it.
    let parameter = match how {
        Insert::Before(end) => !spec(document, end.module)?.inputs().get(end.port).ok_or(EditError::NoSuchPort)?.audio,
        _ => false,
    };
    // Into a path of sound, a module is made to take the sound up.
    let (new, threaded) = match how {
        Insert::Before(_) if parameter => (new.freed().unwrap_or(new), false),
        Insert::Between(_) | Insert::Before(_) | Insert::Leaving(_) => match new.threaded() {
            Some(threaded) => (threaded, true),
            None => (new, false),
        },
        _ => (new, false),
    };
    // Everything is checked before the module is added, so that a refusal leaves the patch as
    // it was.
    let input = main_input(&*new);
    // Before an input for sound, only an input for sound takes up what was connected there.
    let sound_input = new.inputs().iter().position(|input| input.audio && input.used);
    let has_output = !new.outputs().is_empty();
    match how {
        Insert::Between(connection) => {
            document.connection(connection).ok_or(EditError::NoSuchConnection)?;
            if input.is_none() || !has_output {
                return Err(EditError::NoSuchPort);
            }
        }
        Insert::Before(_) => {
            if !has_output {
                return Err(EditError::NoSuchPort);
            }
        }
        Insert::Leaving(end) => {
            spec(document, end.module)?.outputs().get(end.port).ok_or(EditError::NoSuchPort)?;
            if !has_output {
                return Err(EditError::NoSuchPort);
            }
        }
        Insert::Beside(module) => {
            spec(document, module)?;
            if !has_output {
                return Err(EditError::NoSuchPort);
            }
        }
        Insert::Free => {}
    }
    // Free, a module is made ready to modulate; elsewhere a new oscillator plays per voice or
    // for all voices as the oscillator it goes in beside does, and one made to take up the sound
    // (a sample and hold) as whatever feeds it does.
    let new = match how {
        Insert::Free => new.freed().unwrap_or(new),
        _ => new,
    };
    let sister = match how {
        _ if !new.is_oscillator() || parameter => None,
        Insert::Beside(module) => Some(module),
        Insert::Between(connection) => document.connection(connection).map(|c| c.from.module),
        Insert::Before(end) => document.connections().find(|(_, c)| c.to == end).map(|(_, c)| c.from.module),
        Insert::Leaving(end) => Some(end.module),
        Insert::Free => None,
    }
    .filter(|&module| threaded || spec(document, module).is_ok_and(|s| s.is_oscillator()))
    .and_then(|module| document.voicing(module));
    let stem = match how {
        Insert::Free => format!("free {}", new.short_name()),
        _ => new.short_name().to_string(),
    };
    let name = document.first_free_name(&stem);
    let outputs = new.outputs().len();
    let flow = flow_for(document, how);
    let added = document.add_named(new, name);
    document.set_flow(added, flow)?;
    if let Some(voicing) = sister {
        document.set_voicing(added, voicing)?;
    }
    match how {
        Insert::Between(connection) => {
            let was = document.connection(connection).expect("checked");
            document.disconnect(connection)?;
            document.connect(was.from, added.port(input.expect("checked")))?;
            let made = document.connect_side(added.port(0), was.to, was.side)?;
            document.set_combines(made.id, was.combines)?;
        }
        Insert::Before(end) if parameter => connect(document, added.port(0), end)?,
        Insert::Before(end) => {
            if let Some(input) = sound_input {
                let arriving: Vec<(ConnectionId, crate::Connection)> =
                    document.connections().filter(|(_, connection)| connection.to == end).collect();
                for (id, came) in arriving {
                    document.disconnect(id)?;
                    document.connect(came.from, added.port(input))?;
                }
            }
            document.connect_side(added.port(0), end, Side::Both)?;
        }
        Insert::Leaving(end) => {
            let leaving: Vec<(ConnectionId, crate::Connection)> =
                document.connections().filter(|(_, connection)| connection.from == end).collect();
            for (id, went) in leaving {
                if sound_input.is_some() {
                    document.disconnect(id)?;
                }
                let made = document.connect_side(added.port(0), went.to, went.side)?;
                document.set_combines(made.id, went.combines)?;
            }
            if let Some(input) = sound_input {
                document.connect(end, added.port(input))?;
            }
        }
        Insert::Beside(module) => {
            let leaving: Vec<crate::Connection> = document
                .connections()
                .map(|(_, connection)| connection)
                .filter(|connection| connection.from.module == module)
                .collect();
            for went in leaving {
                let port = went.from.port.min(outputs - 1);
                if let Ok(made) = document.connect_side(added.port(port), went.to, went.side) {
                    document.set_combines(made.id, went.combines)?;
                }
            }
        }
        Insert::Free => {}
    }
    Ok(added)
}

/// Copies a module (Rory, 6 October 2026): its kind and settings, where its inputs rest, its
/// voicing and tempo sync, and every connection to or from it, each to or from the same module
/// as the original's, to the same side, adding or multiplying as it did. A modulation is a
/// connection's, so one the original has, modulating or modulated, is copied with it, with its
/// minimum and maximum and the modulations that move them; a modulation the original only
/// reaches into, moving its minimum or maximum, is the same one. Mutes and solos are the
/// player's listening and are not copied. The copy is named as the original with the next free
/// number, "VA1" making "VA2", or a name with no number "Bass 2". A core module is not copied.
pub fn duplicate(document: &mut Document, module: ModuleId) -> Result<ModuleId, EditError> {
    spec(document, module)?;
    if document.is_core(module) {
        return Err(EditError::Core);
    }
    let name = document.name(module).unwrap_or_default();
    let taken = |name: &str| document.modules().any(|(id, _)| document.name(id) == Some(name));
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let name = if stem.len() < name.len() && !stem.is_empty() {
        document.first_free_name(stem)
    } else {
        (2..).map(|number| format!("{name} {number}")).find(|name| !taken(name)).expect("some number is free")
    };
    if document.is_flow(module) {
        return copy_flow(document, module, name);
    }
    copy_of(document, module, name, &mut Vec::new())
}

/// Copies a flow with everything within it, each module into the copy of its own flow, and
/// every modulation that moves anything within it from outside, from the same modulator; the
/// connections among them and to the rest of the patch are made as they were, in their order.
fn copy_flow(document: &mut Document, flow: ModuleId, name: String) -> Result<ModuleId, EditError> {
    let mut originals = vec![flow];
    originals.extend(document.within(flow));
    let into_them: Vec<ModuleId> = document
        .modules()
        .filter(|&(id, spec)| {
            spec.is_modulation()
                && !originals.contains(&id)
                && document.connections().any(|(_, c)| c.from.module == id && originals.contains(&c.to.module))
        })
        .map(|(id, _)| id)
        .collect();
    originals.extend(into_them);
    let mut copies = Vec::new();
    for &original in &originals {
        let kind = document.spec(original).ok_or(EditError::NoSuchModule)?;
        let name = if original == flow {
            name.clone()
        } else {
            let stem = document.name(original).unwrap_or_default().trim_end_matches(|c: char| c.is_ascii_digit());
            document.first_free_name(if stem.is_empty() { kind.short_name() } else { stem })
        };
        let rests: Vec<(usize, f32)> = (0..kind.inputs().len())
            .filter_map(|port| document.rest_set(original.port(port)).map(|rest| (port, rest)))
            .collect();
        let voicing = document.voicing(original).expect("the document's own module");
        let synced = document.tempo_synced(original);
        let fixed = kind.voicing_is_fixed();
        let copy = document.add_named(kind, name);
        if !fixed {
            document.set_voicing(copy, voicing)?;
        }
        if synced == Some(true) {
            document.set_tempo_synced(copy, true)?;
        }
        for (port, rest) in rests {
            document.set_rest(copy.port(port), rest)?;
        }
        copies.push(copy);
    }
    let swap = |module: ModuleId| originals.iter().position(|&m| m == module).map_or(module, |at| copies[at]);
    for (&original, &copy) in originals.iter().zip(&copies) {
        let flow_of = document.flow(original).map(swap);
        document.set_flow(copy, flow_of)?;
    }
    let touching: Vec<crate::Connection> = document
        .connections()
        .map(|(_, connection)| connection)
        .filter(|c| originals.contains(&c.from.module) || originals.contains(&c.to.module))
        .collect();
    for was in touching {
        let from = swap(was.from.module).port(was.from.port);
        let to = swap(was.to.module).port(was.to.port);
        let made = document.connect_side(from, to, was.side)?;
        document.set_combines(made.id, was.combines)?;
        if was.delayed && !made.delayed {
            document.set_delayed(made.id, true)?;
        }
    }
    Ok(copies[0])
}

/// Adds a copy of `original` named `name`, and copies its connections with every module in
/// `copied`, and `original` itself, swapped for its copy. A modulation joined to the original as
/// part of one of its connections is copied in its turn: one whose output the original hears,
/// or one the original is the signal of.
fn copy_of(
    document: &mut Document,
    original: ModuleId,
    name: String,
    copied: &mut Vec<(ModuleId, ModuleId)>,
) -> Result<ModuleId, EditError> {
    let kind = document.spec(original).ok_or(EditError::NoSuchModule)?;
    let rests: Vec<(usize, f32)> = kind
        .inputs()
        .iter()
        .enumerate()
        .filter_map(|(port, input)| {
            let rest = document.rest(original.port(port))?;
            (rest.to_bits() != input.rest.to_bits()).then_some((port, rest))
        })
        .collect();
    let fixed = kind.voicing_is_fixed();
    let voicing = document.voicing(original).expect("the document's own module");
    let synced = document.tempo_synced(original);
    let flow = document.flow(original);
    let copy = document.add_named(kind, name);
    document.set_flow(copy, flow)?;
    if !fixed {
        document.set_voicing(copy, voicing)?;
    }
    if synced == Some(true) {
        document.set_tempo_synced(copy, true)?;
    }
    for (port, rest) in rests {
        document.set_rest(copy.port(port), rest)?;
    }
    copied.push((original, copy));
    let mine = copied.len() - 1;
    let touching: Vec<crate::Connection> = document
        .connections()
        .map(|(_, connection)| connection)
        .filter(|c| c.from.module == original || c.to.module == original)
        .collect();
    for was in touching {
        let other = if was.from.module == original { was.to.module } else { was.from.module };
        // A module copied after this one, from this loop, copied the connection with itself.
        match copied.iter().position(|&(module, _)| module == other) {
            Some(index) if index > mine => continue,
            Some(_) => {}
            None if spec(document, other)?.is_modulation()
                && (was.from.module == other || was.to == other.port(crate::modules::Modulation::SIGNAL)) =>
            {
                let name = document.first_free_name(spec(document, other)?.short_name());
                copy_of(document, other, name, copied)?;
                continue;
            }
            None => {}
        }
        let swap = |end: End| {
            copied.iter().find(|&&(module, _)| module == end.module).map_or(end, |&(_, copy)| copy.port(end.port))
        };
        let made = document.connect_side(swap(was.from), swap(was.to), was.side)?;
        document.set_combines(made.id, was.combines)?;
        if was.delayed && !made.delayed {
            document.set_delayed(made.id, true)?;
        }
    }
    Ok(copy)
}

/// Replaces a module with a new one, of another kind or the same, keeping what it can. A connection
/// to an input or from an output is kept where the new module has a port of the same name, pitch to
/// pitch, and failing a name, the old module's first port for sound goes to the new one's; the rest
/// of every input of the same name is kept where it is not the old kind's default, as is the
/// voicing where the new module's is not its nature. A modulation left feeding nothing, or fed by
/// nothing, is deleted, as it would do nothing. The new module keeps the old one's name where the
/// player gave it one, and is otherwise named as its own kind is: "VA1" replaced by a wavetable
/// becomes "WT1", and "free VA1" "free WT1". A core module is neither replaced nor made.
pub fn replace(document: &mut Document, module: ModuleId, new: Arc<dyn ModuleSpec>) -> Result<ModuleId, EditError> {
    let old = spec(document, module)?;
    if document.is_core(module) || new.is_core() {
        return Err(EditError::Core);
    }
    if document.is_flow(module) || new.name() == "flows/flow" {
        return Err(EditError::FlowReplaced);
    }
    let flow = document.flow(module);
    let port_map = |old: Vec<(&'static str, bool)>, new: Vec<(&'static str, bool)>| {
        let first_sound = |ports: &[(&str, bool)]| ports.iter().position(|&(_, audio)| audio);
        let (old_sound, new_sound) = (first_sound(&old), first_sound(&new));
        (0..old.len())
            .map(|port| {
                new.iter()
                    .position(|&(name, _)| name == old[port].0)
                    .or_else(|| (Some(port) == old_sound).then_some(new_sound).flatten())
            })
            .collect::<Vec<Option<usize>>>()
    };
    let inputs = port_map(
        old.inputs().iter().map(|i| (i.name, i.audio)).collect(),
        new.inputs().iter().map(|i| (i.name, i.audio)).collect(),
    );
    let outputs = port_map(
        old.outputs().iter().map(|o| (o.name, o.audio)).collect(),
        new.outputs().iter().map(|o| (o.name, o.audio)).collect(),
    );
    // A rest is carried only where it is not the old kind's own default, so that an input the
    // player never moved takes the new kind's default rather than the old one's.
    let defaults = crate::kinds::by_name(old.name()).map(|kind| (kind.make)().inputs());
    let rests: Vec<(&'static str, f32)> = old
        .inputs()
        .iter()
        .enumerate()
        .map(|(port, input)| (input.name, document.rest_set(module.port(port)).unwrap_or(input.rest)))
        .filter(|&(name, rest)| {
            let default = defaults.as_ref().and_then(|inputs| inputs.iter().find(|input| input.name == name));
            default.is_none_or(|input| input.rest.to_bits() != rest.to_bits())
        })
        .collect();
    let old_stem = old.short_name();
    let voicing = document.voicing(module).expect("the document's own module");
    let name = document.name(module).unwrap_or_default().to_string();
    let touching: Vec<crate::Connection> = document
        .connections()
        .map(|(_, connection)| connection)
        .filter(|c| c.from.module == module || c.to.module == module)
        .collect();

    // A name made for the old kind is made again for the new.
    let numbered =
        |stem: &str| name.strip_prefix(stem).is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    let made_for_kind = if numbered(old_stem) {
        Some(new.short_name().to_string())
    } else if numbered(&format!("free {old_stem}")) {
        Some(format!("free {}", new.short_name()))
    } else {
        None
    };
    document.remove(module)?;
    let name = match made_for_kind {
        Some(stem) => document.first_free_name(&stem),
        None => name,
    };
    let fixed = new.voicing_is_fixed();
    let new_inputs = new.inputs();
    let added = document.add_named(new, name);
    document.set_flow(added, flow)?;
    if !fixed {
        document.set_voicing(added, voicing)?;
    }
    for (port, input) in new_inputs.iter().enumerate() {
        if let Some(&(_, rest)) = rests.iter().find(|&&(name, _)| name == input.name) {
            document.set_rest(added.port(port), rest)?;
        }
    }
    let end = |end: End, map: &[Option<usize>]| {
        if end.module == module { map[end.port].map(|port| added.port(port)) } else { Some(end) }
    };
    let mut neighbours = Vec::new();
    for was in &touching {
        for end in [was.from, was.to] {
            if end.module != module && !neighbours.contains(&end.module) {
                neighbours.push(end.module);
            }
        }
        let (Some(from), Some(to)) = (end(was.from, &outputs), end(was.to, &inputs)) else {
            continue;
        };
        // To the side it was, or to both where the new input has one channel.
        let made = document.connect_side(from, to, was.side).or_else(|_| document.connect(from, to));
        if let Ok(made) = made {
            document.set_combines(made.id, was.combines)?;
            if was.delayed && !made.delayed {
                document.set_delayed(made.id, true)?;
            }
        }
    }
    for neighbour in neighbours {
        if !document.module(neighbour).is_some_and(|spec| spec.is_modulation()) {
            continue;
        }
        let fed = document.connections().any(|(_, c)| c.to == neighbour.port(0));
        let feeds = document.connections().any(|(_, c)| c.from.module == neighbour);
        if !fed || !feeds {
            document.remove(neighbour)?;
        }
    }
    Ok(added)
}

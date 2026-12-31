//! The controller's gestures: edits of the patch as a player makes them, each one or a few of the
//! document's own edits with the patch's rules about them, as docs/engine/graph.md, section 7,
//! and docs/controller/tree.md have them: connections make a modulation where they join anything but sound to sound;
//! deleting a module or a connection puts back together what it leaves apart; the output, the
//! voice sum, and the note are part of every patch and are neither deleted nor added; and new
//! modules are inserted between, before, or beside what the player is on, or free of anything.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::document::{ConnectionId, Document, EditError, End, ModuleId, Side};
use crate::module::{Half, ModuleSpec, Signal, Voicing};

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
    /// (Rory, 29 September 2026). Before an input that hears an oscillator's copies, a wavetable
    /// oscillator's copy FM, the new module's copies are connected to it and nothing else of the
    /// new module to anything, its sound least of all: it is there to move the other's phase,
    /// and is heard only if the player then connects it (Rory, 2 December 2026). It plays per
    /// voice or for all voices as the oscillator it moves does; what was connected there stays.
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
    if spec(document, from.module)?.governs() == Some(crate::module::Governs::Stack) {
        // An autostack's function multiplies what the input hears, for each copy: straight.
        let made = document.connect_side(from, to, side)?;
        document.set_combines(made.id, crate::Combines::Multiplies)
    } else if output.in_units && !input.audio {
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

/// The connections of a module's sound: those arriving at its inputs for sound, or at the input it
/// shapes but for a modulation's, and those leaving its outputs of sound.
fn sound_through(
    document: &Document,
    module: ModuleId,
) -> Result<(Vec<crate::Connection>, Vec<crate::Connection>), EditError> {
    let spec = spec(document, module)?;
    let (inputs, outputs) = (spec.inputs(), spec.outputs());
    let arriving = document
        .connections()
        .map(|(_, connection)| connection)
        .filter(|connection| {
            connection.to.module == module
                && (inputs[connection.to.port].audio
                    || (spec.shapes() == Some(connection.to.port) && !through_modulation(document, connection)))
        })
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
    let shaped = spec.shapes().is_some();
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
        // Past a shape taken away, a modulation hears the signal as it was before it.
        if shaped {
            rerange_from(document, from)?;
        }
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

/// Puts in a module's spec as a setting changed it ([`Document::replace`]), keeping outputs that
/// are one sound in parts ([`ModuleSpec::gives_parts`]) whole where the setting says how many
/// there are, a band splitter's bands (Rory, 6 December 2026). New parts, split from the last,
/// go wherever the last goes. Parts that go fold into the new last: their connections are taken
/// away where it makes each of them already, and one taken elsewhere is refused as any port with
/// a connection is, nothing changed.
pub fn change_spec(document: &mut Document, module: ModuleId, new: Arc<dyn ModuleSpec>) -> Result<(), EditError> {
    let (was, now) = (parts(spec(document, module)?), parts(&*new));
    let (Some(&was_last), Some(&now_last)) = (was.last(), now.last()) else {
        return document.replace(module, new);
    };
    let from = |document: &Document, port: usize| -> Vec<(ConnectionId, crate::Connection)> {
        document.connections().filter(|(_, c)| c.from == module.port(port)).collect()
    };
    let kept = from(document, now_last);
    let folded: Vec<(ConnectionId, crate::Connection)> =
        was.iter().skip(now.len()).flat_map(|&port| from(document, port)).collect();
    let made_already = folded
        .iter()
        .all(|(_, gone)| kept.iter().any(|(_, k)| (k.to, k.side, k.combines) == (gone.to, gone.side, gone.combines)));
    whole(document, |document| {
        if made_already {
            for &(id, _) in &folded {
                document.disconnect(id)?;
            }
        }
        document.replace(module, new)?;
        let leading: Vec<crate::Connection> = from(document, was_last).into_iter().map(|(_, c)| c).collect();
        for &port in now.iter().skip(was.len()) {
            connect_as(document, module.port(port), &leading)?;
        }
        Ok(())
    })
}

/// Connects `from` wherever the connections `like` go, each as it goes there, to the same side,
/// adding or multiplying, and delayed where it is.
fn connect_as(document: &mut Document, from: End, like: &[crate::Connection]) -> Result<(), EditError> {
    for went in like {
        let made = document.connect_side(from, went.to, went.side)?;
        document.set_combines(made.id, went.combines)?;
        if went.delayed && !made.delayed {
            document.set_delayed(made.id, true)?;
        }
    }
    Ok(())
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

/// A module's outputs of sound that are one sound in parts ([`ModuleSpec::gives_parts`], a band
/// splitter's bands); none for any other module.
fn parts(spec: &dyn ModuleSpec) -> Vec<usize> {
    if !spec.gives_parts() {
        return Vec::new();
    }
    spec.outputs().iter().enumerate().filter(|(_, output)| output.audio).map(|(port, _)| port).collect()
}

/// The outputs a module put into a path of sound gives it on from: every part, where its outputs
/// are one sound in parts, and otherwise its first.
pub fn onward(spec: &dyn ModuleSpec) -> Vec<usize> {
    let parts = parts(spec);
    if parts.is_empty() { vec![0] } else { parts }
}

/// Makes a module whose parts all go to the same places, each as the others do, stand as one with
/// a single output for a swap or a move: the connections of all its parts but the first are taken
/// away, and those parts given back, for [`expand_parts`] to connect again as the first then is.
/// Where a part has been taken elsewhere, or the module has no parts, nothing is done, and its
/// first output is its sound out as any module's is. Modulations hearing a part stay with it.
fn collapse_parts(document: &mut Document, module: ModuleId) -> Result<Vec<usize>, EditError> {
    let parts = parts(spec(document, module)?);
    let Some((&first, others)) = parts.split_first() else {
        return Ok(Vec::new());
    };
    let goes = |port: usize| -> Vec<(ConnectionId, End, Side, crate::Combines)> {
        document
            .connections()
            .filter(|(_, c)| c.from == module.port(port) && !through_modulation(document, c))
            .map(|(id, c)| (id, c.to, c.side, c.combines))
            .collect()
    };
    let leading = goes(first);
    let mut gone = Vec::new();
    for &port in others {
        let its = goes(port);
        let alike = its.len() == leading.len()
            && its.iter().all(|a| leading.iter().any(|b| (a.1, a.2, a.3) == (b.1, b.2, b.3)));
        if !alike {
            return Ok(Vec::new());
        }
        gone.extend(its.into_iter().map(|(id, ..)| id));
    }
    for id in gone {
        document.disconnect(id)?;
    }
    Ok(others.to_vec())
}

/// Connects the parts `others` of a module wherever its first part goes, as it goes there, after
/// [`collapse_parts`].
fn expand_parts(document: &mut Document, module: ModuleId, others: &[usize]) -> Result<(), EditError> {
    let Some(&first) = parts(spec(document, module)?).first() else {
        return Ok(());
    };
    let leading: Vec<crate::Connection> = document
        .connections()
        .map(|(_, c)| c)
        .filter(|c| c.from == module.port(first) && !through_modulation(document, c))
        .collect();
    for &port in others {
        connect_as(document, module.port(port), &leading)?;
    }
    Ok(())
}

/// Adds a module and joins it where `how` says, named by its kind and the first free number, or
/// for [`Insert::Free`] with "free" before its kind. Between, before sound, and before an output,
/// it gives the sound on from its first output, or, where its outputs are one sound in parts
/// ([`ModuleSpec::gives_parts`], a band splitter), from every one of them, as it does beside a
/// module.
pub fn insert(document: &mut Document, how: Insert, new: Arc<dyn ModuleSpec>) -> Result<ModuleId, EditError> {
    if new.is_core() {
        return Err(EditError::Core);
    }
    // Before a parameter, the new module modulates it, and is made as Insert free makes it.
    let parameter = match how {
        Insert::Before(end) => !spec(document, end.module)?.inputs().get(end.port).ok_or(EditError::NoSuchPort)?.audio,
        _ => false,
    };
    // Before an input for an oscillator's copies, the new module's copies are all that joins it.
    let copies = match how {
        Insert::Before(end) => {
            let signal = spec(document, end.module)?.inputs()[end.port].signal;
            match signal {
                Signal::Many(_) => {
                    Some(new.outputs().iter().position(|output| output.signal == signal).ok_or(EditError::Copies)?)
                }
                _ => None,
            }
        }
        _ => None,
    };
    // Into a path of sound, a module is made to take the sound up.
    let (new, threaded) = match how {
        Insert::Before(_) if copies.is_some() => (new, false),
        Insert::Before(_) if parameter => (new.freed().unwrap_or(new), false),
        Insert::Between(_) | Insert::Before(_) | Insert::Leaving(_) => match new.threaded() {
            Some(threaded) => (threaded, true),
            None => (new, false),
        },
        _ => (new, false),
    };
    // What a module will hear there says how some are made: a formula's range.
    let heard: Vec<End> = match how {
        Insert::Between(connection) => document.connection(connection).map(|c| c.from).into_iter().collect(),
        Insert::Before(end) if !parameter => {
            document.connections().filter(|(_, c)| c.to == end).map(|(_, c)| c.from).collect()
        }
        Insert::Leaving(end) => vec![end],
        _ => Vec::new(),
    };
    let ends = heard.into_iter().filter_map(|from| document.output_range(from));
    let new = match ends.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) {
        Some((lowest, highest)) => new.hearing(lowest, highest).unwrap_or(new),
        None => new,
    };
    let shapes = new.shapes().is_some();
    // Everything is checked before the module is added, so that a refusal leaves the patch as
    // it was.
    let input = main_input(&*new);
    // Before an input for sound, only an input for sound takes up what was connected there.
    // What makes sound takes none from there, and is only added to what is.
    let sound_input = sound_in(&*new).filter(|_| !crate::minimixer::makes_sound(new.name()));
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
        Insert::Before(end) if copies.is_some() => Some(end.module),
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
    let parts = parts(&*new);
    let onward = onward(&*new);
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
            for &port in &onward {
                let made = document.connect_side(added.port(port), was.to, was.side)?;
                document.set_combines(made.id, was.combines)?;
            }
        }
        Insert::Before(end) if parameter => connect(document, added.port(0), end)?,
        Insert::Before(end) if copies.is_some() => {
            document.connect(added.port(copies.expect("checked")), end)?;
        }
        Insert::Before(end) => {
            if let Some(input) = sound_input {
                let arriving: Vec<(ConnectionId, crate::Connection)> =
                    document.connections().filter(|(_, connection)| connection.to == end).collect();
                for (id, came) in arriving {
                    document.disconnect(id)?;
                    document.connect(came.from, added.port(input))?;
                }
            }
            for &port in &onward {
                document.connect_side(added.port(port), end, Side::Both)?;
            }
        }
        Insert::Leaving(end) => {
            let leaving: Vec<(ConnectionId, crate::Connection)> =
                document.connections().filter(|(_, connection)| connection.from == end).collect();
            for (id, went) in leaving {
                if sound_input.is_some() {
                    document.disconnect(id)?;
                }
                for &port in &onward {
                    let made = document.connect_side(added.port(port), went.to, went.side)?;
                    document.set_combines(made.id, went.combines)?;
                }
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
                let ports = if parts.is_empty() { vec![went.from.port.min(outputs - 1)] } else { parts.clone() };
                for port in ports {
                    if let Ok(made) = document.connect_side(added.port(port), went.to, went.side) {
                        document.set_combines(made.id, went.combines)?;
                    }
                }
            }
        }
        Insert::Free => {}
    }
    // A modulation now fed by a shape spans what the shape reaches. One fed by a gain keeps the
    // ends of what goes through it: an envelope's 0 to 1, not the -1 to 1 a sound declares.
    if shapes {
        rerange_from(document, added.port(0))?;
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
///
/// A module that works on sound, an effect ([`stack_ports`](crate::stacked::stack_ports)), is
/// copied before itself (Rory, 28 November 2026: "when duplicating an effect module with control
/// c, you should get a copy before"): what came into the original's first input for sound now
/// comes into the copy's, the same connections, and the copy's first output for sound goes into
/// the original's first input for sound (every part of it, where its outputs are one sound in
/// parts) and nowhere else, so the sound goes through one and then
/// the other, where a copy beside it played the sound twice over. Everything else that comes
/// into the original comes into the copy as well, modulations copied; nothing else the original
/// gives is given by the copy.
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
    let Some((input, output)) = crate::stacked::stack_ports(&*spec(document, module)?) else {
        return copy_of(document, module, name, &mut Vec::new(), None);
    };
    let was = document.clone();
    let before = |document: &mut Document| {
        let copy = copy_of(document, module, name, &mut Vec::new(), Some(input))?;
        let arriving: Vec<(ConnectionId, End, End, Side)> = document
            .connections()
            .filter(|(_, connection)| connection.to == module.port(input))
            .map(|(id, connection)| (id, connection.from, copy.port(input), connection.side))
            .collect();
        document.reroute(&arriving)?;
        let parts = parts(spec(document, copy)?);
        for port in if parts.is_empty() { vec![output] } else { parts } {
            document.connect(copy.port(port), module.port(input))?;
        }
        Ok(copy)
    };
    let done = before(document);
    if done.is_err() {
        *document = was;
    }
    done
}

/// Has `from` govern `to` as a governing copied did, delayed where that was; one already there
/// is left as it is.
fn govern_as(document: &mut Document, from: ModuleId, to: ModuleId, delayed: bool) -> Result<(), EditError> {
    match document.govern(from, to) {
        Ok(made) if delayed && !made.delayed => document.set_delayed(made.id, true),
        Ok(_) | Err(EditError::AlreadyConnected) => Ok(()),
        Err(error) => Err(error),
    }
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
        let stacked = document.stacked(original);
        let fixed = kind.voicing_is_fixed();
        let copy = document.add_named(kind, name);
        if !fixed {
            document.set_voicing(copy, voicing)?;
        }
        if synced == Some(true) {
            document.set_tempo_synced(copy, true)?;
        }
        if stacked > 1 {
            document.set_stacked(copy, stacked)?;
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
    // What a metamodule governs: among the copies as among the originals, and a copy governed
    // from outside as its original is.
    let governing: Vec<crate::Governing> = document
        .governings()
        .map(|(_, governing)| governing)
        .filter(|g| originals.contains(&g.from) || originals.contains(&g.to))
        .collect();
    for was in governing {
        govern_as(document, swap(was.from), swap(was.to), was.delayed)?;
    }
    Ok(copies[0])
}

/// Adds a copy of `original` named `name`, and copies its connections with every module in
/// `copied`, and `original` itself, swapped for its copy. A modulation joined to the original as
/// part of one of its connections is copied in its turn: one whose output the original hears,
/// or one the original is the signal of.
///
/// With `before`, the original's first input for sound, the copy is one to go before the
/// original: nothing that leaves the original is copied, nor what comes into that input, which
/// [`duplicate`] moves to the copy.
fn copy_of(
    document: &mut Document,
    original: ModuleId,
    name: String,
    copied: &mut Vec<(ModuleId, ModuleId)>,
    before: Option<usize>,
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
    let stacked = document.stacked(original);
    let flow = document.flow(original);
    let copy = document.add_named(kind, name);
    document.set_flow(copy, flow)?;
    if !fixed {
        document.set_voicing(copy, voicing)?;
    }
    if synced == Some(true) {
        document.set_tempo_synced(copy, true)?;
    }
    if stacked > 1 {
        document.set_stacked(copy, stacked)?;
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
        .filter(|c| before.is_none_or(|input| c.from.module != original && c.to != original.port(input)))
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
                copy_of(document, other, name, copied, None)?;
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
    // A copy is governed as its original is, and a metamodule's copy governs what it does.
    let governing: Vec<crate::Governing> = document
        .governings()
        .map(|(_, governing)| governing)
        .filter(|g| g.from == original || g.to == original)
        .collect();
    for was in governing {
        let swap = |module: ModuleId| if module == original { copy } else { module };
        govern_as(document, swap(was.from), swap(was.to), was.delayed)?;
    }
    Ok(copy)
}

/// Replaces a module with a new one, of another kind or the same, keeping what it can. A connection
/// to an input or from an output is kept where the new module has a port of the same name, pitch to
/// pitch, and failing a name, the old module's first port for sound goes to the new one's. Outputs
/// that are one sound in parts ([`ModuleSpec::gives_parts`]) are kept whole: where the new module's
/// are, every part goes where the old first output of sound went; where the old module's were,
/// everywhere any part went is gone to from the new first output of sound; and where both are,
/// parts are matched by name, those the new has more of or fewer going with the old or new last.
/// The rest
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
    if document.is_flow(module) || new.name() == "flow" {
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
    let named = port_map(
        old.outputs().iter().map(|o| (o.name, o.audio)).collect(),
        new.outputs().iter().map(|o| (o.name, o.audio)).collect(),
    );
    let outputs = output_map(old, &*new, &named);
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
    let stacked = document.stacked(module);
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
    // A row of the old kind is a row of the new, where the new can be one.
    if stacked > 1 {
        let _ = document.set_stacked(added, stacked);
    }
    for (port, input) in new_inputs.iter().enumerate() {
        if let Some(&(_, rest)) = rests.iter().find(|&&(name, _)| name == input.name) {
            document.set_rest(added.port(port), rest)?;
        }
    }
    let sources = |end: End| -> Vec<End> {
        if end.module == module { outputs[end.port].iter().map(|&port| added.port(port)).collect() } else { vec![end] }
    };
    let target = |end: End| {
        if end.module == module { inputs[end.port].map(|port| added.port(port)) } else { Some(end) }
    };
    let mut neighbours = Vec::new();
    for was in &touching {
        for end in [was.from, was.to] {
            if end.module != module && !neighbours.contains(&end.module) {
                neighbours.push(end.module);
            }
        }
        let Some(to) = target(was.to) else {
            continue;
        };
        for from in sources(was.from) {
            // To the side it was, or to both where the new input has one channel; two parts that
            // went to one place are one connection there.
            let made = match document.connect_side(from, to, was.side) {
                Err(EditError::AlreadyConnected) => continue,
                made => made.or_else(|_| document.connect(from, to)),
            };
            if let Ok(made) = made {
                document.set_combines(made.id, was.combines)?;
                if was.delayed && !made.delayed {
                    document.set_delayed(made.id, true)?;
                }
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

/// Where the connections from each output of a replaced module go from in the new one: `named`,
/// the output of the same name or the first for sound in place of the first, but for outputs that
/// are one sound in parts, which stay whole as [`replace`] says.
fn output_map(old: &dyn ModuleSpec, new: &dyn ModuleSpec, named: &[Option<usize>]) -> Vec<Vec<usize>> {
    let (was, now) = (parts(old), parts(new));
    let mut map: Vec<Vec<usize>> = named.iter().map(|port| port.iter().copied().collect()).collect();
    match (was.last(), now.last()) {
        (None, None) => {}
        (None, Some(_)) => {
            if let Some(first) = sound_out(old) {
                map[first] = now;
            }
        }
        (Some(_), None) => {
            for &port in &was {
                map[port] = sound_out(new).into_iter().collect();
            }
        }
        (Some(&old_last), Some(&new_last)) => {
            for &port in &was {
                if map[port].is_empty() {
                    map[port].push(new_last);
                }
            }
            let more: Vec<usize> = now.iter().copied().filter(|new| !map.iter().any(|m| m.contains(new))).collect();
            map[old_last].extend(more);
        }
    }
    map
}

/// Where a connection's end is moved to, by [`move_connection`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewEnd {
    /// Another output it comes from.
    From(End),
    /// Another input it goes to, on a side of it.
    To(End, Side),
}

/// Runs a gesture on the patch, and puts the patch back as it was where the gesture is refused,
/// so that a refusal part of the way through leaves nothing half done.
fn whole(
    document: &mut Document,
    gesture: impl FnOnce(&mut Document) -> Result<(), EditError>,
) -> Result<(), EditError> {
    let was = document.clone();
    let done = gesture(document);
    if done.is_err() {
        *document = was;
    }
    done
}

/// Refuses a swap or a move that left a connection delayed which was not: one the document
/// delayed as it was made or rerouted, as it closed a cycle with no delay in it. A loop of
/// connections is a feedback path the player did not ask for, a sample late, so a swap or a move
/// that would make one makes nothing (Rory, 5 November 2026). `kept` are the connections, old or
/// made, that stand for one that was delayed, and are put back delayed.
fn no_new_loops(
    document: &mut Document,
    delayed_before: &BTreeSet<ConnectionId>,
    kept: &[ConnectionId],
) -> Result<(), EditError> {
    for &id in kept {
        document.set_delayed(id, true)?;
    }
    let fresh: Vec<ConnectionId> = document
        .connections()
        .filter(|(id, connection)| connection.delayed && !delayed_before.contains(id) && !kept.contains(id))
        .map(|(id, _)| id)
        .collect();
    // Taking the delay off each in turn is refused only where a loop with no delay in it would
    // be left; none refused, there is no new loop.
    for id in fresh {
        document.set_delayed(id, false).map_err(|_| EditError::MakesLoop)?;
    }
    Ok(())
}

fn delayed_now(document: &Document) -> BTreeSet<ConnectionId> {
    document.connections().filter(|(_, connection)| connection.delayed).map(|(id, _)| id).collect()
}

/// Whether a connection is a modulation's, from it or into it: a module's sound heard by a
/// modulation moves something, and stays with the module when it is swapped or moved, as what
/// moves the module does.
fn through_modulation(document: &Document, connection: &crate::Connection) -> bool {
    [connection.from.module, connection.to.module]
        .into_iter()
        .any(|module| document.module(module).is_some_and(|spec| spec.is_modulation()))
}

/// A module's sound in, the input an insert, a swap, or a move carries what came into it by: its
/// first input for sound that it listens to, or else the one it shapes ([`ModuleSpec::shapes`]).
pub fn sound_in(spec: &dyn ModuleSpec) -> Option<usize> {
    spec.inputs().iter().position(|input| input.audio && input.used).or_else(|| spec.shapes())
}

/// A module's sound out: its first output of sound.
fn sound_out(spec: &dyn ModuleSpec) -> Option<usize> {
    spec.outputs().iter().position(|output| output.audio)
}

/// Whether a module may be swapped or moved: not a modulation, a flow, or core, but for the voice
/// sum, which a module is swapped with or moved across to go from the voices to after them.
fn may_rearrange(document: &Document, module: ModuleId, spec: &dyn ModuleSpec) -> bool {
    !(document.is_core(module) && !spec.sums_voices()) && !document.is_flow(module) && !spec.is_modulation()
}

/// Which side of the voice sum a module is on: whether it would be per voice were it following
/// its inputs.
fn among_voices(document: &Document, module: ModuleId) -> bool {
    let mut following = document.clone();
    following.set_voicing(module, Voicing::Follow).is_ok() && following.per_voice().contains(&module)
}

/// The modules a swap or a move of `moved` may take across the voice sum, each with its side
/// before: those moved, or, where the sum is among them, every module told a side of its own.
fn sides_before(document: &Document, moved: &[ModuleId]) -> Vec<(ModuleId, bool)> {
    let sum_moves = moved.iter().any(|&id| document.module(id).is_some_and(|spec| spec.sums_voices()));
    let told = |id: &ModuleId| {
        document.module(*id).is_some_and(|spec| !spec.voicing_is_fixed() && sound_in(spec).is_some())
            && document.voicing(*id) != Some(Voicing::Follow)
    };
    let modules: Vec<ModuleId> =
        if sum_moves { document.modules().map(|(id, _)| id).filter(told).collect() } else { moved.to_vec() };
    modules.into_iter().map(|id| (id, among_voices(document, id))).collect()
}

/// Each module of `modules` that a swap or a move took across the voice sum, into the voices or
/// out of them, is made to follow its inputs, so that it plays as its new side does (Rory, 10
/// November 2026: a filter after the sum to hear it global). Kept as it was, a module per voice
/// after the sum heard the whole sum in every voice, as many times over as voices sounded, and
/// one for all voices before it took no part in each voice's envelope. One that stays on its
/// side keeps what it was told; one with no sound in, an oscillator, is where its voices begin.
fn follow_across(document: &mut Document, modules: &[(ModuleId, bool)]) {
    for &(module, was) in modules {
        let Some(spec) = document.module(module) else { continue };
        if spec.voicing_is_fixed() || sound_in(spec).is_none() || document.voicing(module) == Some(Voicing::Follow) {
            continue;
        }
        if among_voices(document, module) != was {
            let _ = document.set_voicing(module, Voicing::Follow);
        }
    }
}

/// Swaps two modules' places in the sound (Rory, 5 November 2026): what came into the sound in
/// of each comes into the other's, and where the sound out of each went the other's goes, each
/// connection keeping its number, side, and how it combines, so that osc to drive to filter to
/// out becomes osc to filter to drive to out, two modules next to each other trading places with
/// the connection between them turned round. What else each hears or moves stays with it: an
/// LFO on a filter's cutoff goes where the filter goes, and so does a follower listening to its
/// sound out. Each needs sound out, and the one with
/// no sound in, an oscillator say, is swapped only with another, or with a module nothing comes
/// into; a modulation, a flow, and a core module but the voice sum are not swapped. A filter
/// swapped with the voice sum goes after it, and a module so taken across the sum follows its
/// inputs, playing as its new side does ([`follow_across`]). Refused where it would make a loop
/// of connections that was not there.
pub fn swap_modules(document: &mut Document, a: ModuleId, b: ModuleId) -> Result<(), EditError> {
    if a == b {
        return Err(EditError::AlreadyThere);
    }
    let ports = |module: ModuleId| -> Result<(Option<End>, End), EditError> {
        let spec = spec(document, module)?;
        if !may_rearrange(document, module, spec) {
            return Err(EditError::CannotSwap);
        }
        let out = sound_out(spec).ok_or(EditError::CannotSwap)?;
        Ok((sound_in(spec).map(|port| module.port(port)), module.port(out)))
    };
    let ((a_in, a_out), (b_in, b_out)) = (ports(a)?, ports(b)?);
    let sides = sides_before(document, &[a, b]);
    whole(document, |document| {
        let (a_others, b_others) = (collapse_parts(document, a)?, collapse_parts(document, b)?);
        let mut changes = Vec::new();
        for (id, connection) in document.connections() {
            if through_modulation(document, &connection) {
                continue;
            }
            let from = if connection.from == a_out {
                b_out
            } else if connection.from == b_out {
                a_out
            } else {
                connection.from
            };
            let to = if Some(connection.to) == a_in {
                b_in.ok_or(EditError::CannotSwap)?
            } else if Some(connection.to) == b_in {
                a_in.ok_or(EditError::CannotSwap)?
            } else {
                connection.to
            };
            if (from, to) != (connection.from, connection.to) {
                changes.push((id, from, to, connection.side));
            }
        }
        if !document.reroute(&changes)?.is_empty() {
            return Err(EditError::MakesLoop);
        }
        expand_parts(document, a, &a_others)?;
        expand_parts(document, b, &b_others)?;
        follow_across(document, &sides);
        Ok(())
    })
}

/// Moves a module to another place in the sound (Rory, 5 November 2026): taken out of where it
/// was as deleting it would (what fed its sound in joined to where its sound out went), and put
/// into a connection, as inserting between does, or before an input for sound, taking up what
/// came into it, as inserting before does. One that makes sound or has no sound in, an
/// oscillator say, goes beside what is there, which stays. What else it hears or moves stays with it. The voice sum moves as
/// any module does, and a module taken across it follows its inputs ([`follow_across`]). Refused
/// where it is already there, and where it would make a loop of connections that was not there.
pub fn move_module(document: &mut Document, module: ModuleId, to: Insert) -> Result<(), EditError> {
    let moving = spec(document, module)?;
    if !may_rearrange(document, module, moving) {
        return Err(EditError::CannotMove);
    }
    let out = module.port(sound_out(moving).ok_or(EditError::CannotMove)?);
    // What makes sound carries none: its inputs for sound are a way back into it, and what comes
    // into them stays with it.
    let input =
        sound_in(moving).filter(|_| !crate::minimixer::makes_sound(moving.name())).map(|port| module.port(port));
    let sums = moving.sums_voices();
    match to {
        Insert::Between(id) => {
            let into = document.connection(id).ok_or(EditError::NoSuchConnection)?;
            if into.from.module == module || into.to.module == module {
                return Err(EditError::AlreadyThere);
            }
        }
        Insert::Before(end) => {
            if end.module == module {
                return Err(EditError::AlreadyThere);
            }
            if !spec(document, end.module)?.inputs().get(end.port).ok_or(EditError::NoSuchPort)?.audio {
                return Err(EditError::NoSuchPort);
            }
        }
        _ => return Err(EditError::CannotMove),
    }
    let sides = sides_before(document, &[module]);
    whole(document, |document| {
        let delayed = delayed_now(document);
        let others = collapse_parts(document, module)?;
        let arriving: Vec<(ConnectionId, crate::Connection)> = match input {
            Some(input) => {
                document.connections().filter(|(_, c)| c.to == input && !through_modulation(document, c)).collect()
            }
            None => Vec::new(),
        };
        let leaving: Vec<(ConnectionId, crate::Connection)> =
            document.connections().filter(|(_, c)| c.from == out && !through_modulation(document, c)).collect();
        let per_voice = document.per_voice();
        let went: Vec<crate::Connection> = leaving.iter().map(|&(_, c)| c).collect();
        // The voice sum moved closes up behind it whatever the voices: what fed it goes on to where
        // it went, as it goes on through it again from its new place.
        let joins: Vec<(crate::Connection, Vec<crate::Connection>)> = arriving
            .iter()
            .map(|&(_, came)| {
                (came, if sums { went.clone() } else { joinable(document, &per_voice, came.from, &went) })
            })
            .collect();
        for &(id, _) in arriving.iter().chain(&leaving) {
            document.disconnect(id)?;
        }
        let mut kept = Vec::new();
        for (came, onward) in joins {
            for went in onward {
                if let Ok(made) = document.connect_side(came.from, went.to, went.side) {
                    document.set_combines(made.id, went.combines)?;
                    if came.delayed || went.delayed {
                        kept.push(made.id);
                    }
                }
            }
        }
        match to {
            Insert::Between(id) => {
                let into = document.connection(id).expect("checked");
                if let Some(input) = input {
                    document.disconnect(id)?;
                    let made = document.connect(into.from, input)?;
                    if into.delayed {
                        kept.push(made.id);
                    }
                }
                let made = document.connect_side(out, into.to, into.side)?;
                document.set_combines(made.id, into.combines)?;
                if into.delayed {
                    kept.push(made.id);
                }
            }
            Insert::Before(end) => {
                if let Some(input) = input {
                    let arriving: Vec<(ConnectionId, crate::Connection)> =
                        document.connections().filter(|(_, c)| c.to == end).collect();
                    for (id, came) in arriving {
                        document.disconnect(id)?;
                        let made = document.connect(came.from, input)?;
                        if came.delayed {
                            kept.push(made.id);
                        }
                    }
                }
                document.connect(out, end)?;
            }
            _ => unreachable!("checked"),
        }
        no_new_loops(document, &delayed, &kept)?;
        expand_parts(document, module, &others)?;
        follow_across(document, &sides);
        Ok(())
    })
}

/// The connection as the tree shows it: a modulation's connection from its modulator stands for
/// the modulation's connection to what it moves.
fn as_shown(document: &Document, id: ConnectionId) -> Result<ConnectionId, EditError> {
    let connection = document.connection(id).ok_or(EditError::NoSuchConnection)?;
    let modulation = connection.to.module;
    if connection.to.port == crate::modules::Modulation::SIGNAL && spec(document, modulation)?.is_modulation() {
        if let Some((onward, _)) = document.connections().find(|(_, c)| c.from == modulation.port(0)) {
            return Ok(onward);
        }
    }
    Ok(id)
}

/// What a connection's source is, as the tree shows it: a modulation's own connection from its
/// modulator, with the modulation, or else the connection itself.
fn source_of(
    document: &Document,
    id: ConnectionId,
) -> Result<(ConnectionId, crate::Connection, Option<ModuleId>), EditError> {
    let connection = document.connection(id).ok_or(EditError::NoSuchConnection)?;
    let modulation = connection.from.module;
    if connection.from.port == 0 && spec(document, modulation)?.is_modulation() {
        let signal = modulation.port(crate::modules::Modulation::SIGNAL);
        let (id, heard) = document.connections().find(|(_, c)| c.to == signal).ok_or(EditError::NoSuchConnection)?;
        return Ok((id, heard, Some(modulation)));
    }
    Ok((id, connection, None))
}

/// Whether [`connect`] would join the two by a plain connection, not by way of a modulation.
fn joins_plainly(document: &Document, from: End, to: End) -> Result<bool, EditError> {
    let output = *spec(document, from.module)?.outputs().get(from.port).ok_or(EditError::NoSuchPort)?;
    let input = *spec(document, to.module)?.inputs().get(to.port).ok_or(EditError::NoSuchPort)?;
    Ok(!(output.in_units && !input.audio) && ((output.audio && input.audio) || input.straight || output.numbers))
}

/// Has a modulation read its modulator afresh, after the modulator changed: its lowest and
/// highest are where the new one lies, and its minimum and maximum stay where they were.
fn rerange(document: &mut Document, modulation: ModuleId) -> Result<(), EditError> {
    let signal = modulation.port(crate::modules::Modulation::SIGNAL);
    let (_, heard) = document.connections().find(|(_, c)| c.to == signal).ok_or(EditError::NoSuchConnection)?;
    let (lowest, highest) = document.output_range(heard.from).ok_or(EditError::NoSuchPort)?;
    let minimum = document.rest(modulation.port(crate::modules::Modulation::MINIMUM)).unwrap_or(0.0);
    let maximum = document.rest(modulation.port(crate::modules::Modulation::MAXIMUM)).unwrap_or(0.0);
    document.replace(modulation, Arc::new(crate::modules::Modulation { lowest, highest, minimum, maximum }))
}

/// Has every modulation an output feeds read it afresh, as [`rerange`] does.
fn rerange_from(document: &mut Document, from: End) -> Result<(), EditError> {
    let fed: Vec<ModuleId> = document
        .connections()
        .filter(|(_, c)| c.from == from && c.to.port == crate::modules::Modulation::SIGNAL)
        .map(|(_, c)| c.to.module)
        .filter(|&module| document.module(module).is_some_and(|spec| spec.is_modulation()))
        .collect();
    for modulation in fed {
        rerange(document, modulation)?;
    }
    Ok(())
}

/// Moves one end of a connection as the tree shows it (Rory, 5 November 2026), keeping what it
/// is. From another output: a modulation keeps its minimum and maximum, read now against where
/// the new modulator lies, and the modulations of them. To another input: a modulation moved to
/// a parameter of the same unit keeps its range and what moves it; to one of another unit, or
/// one that is not a parameter, it is made again as connecting makes it, at the new input's
/// depth, its range lost. A plain connection keeps its number, and how it combines unless that
/// was only its input's usual way, and is made again as connecting would where its new ends
/// need a modulation. Refused where it would make a loop of connections that was not there.
pub fn move_connection(document: &mut Document, id: ConnectionId, to: NewEnd) -> Result<(), EditError> {
    let id = as_shown(document, id)?;
    let connection = document.connection(id).ok_or(EditError::NoSuchConnection)?;
    let (source, heard, modulation) = source_of(document, id)?;
    match to {
        NewEnd::From(from) if from == heard.from => return Err(EditError::AlreadyThere),
        NewEnd::To(input, side) if input == connection.to && side == connection.side => {
            return Err(EditError::AlreadyThere);
        }
        _ => {}
    }
    whole(document, |document| {
        let delayed = delayed_now(document);
        let mut kept = Vec::new();
        match (to, modulation) {
            (NewEnd::From(from), Some(modulation)) => {
                document.reroute(&[(source, from, heard.to, heard.side)])?;
                kept.extend(heard.delayed.then_some(source));
                rerange(document, modulation)?;
            }
            (NewEnd::To(input, side), Some(modulation)) => {
                let old = spec(document, connection.to.module)?.inputs()[connection.to.port];
                let new = *spec(document, input.module)?.inputs().get(input.port).ok_or(EditError::NoSuchPort)?;
                if !new.audio && !new.straight && new.unit == old.unit {
                    document.reroute(&[(id, connection.from, input, side)])?;
                    kept.extend(connection.delayed.then_some(id));
                } else {
                    remove_modulation(document, modulation)?;
                    connect_side(document, heard.from, input, side)?;
                }
            }
            (NewEnd::From(from), None) => {
                if joins_plainly(document, from, connection.to)? {
                    document.reroute(&[(id, from, connection.to, connection.side)])?;
                    kept.extend(connection.delayed.then_some(id));
                } else {
                    document.disconnect(id)?;
                    connect_side(document, from, connection.to, connection.side)?;
                }
            }
            (NewEnd::To(input, side), None) => {
                if joins_plainly(document, connection.from, input)? {
                    let usual = |end: End| spec(document, end.module).map(|spec| spec.inputs()[end.port].usually);
                    let (was_usual, now_usual) = (usual(connection.to)?, usual(input)?);
                    document.reroute(&[(id, connection.from, input, side)])?;
                    if connection.combines == was_usual {
                        document.set_combines(id, now_usual)?;
                    }
                    kept.extend(connection.delayed.then_some(id));
                } else {
                    document.disconnect(id)?;
                    connect_side(document, connection.from, input, side)?;
                }
            }
        }
        no_new_loops(document, &delayed, &kept)
    })
}

/// Swaps where two connections come from, as the tree shows them (Rory, 5 November 2026): each
/// keeps where it goes, its side, and how it combines, and a modulation its minimum and maximum,
/// read now against where its new modulator lies, so that LFO 1 on the cutoff and LFO 2 on the
/// pitch become LFO 2 on the cutoff and LFO 1 on the pitch at the ranges each input had. A plain
/// connection is swapped only with a source it could be connected to plainly. Refused where it
/// would make a loop of connections that was not there.
pub fn swap_connections(document: &mut Document, a: ConnectionId, b: ConnectionId) -> Result<(), EditError> {
    let (a, b) = (as_shown(document, a)?, as_shown(document, b)?);
    if a == b {
        return Err(EditError::AlreadyThere);
    }
    let (a_source, a_heard, a_modulation) = source_of(document, a)?;
    let (b_source, b_heard, b_modulation) = source_of(document, b)?;
    if a_heard.from == b_heard.from {
        return Err(EditError::AlreadyThere);
    }
    for (heard, modulation, from) in [(a_heard, a_modulation, b_heard.from), (b_heard, b_modulation, a_heard.from)] {
        if modulation.is_none() && !joins_plainly(document, from, heard.to)? {
            return Err(EditError::CannotSwap);
        }
    }
    whole(document, |document| {
        let delayed = delayed_now(document);
        document.reroute(&[
            (a_source, b_heard.from, a_heard.to, a_heard.side),
            (b_source, a_heard.from, b_heard.to, b_heard.side),
        ])?;
        let kept: Vec<ConnectionId> = [(a_source, a_heard), (b_source, b_heard)]
            .into_iter()
            .filter(|(_, heard)| heard.delayed)
            .map(|(id, _)| id)
            .collect();
        for modulation in [a_modulation, b_modulation].into_iter().flatten() {
            rerange(document, modulation)?;
        }
        no_new_loops(document, &delayed, &kept)
    })
}

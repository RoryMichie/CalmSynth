//! The controller's gestures: edits of the patch as a player makes them, each one or a few of the
//! document's own edits with the patch's rules about them. Rory's design, recorded in
//! docs/decided.md: connections make a modulation where they join anything but sound to sound;
//! deleting a module or a connection puts back together what it leaves apart; the output, the
//! voice sum, and the note are part of every patch and are neither deleted nor added; and new
//! modules are inserted between, before, or beside what the player is on, or free of anything.

use std::sync::Arc;

use crate::document::{Connected, ConnectionId, Document, EditError, End, ModuleId, Side};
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
    /// Beside a module: it is connected to wherever that module is.
    Beside(ModuleId),
    /// Connected to nothing, and named so: "free VA1".
    Free,
}

fn spec(document: &Document, module: ModuleId) -> Result<&dyn ModuleSpec, EditError> {
    document.module(module).ok_or(EditError::NoSuchModule)
}

/// Connects sound to sound with one rule of the patch's: the whole half of a module of two
/// halves, which is already every voice summed, connected to the summed voices' sound joins the
/// bus after the sum instead, going to whatever the sum feeds, or to the output where it feeds
/// nothing yet. Every voice would otherwise hear the one signal and the sum add it once for each
/// voice sounding, so that three notes of an instrument kit played three times as loud as one
/// (tests.md, the instrument kit). Anything else goes in as asked, a global oscillator a player
/// has put beside its sister included (Rory, 30 September 2026, insert before with no input for
/// sound).
fn connect_joining_the_bus(
    document: &mut Document,
    from: End,
    to: End,
    side: Side,
) -> Result<Connected, EditError> {
    let destination = spec(document, to.module)?;
    let input = *destination
        .inputs()
        .get(to.port)
        .ok_or(EditError::NoSuchPort)?;
    let source = spec(document, from.module)?;
    let output = *source
        .outputs()
        .get(from.port)
        .ok_or(EditError::NoSuchPort)?;
    if !(destination.sums_voices() && input.audio && output.half == Half::Whole) {
        return document.connect_side(from, to, side);
    }
    let mut fed: Vec<End> = document
        .connections()
        .filter(|(_, connection)| connection.from.module == to.module)
        .map(|(_, connection)| connection.to)
        .collect();
    if fed.is_empty() {
        fed.push(document.output().port(0));
    }
    let mut made = None;
    for target in fed {
        match document.connect_side(from, target, side) {
            Ok(connected) => {
                made.get_or_insert(connected);
            }
            Err(EditError::AlreadyConnected) => {}
            Err(error) => return Err(error),
        }
    }
    made.ok_or(EditError::AlreadyConnected)
}

/// Connects an output to an input: straight, where both are sound or the input takes its signal straight, and
/// otherwise by way of a new modulation, starting at the depth the input declares, and adding or multiplying as the input
/// usually has it.
pub fn connect(document: &mut Document, from: End, to: End) -> Result<(), EditError> {
    connect_side(document, from, to, Side::Both)
}

/// As [`connect`], to one side of an input with two channels, or to both: the left and right of
/// a cutoff, say, each moved by a modulator of its own.
pub fn connect_side(
    document: &mut Document,
    from: End,
    to: End,
    side: Side,
) -> Result<(), EditError> {
    let output = *spec(document, from.module)?
        .outputs()
        .get(from.port)
        .ok_or(EditError::NoSuchPort)?;
    let input = *spec(document, to.module)?
        .inputs()
        .get(to.port)
        .ok_or(EditError::NoSuchPort)?;
    if (output.audio && input.audio) || input.straight {
        connect_joining_the_bus(document, from, to, side).map(drop)
    } else {
        let (minimum, maximum) = input.depth;
        document
            .modulate_side(from, to, side, minimum, maximum)
            .map(drop)
    }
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
        .filter(|connection| {
            connection.from.module == module && outputs[connection.from.port].audio
        })
        .collect();
    Ok((arriving, leaving))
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
/// to wherever its sound went, so that osc to filter to out becomes osc to out. The modulations
/// it moved things through, or was moved through, go with it, as connections do. A modulation
/// is deleted with nothing put back, and the modulations of its minimum and maximum with it;
/// one of the kinds every patch has is not deleted at all.
pub fn remove_module(document: &mut Document, module: ModuleId) -> Result<(), EditError> {
    let spec = spec(document, module)?;
    if spec.is_core() {
        return Err(EditError::Core);
    }
    if spec.is_modulation() {
        return remove_modulation(document, module);
    }
    let (arriving, leaving) = sound_through(document, module)?;
    let mut neighbours = Vec::new();
    for (_, connection) in document.connections() {
        for end in [connection.from.module, connection.to.module] {
            if (connection.from.module == module || connection.to.module == module)
                && end != module
                && !neighbours.contains(&end)
            {
                neighbours.push(end);
            }
        }
    }
    document.remove(module)?;
    for came in arriving {
        join(document, came.from, &leaving);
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
/// sound that leaves its source feeding nothing joins the source to wherever the
/// module it fed sent its sound, so that an oscillator unthreaded from a filter is not left
/// alone.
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
    let sound = spec(document, connection.from.module)?.outputs()[connection.from.port].audio
        && spec(document, connection.to.module)?.inputs()[connection.to.port].audio;
    document.disconnect(id)?;
    let lonely = !document
        .connections()
        .any(|(_, other)| other.from.module == connection.from.module);
    if sound && lonely {
        join(document, connection.from, &leaving);
    }
    Ok(())
}

/// Splits one of a module's points in two, or takes one out (Rory, 2 October 2026): an MSEG's.
/// What was connected to the points after it moves with them, and what was connected to a point
/// taken out goes with it, a modulation left moving nothing deleted as a connection's is.
pub fn reshape(
    document: &mut Document,
    module: ModuleId,
    change: crate::settings::Reshape,
) -> Result<(), EditError> {
    let spec = spec(document, module)?;
    let rests: Vec<f32> = spec
        .inputs()
        .iter()
        .enumerate()
        .map(|(port, input)| document.rest(module.port(port)).unwrap_or(input.rest))
        .collect();
    let (reshaped, moved) = spec.reshaped(change, &rests)?;
    for from in document.replace_moving(module, reshaped, &moved)? {
        if is_idle_modulation(document, from) {
            remove_modulation(document, from)?;
        }
    }
    Ok(())
}

/// The input a new module is joined by: its first for sound that it listens to, or else its
/// first.
fn main_input(spec: &dyn ModuleSpec) -> Option<usize> {
    let inputs = spec.inputs();
    inputs
        .iter()
        .position(|input| input.audio && input.used)
        .or((!inputs.is_empty()).then_some(0))
}

/// Adds a module and joins it where `how` says, named by its kind and the first free number, or
/// for [`Insert::Free`] with "free" before its kind.
pub fn insert(
    document: &mut Document,
    how: Insert,
    new: Arc<dyn ModuleSpec>,
) -> Result<ModuleId, EditError> {
    if new.is_core() {
        return Err(EditError::Core);
    }
    // Before a parameter, the new module modulates it, and is made as Insert free makes it.
    let parameter = match how {
        Insert::Before(end) => !spec(document, end.module)?
            .inputs()
            .get(end.port)
            .ok_or(EditError::NoSuchPort)?
            .audio,
        _ => false,
    };
    // Into a path of sound, a module is made to take the sound up.
    let new = match how {
        Insert::Before(_) if parameter => new.freed().unwrap_or(new),
        Insert::Between(_) | Insert::Before(_) => new.threaded().unwrap_or(new),
        _ => new,
    };
    // Everything is checked before the module is added, so that a refusal leaves the patch as
    // it was.
    let input = main_input(&*new);
    // Before an input for sound, only an input for sound takes up what was connected there.
    let sound_input = new.inputs().iter().position(|input| input.audio && input.used);
    let has_output = !new.outputs().is_empty();
    match how {
        Insert::Between(connection) => {
            document
                .connection(connection)
                .ok_or(EditError::NoSuchConnection)?;
            if input.is_none() || !has_output {
                return Err(EditError::NoSuchPort);
            }
        }
        Insert::Before(_) => {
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
    // for all voices as the oscillator it goes in beside does (Rory, 29 September 2026).
    let new = match how {
        Insert::Free => new.freed().unwrap_or(new),
        _ => new,
    };
    let sister = match how {
        _ if !new.is_oscillator() || parameter => None,
        Insert::Beside(module) => Some(module),
        Insert::Between(connection) => document.connection(connection).map(|c| c.from.module),
        Insert::Before(end) => document
            .connections()
            .find(|(_, c)| c.to == end)
            .map(|(_, c)| c.from.module),
        Insert::Free => None,
    }
    .filter(|&module| spec(document, module).is_ok_and(|s| s.is_oscillator()))
    .and_then(|module| document.voicing(module));
    let stem = match how {
        Insert::Free => format!("free {}", new.short_name()),
        _ => new.short_name().to_string(),
    };
    let name = document.first_free_name(&stem);
    let outputs = new.outputs().len();
    let added = document.add_named(new, name);
    if let Some(voicing) = sister {
        document.set_voicing(added, voicing)?;
    }
    match how {
        Insert::Between(connection) => {
            let was = document.connection(connection).expect("checked");
            document.disconnect(connection)?;
            document.connect(was.from, added.port(input.expect("checked")))?;
            let made = connect_joining_the_bus(document, added.port(0), was.to, was.side)?;
            document.set_combines(made.id, was.combines)?;
        }
        Insert::Before(end) if parameter => connect(document, added.port(0), end)?,
        Insert::Before(end) => {
            if let Some(input) = sound_input {
                let arriving: Vec<(ConnectionId, crate::Connection)> = document
                    .connections()
                    .filter(|(_, connection)| connection.to == end)
                    .collect();
                for (id, came) in arriving {
                    document.disconnect(id)?;
                    document.connect(came.from, added.port(input))?;
                }
            }
            connect_joining_the_bus(document, added.port(0), end, Side::Both)?;
        }
        Insert::Beside(module) => {
            let leaving: Vec<crate::Connection> = document
                .connections()
                .map(|(_, connection)| connection)
                .filter(|connection| connection.from.module == module)
                .collect();
            for went in leaving {
                let port = went.from.port.min(outputs - 1);
                if let Ok(made) = connect_joining_the_bus(document, added.port(port), went.to, went.side) {
                    document.set_combines(made.id, went.combines)?;
                }
            }
        }
        Insert::Free => {}
    }
    Ok(added)
}

/// Replaces a module with a new one, of another kind or the same, keeping what it can (Rory, 29
/// September 2026). A connection to an input or from an output is kept where the new module has
/// a port of the same name, pitch to pitch, and failing a name, the old module's first port for
/// sound goes to the new one's; the rest of every input of the same name is kept, as is the
/// voicing where the new module's is not its nature. A modulation left feeding nothing, or fed by
/// nothing, is deleted, as it would do nothing. The new module keeps the old one's name where the
/// player gave it one, and is otherwise named as its own kind is: "VA1" replaced by a wavetable
/// becomes "WT1", and "free VA1" "free WT1". A core module is neither replaced nor made.
pub fn replace(
    document: &mut Document,
    module: ModuleId,
    new: Arc<dyn ModuleSpec>,
) -> Result<ModuleId, EditError> {
    let old = spec(document, module)?;
    if old.is_core() || new.is_core() {
        return Err(EditError::Core);
    }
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
    let rests: Vec<(&'static str, f32)> = old
        .inputs()
        .iter()
        .enumerate()
        .map(|(port, input)| (input.name, document.rest(module.port(port)).unwrap_or(input.rest)))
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
    let numbered = |stem: &str| {
        name.strip_prefix(stem)
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    };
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
    if !fixed {
        document.set_voicing(added, voicing)?;
    }
    for (port, input) in new_inputs.iter().enumerate() {
        if let Some(&(_, rest)) = rests.iter().find(|&&(name, _)| name == input.name) {
            document.set_rest(added.port(port), rest)?;
        }
    }
    let end = |end: End, map: &[Option<usize>]| {
        if end.module == module {
            map[end.port].map(|port| added.port(port))
        } else {
            Some(end)
        }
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
        // To the side it was, or to both where the new input has one channel. What the new
        // module gives goes by the patch's rule for sound into the summed voices: an oscillator
        // replaced by an instrument kit left the kit's whole half in the sum, heard once for
        // each voice sounding, so that a note's ring stepped down as other voices ended (Rory,
        // 4 October 2026).
        let made = if was.from.module == module {
            connect_joining_the_bus(document, from, to, was.side)
                .or_else(|_| connect_joining_the_bus(document, from, to, Side::Both))
        } else {
            document
                .connect_side(from, to, was.side)
                .or_else(|_| document.connect(from, to))
        };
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

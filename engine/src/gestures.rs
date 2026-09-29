//! The controller's gestures: edits of the patch as a player makes them, each one or a few of the
//! document's own edits with the patch's rules about them. Rory's design, recorded in CLAUDE.md
//! section 1: connections make a modulation where they join anything but sound to sound;
//! deleting a module or a connection puts back together what it leaves apart; the output, the
//! voice sum, and the note are part of every patch and are neither deleted nor added; and new
//! modules are inserted between, before, or beside what the player is on, or free of anything.

use std::sync::Arc;

use crate::document::{ConnectionId, Document, EditError, End, ModuleId};
use crate::module::ModuleSpec;

/// Where a new module goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Insert {
    /// Into a connection: a to b becomes a to it to b.
    Between(ConnectionId),
    /// Before an input: everything connected to the input is connected to it instead, and it
    /// to the input.
    Before(End),
    /// Beside a module: it is connected to wherever that module is.
    Beside(ModuleId),
    /// Connected to nothing, and named so: "free osc 1".
    Free,
}

fn spec(document: &Document, module: ModuleId) -> Result<&dyn ModuleSpec, EditError> {
    document.module(module).ok_or(EditError::NoSuchModule)
}

/// Connects an output to an input: straight, where both are sound, and otherwise by way of a new
/// modulation, starting at the depth the input declares, and adding or multiplying as the input
/// usually has it.
pub fn connect(document: &mut Document, from: End, to: End) -> Result<(), EditError> {
    let output = *spec(document, from.module)?
        .outputs()
        .get(from.port)
        .ok_or(EditError::NoSuchPort)?;
    let input = *spec(document, to.module)?
        .inputs()
        .get(to.port)
        .ok_or(EditError::NoSuchPort)?;
    if output.audio && input.audio {
        document.connect(from, to).map(drop)
    } else {
        let (minimum, maximum) = input.depth;
        document.modulate(from, to, minimum, maximum).map(drop)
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

/// Joins `from` to where `leaving` went, each as it went there, adding or multiplying; a pair
/// already joined is left as it is.
fn join(document: &mut Document, from: End, leaving: &[crate::Connection]) {
    for went in leaving {
        if let Ok(made) = document.connect(from, went.to) {
            let _ = document.set_combines(made.id, went.combines);
        }
    }
}

/// Deletes a module, and puts its sound's path back together: whatever fed its sound is joined
/// to wherever its sound went, so that osc to filter to out becomes osc to out. A modulation is
/// deleted with nothing put back; one of the kinds every patch has is not deleted at all.
pub fn remove_module(document: &mut Document, module: ModuleId) -> Result<(), EditError> {
    let spec = spec(document, module)?;
    if spec.is_core() {
        return Err(EditError::Core);
    }
    if spec.is_modulation() {
        return document.remove(module);
    }
    let (arriving, leaving) = sound_through(document, module)?;
    document.remove(module)?;
    for came in arriving {
        join(document, came.from, &leaving);
    }
    Ok(())
}

/// Deletes a connection. One to or from a modulation deletes the modulation, and nothing is put
/// back. One of sound that leaves its source feeding nothing joins the source to wherever the
/// module it fed sent its sound, so that an oscillator unthreaded from a filter is not left
/// alone.
pub fn remove_connection(document: &mut Document, id: ConnectionId) -> Result<(), EditError> {
    let connection = document.connection(id).ok_or(EditError::NoSuchConnection)?;
    for end in [connection.from.module, connection.to.module] {
        if spec(document, end)?.is_modulation() {
            return document.remove(end);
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

/// The input a new module is joined by: its first for sound, or else its first.
fn main_input(spec: &dyn ModuleSpec) -> Option<usize> {
    let inputs = spec.inputs();
    inputs
        .iter()
        .position(|input| input.audio)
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
    // Everything is checked before the module is added, so that a refusal leaves the patch as
    // it was.
    let input = main_input(&*new);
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
        Insert::Before(end) => {
            spec(document, end.module)?
                .inputs()
                .get(end.port)
                .ok_or(EditError::NoSuchPort)?;
            if input.is_none() || !has_output {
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
    let stem = match how {
        Insert::Free => format!("free {}", new.short_name()),
        _ => new.short_name().to_string(),
    };
    let name = document.first_free_name(&stem);
    let outputs = new.outputs().len();
    let added = document.add_named(new, name);
    match how {
        Insert::Between(connection) => {
            let was = document.connection(connection).expect("checked");
            document.disconnect(connection)?;
            document.connect(was.from, added.port(input.expect("checked")))?;
            let made = document.connect(added.port(0), was.to)?;
            document.set_combines(made.id, was.combines)?;
        }
        Insert::Before(end) => {
            let arriving: Vec<(ConnectionId, crate::Connection)> = document
                .connections()
                .filter(|(_, connection)| connection.to == end)
                .collect();
            for (id, came) in arriving {
                document.disconnect(id)?;
                document.connect(came.from, added.port(input.expect("checked")))?;
            }
            document.connect(added.port(0), end)?;
        }
        Insert::Beside(module) => {
            let leaving: Vec<crate::Connection> = document
                .connections()
                .map(|(_, connection)| connection)
                .filter(|connection| connection.from.module == module)
                .collect();
            for went in leaving {
                let port = went.from.port.min(outputs - 1);
                if let Ok(made) = document.connect(added.port(port), went.to) {
                    document.set_combines(made.id, went.combines)?;
                }
            }
        }
        Insert::Free => {}
    }
    Ok(added)
}

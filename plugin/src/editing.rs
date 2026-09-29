//! The editing side: the patch, the planner, and turning a controller's request into an edit, a
//! new plan for the audio thread, and a reply. It lives behind a lock that only the host's main
//! thread and the link to the controller take; the audio thread never does.

use calmsynth_engine::{
    Combines, ConnectionId, Document, End, Handover, ModuleId, Planner, Signal, Voicing,
};
use calmsynth_protocol as protocol;

/// The patch and what builds its plans, with the ends of the two queues to and from the audio
/// thread.
pub struct Editing {
    pub document: Document,
    pub planner: Planner,
    /// Counts the patch's changes.
    pub revision: u64,
    /// New plans, to the audio thread.
    pub to_audio: rtrb::Producer<Box<Handover>>,
    /// Plans the audio thread has finished with, to be dropped here.
    pub returned: rtrb::Consumer<Box<Handover>>,
}

impl Editing {
    /// Drops the plans the audio thread has handed back.
    pub fn drop_returned(&mut self) {
        while self.returned.pop().is_ok() {}
    }

    /// Carries out a request, and says what became of it.
    pub fn apply(&mut self, request: protocol::Request) -> protocol::Reply {
        let error = if self.to_audio.slots() == 0 {
            // A plan built must be installed, so none is built that cannot be sent.
            Some("the synthesizer is busy; try again".to_string())
        } else {
            let mut edited = self.document.clone();
            match edit(&mut edited, request.command) {
                Ok(()) => {
                    self.document = edited;
                    self.revision += 1;
                    let handover = self.planner.plan(&self.document);
                    if self.to_audio.push(handover).is_err() {
                        unreachable!("a slot was free and only this side pushes");
                    }
                    None
                }
                Err(error) => Some(error),
            }
        };
        protocol::Reply {
            id: request.id,
            revision: self.revision,
            error,
        }
    }

    /// The patch as the protocol has it.
    pub fn patch(&self) -> protocol::PatchMessage {
        let document = &self.document;
        let modules = document
            .modules()
            .map(|(id, spec)| protocol::Module {
                id: id.number(),
                name: spec.name().to_string(),
                voicing: match document.voicing(id).expect("the document's own module") {
                    Voicing::PerVoice => protocol::Voicing::PerVoice,
                    Voicing::Global => protocol::Voicing::Global,
                    Voicing::Follow => protocol::Voicing::Follow,
                },
                inputs: spec
                    .inputs()
                    .into_iter()
                    .map(|input| protocol::Input {
                        name: input.name.to_string(),
                        stereo: input.signal == Signal::Stereo,
                        rest: input.rest,
                        usually: combines(input.usually),
                    })
                    .collect(),
                outputs: spec
                    .outputs()
                    .into_iter()
                    .map(|output| protocol::Output {
                        name: output.name.to_string(),
                        stereo: output.signal == Signal::Stereo,
                        lowest: output.lowest,
                        highest: output.highest,
                    })
                    .collect(),
            })
            .collect();
        let connections = document
            .connections()
            .map(|(id, connection)| protocol::Connection {
                id: id.number(),
                from: end(connection.from),
                to: end(connection.to),
                delayed: connection.delayed,
                combines: combines(connection.combines),
            })
            .collect();
        protocol::PatchMessage {
            revision: self.revision,
            patch: protocol::Patch {
                voices: document.voices() as u32,
                modules,
                connections,
            },
        }
    }
}

fn combines(combines: Combines) -> protocol::Combines {
    match combines {
        Combines::Adds => protocol::Combines::Adds,
        Combines::Multiplies => protocol::Combines::Multiplies,
    }
}

fn end(end: End) -> protocol::End {
    protocol::End {
        module: end.module.number(),
        port: end.port as u32,
    }
}

fn engine_end(end: protocol::End) -> End {
    ModuleId::from_number(end.module).port(end.port as usize)
}

/// Makes the change a command asks for, or says in words why not.
fn edit(document: &mut Document, command: protocol::Command) -> Result<(), String> {
    use protocol::Command;
    let words = |error: calmsynth_engine::EditError| error.to_string();
    match command {
        Command::Connect { from, to } => document
            .connect(engine_end(from), engine_end(to))
            .map(drop)
            .map_err(words),
        Command::Disconnect { connection } => document
            .disconnect(ConnectionId::from_number(connection))
            .map_err(words),
        Command::Modulate {
            from,
            to,
            minimum,
            maximum,
        } => document
            .modulate(engine_end(from), engine_end(to), minimum, maximum)
            .map(drop)
            .map_err(words),
        Command::Remove { module } => document
            .remove(ModuleId::from_number(module))
            .map_err(words),
        Command::SetCombines {
            connection,
            combines,
        } => document
            .set_combines(
                ConnectionId::from_number(connection),
                match combines {
                    protocol::Combines::Adds => Combines::Adds,
                    protocol::Combines::Multiplies => Combines::Multiplies,
                },
            )
            .map_err(words),
        Command::SetDelayed {
            connection,
            delayed,
        } => document
            .set_delayed(ConnectionId::from_number(connection), delayed)
            .map_err(words),
        Command::SetVoices { voices } => document.set_voices(voices as usize).map_err(words),
    }
}

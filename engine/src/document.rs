//! The patch document: modules, and the connections between them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use crate::module::{Combines, MOST_VOICES, ModuleSpec, Voicing};
use crate::modules::{Modulation, Output};

/// Names a module for the life of the document. Never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModuleId(u32);

impl ModuleId {
    /// The number that names the module, as it is written down or sent to a controller.
    pub fn number(self) -> u32 {
        self.0
    }

    /// The module named by a number, as it is written down or sent by a controller. Whether the
    /// document has such a module is the document's to say.
    pub fn from_number(number: u32) -> Self {
        Self(number)
    }

    /// One of this module's ports: an output where a connection starts, an input where it ends.
    pub fn port(self, port: usize) -> End {
        End { module: self, port }
    }
}

/// Names a connection for the life of the document. Never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConnectionId(u32);

impl ConnectionId {
    /// The number that names the connection.
    pub fn number(self) -> u32 {
        self.0
    }

    /// The connection named by a number; whether there is one is the document's to say.
    pub fn from_number(number: u32) -> Self {
        Self(number)
    }
}

/// One end of a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct End {
    pub module: ModuleId,
    pub port: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Connection {
    /// An output port.
    pub from: End,
    /// An input port.
    pub to: End,
    /// Whether the connection carries one sample of latency.
    pub delayed: bool,
    /// What the connection does to the input. It starts as the input usually has it.
    pub combines: Combines,
}

/// What [`Document::modulate`] made: the modulation, the connection from the modulator to it, and
/// the connection from it to the input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Modulated {
    pub modulation: ModuleId,
    pub from: Connected,
    pub to: Connected,
}

/// What [`Document::connect`] made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Connected {
    pub id: ConnectionId,
    /// True where the connection would have closed a cycle and so was made delayed.
    pub delayed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditError {
    NoSuchModule,
    NoSuchPort,
    NoSuchConnection,
    AlreadyConnected,
    /// Taking the delay off this connection would leave a cycle with no delay in it.
    WouldCloseCycle,
    OutputCannotBeRemoved,
    /// The module is per voice or global by its nature, and the patch cannot say otherwise.
    VoicingIsFixed,
    /// A patch has at least one voice and at most [`MOST_VOICES`].
    NoSuchNumberOfVoices,
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoSuchModule => "there is no such module",
            Self::NoSuchPort => "the module has no such port",
            Self::NoSuchConnection => "there is no such connection",
            Self::AlreadyConnected => "the two ports are already connected",
            Self::WouldCloseCycle => "a cycle needs a delayed connection in it",
            Self::OutputCannotBeRemoved => "the output cannot be removed",
            Self::VoicingIsFixed => "the module cannot be made per voice or global",
            Self::NoSuchNumberOfVoices => "a patch has from 1 to 64 voices",
        })
    }
}

impl std::error::Error for EditError {}

/// A patch.
///
/// The patch is a free graph, and one rule is kept through every edit: with its delayed
/// connections taken out, the patch has no cycle.
///
/// What an input hears of its connections is set out at [`Combines`]. The order the connections
/// were made in is part of the patch, because floating-point arithmetic gives different bits in
/// a different order.
///
/// Every module has a [`Voicing`]. It starts as its kind usually is, and the patch may say
/// otherwise.
#[derive(Clone, Debug)]
pub struct Document {
    modules: BTreeMap<ModuleId, Placed>,
    connections: BTreeMap<ConnectionId, Connection>,
    output: ModuleId,
    voices: usize,
    next_module: u32,
    next_connection: u32,
}

/// A module as the patch has it.
#[derive(Clone, Debug)]
struct Placed {
    spec: Arc<dyn ModuleSpec>,
    voicing: Voicing,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    /// How many voices a new patch has.
    pub const USUAL_VOICES: usize = 16;

    /// An empty patch: the output, and nothing connected to it.
    pub fn new() -> Self {
        let mut document = Self {
            modules: BTreeMap::new(),
            connections: BTreeMap::new(),
            output: ModuleId(0),
            voices: Self::USUAL_VOICES,
            next_module: 0,
            next_connection: 0,
        };
        document.output = document.add(Output {
            _made_by_the_document: (),
        });
        document
    }

    pub fn output(&self) -> ModuleId {
        self.output
    }

    /// The most notes the patch can sound at once.
    pub fn voices(&self) -> usize {
        self.voices
    }

    pub fn set_voices(&mut self, voices: usize) -> Result<(), EditError> {
        if !(1..=MOST_VOICES).contains(&voices) {
            return Err(EditError::NoSuchNumberOfVoices);
        }
        self.voices = voices;
        Ok(())
    }

    pub fn module(&self, id: ModuleId) -> Option<&dyn ModuleSpec> {
        self.modules.get(&id).map(|placed| &*placed.spec)
    }

    /// What the patch says the module is.
    pub fn voicing(&self, id: ModuleId) -> Option<Voicing> {
        self.modules.get(&id).map(|placed| placed.voicing)
    }

    pub fn set_voicing(&mut self, id: ModuleId, voicing: Voicing) -> Result<(), EditError> {
        let placed = self.modules.get_mut(&id).ok_or(EditError::NoSuchModule)?;
        if placed.spec.voicing_is_fixed() {
            return Err(EditError::VoicingIsFixed);
        }
        placed.voicing = voicing;
        Ok(())
    }

    /// The modules that are per voice, once those that follow have been settled.
    ///
    /// A module that follows is per voice if any connection to it, delayed or not, brings a
    /// signal for every voice; and a module brings one if it is per voice and is not where the
    /// voices are summed. Settling starts with every follower global and makes per voice, over
    /// and over, each that hears one, until none is left to change; so followers that feed only
    /// one another in a ring are global.
    pub fn per_voice(&self) -> BTreeSet<ModuleId> {
        let mut per_voice: BTreeSet<ModuleId> = self
            .modules
            .iter()
            .filter(|(_, placed)| placed.voicing == Voicing::PerVoice)
            .map(|(&id, _)| id)
            .collect();
        loop {
            let joining: Vec<ModuleId> = self
                .connections
                .values()
                .filter(|connection| {
                    let from = &self.modules[&connection.from.module];
                    let to = &self.modules[&connection.to.module];
                    to.voicing == Voicing::Follow
                        && !per_voice.contains(&connection.to.module)
                        && per_voice.contains(&connection.from.module)
                        && !from.spec.sums_voices()
                })
                .map(|connection| connection.to.module)
                .collect();
            if joining.is_empty() {
                return per_voice;
            }
            per_voice.extend(joining);
        }
    }

    /// Every module, in the order they were added.
    pub fn modules(&self) -> impl Iterator<Item = (ModuleId, &dyn ModuleSpec)> {
        self.modules.iter().map(|(&id, placed)| (id, &*placed.spec))
    }

    pub fn connection(&self, id: ConnectionId) -> Option<Connection> {
        self.connections.get(&id).copied()
    }

    /// Every connection, in the order they were made.
    pub fn connections(&self) -> impl Iterator<Item = (ConnectionId, Connection)> {
        self.connections
            .iter()
            .map(|(&id, &connection)| (id, connection))
    }

    pub fn add(&mut self, spec: impl ModuleSpec + 'static) -> ModuleId {
        let id = ModuleId(self.next_module);
        self.next_module += 1;
        let voicing = spec.voicing();
        let spec = Arc::new(spec);
        self.modules.insert(id, Placed { spec, voicing });
        id
    }

    /// Removes a module and every connection to or from it.
    pub fn remove(&mut self, id: ModuleId) -> Result<(), EditError> {
        if id == self.output {
            return Err(EditError::OutputCannotBeRemoved);
        }
        self.modules.remove(&id).ok_or(EditError::NoSuchModule)?;
        self.connections
            .retain(|_, connection| connection.from.module != id && connection.to.module != id);
        Ok(())
    }

    /// Connects an output port to an input port. A connection that would close a cycle is made
    /// delayed.
    pub fn connect(&mut self, from: End, to: End) -> Result<Connected, EditError> {
        let source = self
            .modules
            .get(&from.module)
            .ok_or(EditError::NoSuchModule)?;
        let destination = self
            .modules
            .get(&to.module)
            .ok_or(EditError::NoSuchModule)?;
        let inputs = destination.spec.inputs();
        let input = inputs.get(to.port).ok_or(EditError::NoSuchPort)?;
        if from.port >= source.spec.outputs().len() {
            return Err(EditError::NoSuchPort);
        }
        if self
            .connections
            .values()
            .any(|connection| connection.from == from && connection.to == to)
        {
            return Err(EditError::AlreadyConnected);
        }
        let delayed = self.reaches(to.module, from.module);
        let id = ConnectionId(self.next_connection);
        self.next_connection += 1;
        let combines = input.usually;
        self.connections.insert(
            id,
            Connection {
                from,
                to,
                delayed,
                combines,
            },
        );
        Ok(Connected { id, delayed })
    }

    /// Modulates an input from an output, by way of a new [`Modulation`] that gives out
    /// `minimum` where the output is at its lowest and `maximum` where it is at its highest.
    /// The connection to the input does what the input usually has done. Either connection that
    /// would close a cycle is made delayed, as [`Document::connect`] does.
    pub fn modulate(
        &mut self,
        from: End,
        to: End,
        minimum: f32,
        maximum: f32,
    ) -> Result<Modulated, EditError> {
        let source = self
            .modules
            .get(&from.module)
            .ok_or(EditError::NoSuchModule)?;
        let output = *source
            .spec
            .outputs()
            .get(from.port)
            .ok_or(EditError::NoSuchPort)?;
        let destination = self
            .modules
            .get(&to.module)
            .ok_or(EditError::NoSuchModule)?;
        if to.port >= destination.spec.inputs().len() {
            return Err(EditError::NoSuchPort);
        }
        let modulation = self.add(Modulation {
            lowest: output.lowest,
            highest: output.highest,
            minimum,
            maximum,
        });
        let into = self.connect(from, modulation.port(Modulation::SIGNAL))?;
        let out = self.connect(modulation.port(0), to)?;
        Ok(Modulated {
            modulation,
            from: into,
            to: out,
        })
    }

    pub fn disconnect(&mut self, id: ConnectionId) -> Result<(), EditError> {
        self.connections
            .remove(&id)
            .map(drop)
            .ok_or(EditError::NoSuchConnection)
    }

    /// Puts one sample of latency on a connection, or takes it off. Taking it off is refused
    /// where that would leave a cycle with no delay in it.
    pub fn set_delayed(&mut self, id: ConnectionId, delayed: bool) -> Result<(), EditError> {
        let connection = *self
            .connections
            .get(&id)
            .ok_or(EditError::NoSuchConnection)?;
        if connection.delayed
            && !delayed
            && self.reaches(connection.to.module, connection.from.module)
        {
            return Err(EditError::WouldCloseCycle);
        }
        self.connection_mut(id)?.delayed = delayed;
        Ok(())
    }

    pub fn set_combines(&mut self, id: ConnectionId, combines: Combines) -> Result<(), EditError> {
        self.connection_mut(id)?.combines = combines;
        Ok(())
    }

    fn connection_mut(&mut self, id: ConnectionId) -> Result<&mut Connection, EditError> {
        self.connections
            .get_mut(&id)
            .ok_or(EditError::NoSuchConnection)
    }

    /// Whether `to` is `from`, or can be reached from it along connections that are not delayed.
    fn reaches(&self, from: ModuleId, to: ModuleId) -> bool {
        let mut seen = BTreeSet::from([from]);
        let mut pending = vec![from];
        while let Some(module) = pending.pop() {
            if module == to {
                return true;
            }
            for connection in self.connections.values() {
                if connection.from.module == module
                    && !connection.delayed
                    && seen.insert(connection.to.module)
                {
                    pending.push(connection.to.module);
                }
            }
        }
        false
    }
}

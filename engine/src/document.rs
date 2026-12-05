//! The patch document: modules, and the connections between them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use crate::module::{Combines, Governs, Half, ModuleSpec, Pace, Signal, Voicing};
use crate::modules::{Modulation, Output};
use crate::polyphony::{Glide, OldNotes, PolyGlide, Polyphony, VoiceSettings};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Whether a module of this spec offers [`TEMPO_SYNC`]: it has an input that is a time, or it is
/// a time multiplier, whose tempo sync is that of every module it governs.
pub fn offers_tempo_sync(spec: &dyn ModuleSpec) -> bool {
    spec.governs() == Some(Governs::Time)
        || spec.inputs().iter().any(|input| !matches!(input.pace(), Pace::Free | Pace::Beats))
}

/// Which of the played time multiplier's outputs an input hears where its module is governed
/// ([`Document::with_metas`]), or nothing for an input that is not a time.
fn time_output(input: &crate::module::Input) -> Option<usize> {
    match input.pace() {
        Pace::Free => None,
        Pace::Rate => Some(crate::modules::TimeMultiplier::RATE),
        Pace::Duration | Pace::Beats => Some(crate::modules::TimeMultiplier::DURATION),
    }
}

/// Names a module for the life of the document. Never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModuleId(u64);

impl ModuleId {
    /// The number that names the module, as it is written down or sent to a controller. A hidden
    /// copy of a stacked module ([`Document::with_stacks`]) has its original's.
    pub fn number(self) -> u32 {
        self.0 as u32
    }

    /// The module named by a number, as it is written down or sent by a controller. Whether the
    /// document has such a module is the document's to say.
    pub fn from_number(number: u32) -> Self {
        Self(u64::from(number))
    }

    /// Which copy of a stacked module it is ([`Document::with_stacks`]), from 0, the module
    /// itself, and so every module of a patch's own document: what a copy draws at random it
    /// draws apart from the others by this ([`Numbering::copy`](crate::module::Numbering)).
    pub fn copy(self) -> usize {
        if self.0 & STACK_KIND == 0 { (self.0 >> COPY_SHIFT & COPY_MASK) as usize } else { 0 }
    }

    /// Copy `copy` of this module in a stack, from 0, itself.
    pub(crate) fn copied(self, copy: usize) -> Self {
        Self(self.0 | (copy as u64 & COPY_MASK) << COPY_SHIFT)
    }

    /// One of this module's ports: an output where a connection starts, an input where it ends.
    pub fn port(self, port: usize) -> End {
        End { module: self, port }
    }
}

/// Names a connection for the life of the document. Never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConnectionId(u64);

impl ConnectionId {
    /// The number that names the connection.
    pub fn number(self) -> u32 {
        self.0 as u32
    }

    /// The connection named by a number; whether there is one is the document's to say.
    pub fn from_number(number: u32) -> Self {
        Self(u64::from(number))
    }

    /// The connection, or the governing, made again for copy `copy` of a stack, from 0, itself.
    fn copied(self, copy: usize) -> Self {
        Self(self.0 | (copy as u64 & COPY_MASK) << COPY_SHIFT)
    }
}

/// One end of a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct End {
    pub module: ModuleId,
    pub port: usize,
}

/// Which channels of its input a connection arrives at. An input with two channels may hear a
/// connection on one side alone, so that its two sides are moved by different signals; its rest
/// is still one number, heard on both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Side {
    /// Every channel the input has.
    #[default]
    Both,
    /// The left alone: of a signal with two channels, its left.
    Left,
    /// The right alone: of a signal with two channels, its right.
    Right,
}

impl Side {
    /// Whether a connection to this side is heard by the input's channel of that number.
    pub const fn reaches(self, channel: usize) -> bool {
        match self {
            Self::Both => true,
            Self::Left => channel == 0,
            Self::Right => channel == 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Connection {
    /// An output port.
    pub from: End,
    /// An input port.
    pub to: End,
    /// Which channels of the input hear it. A connection to both is the same sound as one to the
    /// left and one to the right.
    pub side: Side,
    /// Whether the connection carries one sample of latency.
    pub delayed: bool,
    /// What the connection does to the input. It starts as the input usually has it.
    pub combines: Combines,
}

/// A metamodule governing a module (docs/engine/metamodules.md): from the meta output of the one
/// to the meta input of the other. It is named as a connection is, by a number no connection of
/// the patch has, and carries no signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Governing {
    /// The metamodule.
    pub from: ModuleId,
    /// The module governed.
    pub to: ModuleId,
    /// Whether what the metamodule does arrives a sample late, as a delayed connection's signal
    /// does: so where the governing would otherwise close a loop.
    pub delayed: bool,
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
    /// Another module already has the name.
    NameTaken,
    /// A module's name has something in it.
    NoName,
    /// A module can be replaced only by one with as many inputs and outputs.
    DifferentPorts,
    /// The output, the voice sum, and the note are part of every patch.
    Core,
    /// The module has no setting of that name.
    NoSuchSetting,
    /// A setting was given a value of another kind: a number for a choice, say.
    WrongKindOfValue,
    /// A setting was given a value outside what it allows.
    OutOfRange,
    /// A connection to one side was asked of an input with one channel.
    OneChannel,
    /// An oscillator's copies were to join an input that does not take them, or the other way.
    Copies,
    /// Partials were to join an input that does not take them, or the other way.
    Partials,
    /// A point was to be split or removed in a module that has no points.
    NoPoints,
    /// The module has no point of that number.
    NoSuchPoint,
    /// An MSEG has at least two points.
    FewestPoints,
    /// An MSEG has at most so many points.
    MostPoints,
    /// An MSEG's release section keeps a held point, its transition, and a released point.
    ReleaseSection,
    /// An MSEG's transition is moved by its setting, not removed.
    TransitionPoint,
    /// Only a module with sound in and sound out can be bypassed.
    CannotBypass,
    /// A module may be put only into a flow.
    NotAFlow,
    /// A flow cannot hold itself, nor a flow that holds it.
    FlowInItself,
    /// A flow is neither replaced by another kind nor made by replacing.
    FlowReplaced,
    /// A flow for all voices cannot hold a module that is per voice by its nature, such as an
    /// instrument kit.
    PerVoiceInFlowForAllVoices,
    /// The module is within a flow for all voices, which says its voicing.
    VoicingByFlow,
    /// A swap or a move would make a loop of connections where there was none.
    MakesLoop,
    /// A move would put the module or the connection where it already is.
    AlreadyThere,
    /// Two modules swap only where each takes up what the other had: both sound out, and
    /// sound in on both or on neither, or nothing coming into the one that has it.
    CannotSwap,
    /// A module moves only where it has sound out and is not a modulation, a flow, or core but for
    /// the voice sum.
    CannotMove,
    /// Only a metamodule governs another module.
    NotAMetamodule,
    /// The module has nothing the metamodule changes: for a time multiplier, no input that is a
    /// time.
    NothingToGovern,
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
            Self::NameTaken => "another module has that name",
            Self::NoName => "a name cannot be empty",
            Self::DifferentPorts => "a connection uses a port the module would lose; take it off first",
            Self::Core => "every patch has that module, and only one",
            Self::CannotBypass => "only a module with sound in and sound out can be bypassed",
            Self::NotAFlow => "that module is not a flow",
            Self::FlowInItself => "a flow cannot hold itself",
            Self::FlowReplaced => "a flow cannot be replaced, nor replace another module",
            Self::PerVoiceInFlowForAllVoices => {
                "a flow for all voices cannot hold a module that is per voice by its nature"
            }
            Self::VoicingByFlow => "its flow plays it for all voices",
            Self::MakesLoop => "that would make a feedback loop",
            Self::AlreadyThere => "it is already there",
            Self::CannotSwap => {
                "only two modules with sound out, and sound in on both or neither, can swap; not a modulation, a flow, the note, or the output"
            }
            Self::CannotMove => "only a module with sound out can move; not a modulation, a flow, the note, or the output",
            Self::NotAMetamodule => "only a metamodule applies to other modules",
            Self::NothingToGovern => "that module has nothing for it to change",
            Self::NoSuchSetting => "the module has no such setting",
            Self::WrongKindOfValue => "that setting takes another kind of value",
            Self::OutOfRange => "that setting does not go so far",
            Self::OneChannel => "that input has one channel, and no left or right",
            Self::Copies => "an oscillator's copies join only an input that takes copies",
            Self::Partials => "partials join only an input that takes partials",
            Self::NoPoints => "that module has no points",
            Self::NoSuchPoint => "the module has no such point",
            Self::FewestPoints => "an MSEG has at least two points",
            Self::MostPoints => "an MSEG has no more points than that",
            Self::ReleaseSection => "a release section keeps a held point, the transition, and a released point",
            Self::TransitionPoint => "the transition is moved by the transition point setting, not removed",
        })
    }
}

impl std::error::Error for EditError {}

/// Whose copies a module copied has (docs/ideas.md, section 2): a group's voices, by the flow that
/// has them or none for the patch's own; or a source's notes, by the source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Copies {
    Voices(Option<ModuleId>),
    Notes(ModuleId),
}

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
    /// What each metamodule governs, numbered among the connections.
    governings: BTreeMap<ConnectionId, Governing>,
    /// Inputs whose resting value the patch sets, in place of what their module's spec says.
    rests: BTreeMap<(ModuleId, usize), f32>,
    output: ModuleId,
    next_module: u64,
    next_connection: u64,
    /// Which patch this is: a number no other patch made in this process has, and that every
    /// copy of this one keeps. Modules and connections are numbered from nothing in every new
    /// patch, so a module's number says which module only within the patch and its copies; a
    /// planner carries state from plan to plan by those numbers, and looks here first.
    lineage: u64,
    /// Where an input of a module played within a chain of partials is, on the chain
    /// ([`Document::with_partials`]): what a rest set while playing is sent to. Empty in a patch's
    /// own document.
    aliases: BTreeMap<(ModuleId, usize), End>,
    /// How many copies each module stacked is played as ([`Document::with_stacks`]), the module
    /// itself among them: what a rest set while playing is sent to besides. Empty in a patch's
    /// own document.
    stacks: BTreeMap<ModuleId, usize>,
}

/// The second highest bit of a module's number, set in the names of the hidden modules that are
/// chains of partials ([`Document::with_partials`]).
const CHAINED: u64 = 1 << 30;

/// The second highest bit of a connection's number, set in the names of the connections a
/// warper is played by ([`Document::with_metas`]).
const WARPED: u64 = 1 << 30;

/// The highest bit of a module's or connection's number, set in the names of the crossings
/// between rates and their connections ([`Document::with_zones`]), which a document's own never
/// reach.
const HIDDEN: u64 = 1 << 31;

/// Above the 32 bits of a number a patch's own document gives, in the names of what a stack is
/// played by ([`Document::with_stacks`]): six bits of which copy, from bit 32, and from bit 40
/// what it is, nothing for a copy of a module or of a connection, each named by its original's
/// number below. A module's or connection's own number is its name with these at nothing, so the
/// first copy is the module itself, and every name is the same from plan to plan.
const COPY_SHIFT: u32 = 32;
const COPY_MASK: u64 = 63;
const STACK_KIND: u64 = 3 << 40;
/// A module that adds a stacked module's copies at one output, named by the module's number,
/// with the output's in the copy's place and whether it is their mean a bit above; and a
/// connection into one, named by the copy and the first connection that hears it.
const STACK_SUM: u64 = 1 << 40;
/// A connection from one copy to the next in a row or in turn, named by the copy it comes from
/// and the number of the module it goes into.
const STACK_LINK: u64 = 2 << 40;

/// The next patch's lineage.
static NEXT_LINEAGE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A module as the patch has it.
#[derive(Clone, Debug)]
struct Placed {
    spec: Arc<dyn ModuleSpec>,
    voicing: Voicing,
    /// What the player calls it.
    name: String,
    /// Counts the times its spec has been replaced, so that a planner knows to build it anew.
    generation: u32,
    /// Muted and soloed by the player (Rory, 5 October 2026), and saved with the patch:
    /// [`crate::silence`] says what they silence.
    muted: bool,
    soloed: bool,
    /// Bypassed by the player, and saved with the patch: its sound goes past it, from its first
    /// sound input straight to where its first sound output went ([`Document::connections_played`]).
    bypassed: bool,
    /// Whether it follows the host's tempo ([`Pace`]), where it has an input that is a time.
    synced: bool,
    /// How many of it are played in a row ([`AUTOSTACK`]), 1 for the module alone.
    stack: usize,
    /// The flow that holds it, or none for a module of the patch itself (docs/engine/flows.md).
    flow: Option<ModuleId>,
    /// The pins the player has set against Randomize where they differ from
    /// [`rolling::pinned_by_default`](crate::rolling::pinned_by_default), saved with the patch.
    pins: BTreeMap<PinPart, bool>,
    /// Whether its minimixer is played whatever its inputs, once one has been set while playing
    /// (engine/src/minimixer.rs): kept for the session, never saved, and heard the same to the
    /// bit as a minimixer not played while its inputs are at rest.
    mixing: bool,
}

/// What a pin keeps where it is through Randomize (docs/engine/randomize.md, section 2): a whole
/// module, or one of its inputs or settings, by name, so that a pin follows its port where a
/// setting renumbers the ports.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PinPart {
    Module,
    Input(String),
    Setting(String),
}

/// Whether a module is per voice by its nature, as an instrument kit is, and so cannot be within a
/// flow for all voices.
fn fixed_per_voice(spec: &dyn ModuleSpec) -> bool {
    spec.voicing_is_fixed() && spec.voicing() == Voicing::PerVoice
}

/// Whether a connection from `from` to `to` would close a loop of what `reaches` holds, a module
/// to itself among them.
fn closes(reaches: &BTreeMap<ModuleId, Vec<ModuleId>>, from: ModuleId, to: ModuleId) -> bool {
    let mut seen = BTreeSet::from([to]);
    let mut pending = vec![to];
    while let Some(module) = pending.pop() {
        if module == from {
            return true;
        }
        for &after in reaches.get(&module).into_iter().flatten() {
            if seen.insert(after) {
                pending.push(after);
            }
        }
    }
    false
}

/// Where a bypassed module's sound goes past it: its first sound input and its first sound output,
/// or nothing for a module without both.
fn bypass_ports(spec: &dyn ModuleSpec) -> Option<(usize, usize)> {
    let (inputs, outputs) = (spec.inputs(), spec.outputs());
    let input = inputs.iter().position(|input| input.audio)?;
    let output = outputs.iter().position(|output| output.audio)?;
    // Partials go past only into partials, and sound only into sound: the partials renderer has
    // partials in and sound out, and nothing to join past it.
    ((inputs[input].signal == Signal::Partials) == (outputs[output].signal == Signal::Partials))
        .then_some((input, output))
}

/// The setting every module with an input in hertz, seconds, or milliseconds offers after its
/// own: whether it follows the host's tempo, played at the tempo over
/// [`SYNC_TEMPO`](crate::module::SYNC_TEMPO). It is the patch's, not the spec's, so changing it
/// rebuilds nothing.
pub const TEMPO_SYNC: &str = "tempo sync";

/// The setting every module that works on sound offers after its own
/// ([`stack_ports`](crate::stacked::stack_ports)): how many of it are played in a row, each
/// hearing the one before (engine/src/stacked.rs). It is the patch's, not the spec's.
pub const AUTOSTACK: &str = "autostack";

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
            governings: BTreeMap::new(),
            rests: BTreeMap::new(),
            output: ModuleId(0),
            next_module: 0,
            next_connection: 0,
            lineage: NEXT_LINEAGE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            aliases: BTreeMap::new(),
            stacks: BTreeMap::new(),
        };
        document.output = document.add(Output { _made_by_the_document: () });
        document
    }

    /// Which patch this is, among those made in this process: the same for a patch and every
    /// copy of it, however edited since, and different for a patch made anew, as one loaded from
    /// a file is. A planner carries nothing from a plan of one lineage into a plan of another.
    pub fn lineage(&self) -> u64 {
        self.lineage
    }

    pub fn output(&self) -> ModuleId {
        self.output
    }

    /// The patch's own note module, which holds how its notes become voices: the first of its
    /// own group (docs/ideas.md, section 2.6).
    fn own_note(&self) -> Option<ModuleId> {
        self.group_note(None)
    }

    /// The group a module is in (docs/ideas.md, section 2.6): the nearest flow around it that has
    /// voices of its own, or none for the patch's own voices.
    pub fn group_of(&self, id: ModuleId) -> Option<ModuleId> {
        self.flows_around(id).into_iter().find(|&flow| self.is_group(flow))
    }

    /// Whether a flow has voices of its own and is among the first so many that do, the patch's
    /// own group with them ([`MOST_VOICE_GROUPS`](crate::module::MOST_VOICE_GROUPS)).
    fn is_group(&self, flow: ModuleId) -> bool {
        let owns = |placed: &Placed| placed.spec.owns_voices();
        self.modules.get(&flow).is_some_and(owns)
            && self.modules.range(..flow).filter(|(_, placed)| owns(placed)).count() + 1
                < crate::module::MOST_VOICE_GROUPS
    }

    /// The patch's groups: its own, none, first, and then each flow with voices of its own, in
    /// the order they were added.
    pub fn groups(&self) -> Vec<Option<ModuleId>> {
        std::iter::once(None)
            .chain(
                self.modules
                    .iter()
                    .filter(|(_, placed)| placed.spec.owns_voices())
                    .map(|(&id, _)| Some(id))
                    .take(crate::module::MOST_VOICE_GROUPS - 1),
            )
            .collect()
    }

    /// A group's note: the first note module in it, and not in a group within it.
    pub fn group_note(&self, group: Option<ModuleId>) -> Option<ModuleId> {
        self.modules
            .iter()
            .find(|&(&id, placed)| placed.spec.voice_settings().is_some() && self.group_of(id) == group)
            .map(|(&id, _)| id)
    }

    /// How a group's notes become voices, as its note holds it; as a new note has it where it
    /// has none.
    pub fn group_settings(&self, group: Option<ModuleId>) -> VoiceSettings {
        self.group_note(group).and_then(|id| self.modules[&id].spec.voice_settings()).unwrap_or_default()
    }

    /// How the patch's own notes become voices, as its note module holds it; as a new note
    /// module has it where there is none.
    pub fn voice_settings(&self) -> VoiceSettings {
        self.group_settings(None)
    }

    /// Changes how the patch's notes become voices, on its note module, which is made where
    /// there is none.
    fn change_voices(
        &mut self,
        change: impl FnOnce(&mut VoiceSettings) -> Result<(), EditError>,
    ) -> Result<(), EditError> {
        let mut voices = self.voice_settings();
        change(&mut voices)?;
        let id = match self.own_note() {
            Some(id) => id,
            None => self.add(crate::modules::NoteSignals::default()),
        };
        let spec = self.modules[&id].spec.with_voice_settings(voices).expect("a note holds voice settings");
        self.replace(id, spec)
    }

    /// The most notes the patch can sound at once.
    pub fn voices(&self) -> usize {
        self.voice_settings().voices()
    }

    /// Makes the patch poly, with so many voices.
    pub fn set_voices(&mut self, voices: usize) -> Result<(), EditError> {
        self.set_polyphony(Polyphony::Poly(voices))
    }

    /// Poly or mono, and how.
    pub fn polyphony(&self) -> Polyphony {
        self.voice_settings().polyphony
    }

    pub fn set_polyphony(&mut self, polyphony: Polyphony) -> Result<(), EditError> {
        self.change_voices(|voices| voices.set_polyphony(polyphony))
    }

    /// How a mono patch with glide glides.
    pub fn glide(&self) -> Glide {
        self.voice_settings().glide
    }

    /// Sets the glide; a time or rate below nothing, a halfway outside 0 to 1, or any not a
    /// number, is refused.
    pub fn set_glide(&mut self, glide: Glide) -> Result<(), EditError> {
        self.change_voices(|voices| voices.set_glide(glide))
    }

    /// The most notes of a poly patch that are held at once, or none for as many as it has
    /// voices. A note beyond them releases the oldest held, as its key coming up would, so that
    /// it rings out as the patch has it: for plucks, one held and the rest ringing.
    pub fn held(&self) -> Option<usize> {
        self.voice_settings().held
    }

    /// Sets the most notes held at once; none held is refused.
    pub fn set_held(&mut self, held: Option<usize>) -> Result<(), EditError> {
        self.change_voices(|voices| voices.set_held(held))
    }

    /// How long a key's release is held back, in seconds, before the patch hears it: a note
    /// stays as it was, held, for so long after its key comes up, so that a new chord played soon
    /// after can take it up, as smart poly glide is to. It stands between the keys and the patch,
    /// whatever the patch is, mono or poly. A key pressed again while its release is held back
    /// has the release at once, before it is pressed.
    pub fn release_hold(&self) -> f64 {
        self.voice_settings().release_hold()
    }

    /// Sets how long a key's release is held back; below nothing, or not a number, is refused.
    pub fn set_release_hold(&mut self, seconds: f64) -> Result<(), EditError> {
        self.change_voices(|voices| voices.set_release_hold_ms(seconds * 1000.0))
    }

    /// What becomes of the notes before when a note begins: ring out through their release, or
    /// fade out in the fade time. A patch that has not said takes what its polyphony suits
    /// ([`OldNotes::for_polyphony`]).
    pub fn old_notes(&self) -> OldNotes {
        self.voice_settings().old_notes()
    }

    /// What the patch has said of its old notes, or none where it follows its polyphony.
    pub fn old_notes_chosen(&self) -> Option<OldNotes> {
        self.voice_settings().old_notes
    }

    pub fn set_old_notes(&mut self, old_notes: Option<OldNotes>) {
        self.change_voices(|voices| {
            voices.old_notes = old_notes;
            Ok(())
        })
        .expect("any old notes may be chosen");
    }

    /// The voices beyond the patch's own, 1 to [`MOST_SPARES`](crate::module::MOST_SPARES): notes let go ring out in them and
    /// taken notes fade out in them. With more ringing out than there are, the oldest fades.
    pub fn spares(&self) -> usize {
        self.voice_settings().spares
    }

    pub fn set_spares(&mut self, spares: usize) -> Result<(), EditError> {
        self.change_voices(|voices| voices.set_spares(spares))
    }

    /// How many voices the engine runs: the patch's and its spares.
    pub fn running_voices(&self) -> usize {
        self.voice_settings().running()
    }

    /// Seconds a note faded out takes, down half a cosine.
    pub fn fade_time(&self) -> f64 {
        self.voice_settings().fade_time()
    }

    /// Sets the fade time; outside 0.1 to 50 ms, or not a number, is refused.
    pub fn set_fade_time(&mut self, seconds: f64) -> Result<(), EditError> {
        self.change_voices(|voices| voices.set_fade_ms(seconds * 1000.0))
    }

    /// Smart poly glide: whether a poly patch's notes take the voices of the chord before and
    /// glide them, by the patch's glide, and how long a chord stays open to notes.
    pub fn poly_glide(&self) -> PolyGlide {
        self.voice_settings().poly_glide()
    }

    /// The semitones the pitch wheel bends every note at its ends, as the note module says; 2
    /// where there is none.
    pub fn bend_range(&self) -> f32 {
        self.modules.values().find_map(|placed| placed.spec.bend_range()).unwrap_or(2.0)
    }

    /// Where the mod wheel is until it is moved, as the note module says; 0 where there is none.
    pub fn wheel_start(&self) -> f32 {
        self.modules.values().find_map(|placed| placed.spec.wheel_start()).unwrap_or(0.0)
    }

    /// Where the notes' random values begin, as the note module says; seed 0 where there is none.
    pub fn note_seed(&self) -> crate::module::NoteSeed {
        self.modules.values().find_map(|placed| placed.spec.note_seed()).unwrap_or(crate::module::NoteSeed::Fixed(0))
    }

    /// Sets smart poly glide; a window below nothing, or not a number, is refused.
    pub fn set_poly_glide(&mut self, poly_glide: PolyGlide) -> Result<(), EditError> {
        self.change_voices(|voices| {
            voices.set_window_ms(poly_glide.window * 1000.0)?;
            voices.smart_glide = poly_glide.mode;
            Ok(())
        })
    }

    pub fn module(&self, id: ModuleId) -> Option<&dyn ModuleSpec> {
        self.modules.get(&id).map(|placed| &*placed.spec)
    }

    /// What the patch says the module is.
    /// A module's spec, shared: for putting the same module in another patch.
    pub fn spec(&self, id: ModuleId) -> Option<Arc<dyn ModuleSpec>> {
        self.modules.get(&id).map(|placed| placed.spec.clone())
    }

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
    /// one another in a ring are global. A module within a flow for all voices is global, and
    /// neither starts per voice nor is made so.
    pub fn per_voice(&self) -> BTreeSet<ModuleId> {
        self.voice_groups().into_keys().collect()
    }

    /// The sources of notes whose notes something is copied for, in the order they were added.
    pub fn note_sources(&self) -> Vec<ModuleId> {
        let mut sources: Vec<ModuleId> = self
            .voice_groups()
            .into_values()
            .filter_map(|copies| match copies {
                Copies::Notes(source) => Some(source),
                Copies::Voices(_) => None,
            })
            .collect();
        sources.sort_unstable();
        sources.dedup();
        sources
    }

    /// The modules that are copied, each with whose copies it has: a group's voices, or a source's
    /// notes (docs/ideas.md, sections 2.3 and 2.6). The voices are settled first, as
    /// [`Document::per_voice`] says, a follower made per voice only by a module per voice of its
    /// own group: what comes from another group's voices arrives summed, as at a global module.
    /// Then the notes: a source of notes, MIDI notes, is copied for its own, and a follower not
    /// made per voice is copied for a source's notes where a module copied for them feeds it.
    pub fn voice_groups(&self) -> BTreeMap<ModuleId, Copies> {
        // Everything within a flow for all voices is global, whatever it says itself.
        let for_all_voices: BTreeSet<ModuleId> =
            self.modules.keys().copied().filter(|&id| self.for_all_voices(id)).collect();
        let group: BTreeMap<ModuleId, Option<ModuleId>> =
            self.modules.keys().map(|&id| (id, self.group_of(id))).collect();
        // A signal for every copy goes along a connection from a module that is copied, unless it
        // is where the voices are summed or the whole half of a module of two halves.
        let gives_copies = |connection: &Connection| {
            let from = &self.modules[&connection.from.module];
            !from.spec.sums_voices()
                && from.spec.outputs().get(connection.from.port).is_none_or(|output| output.half == Half::Voice)
        };
        let mut copied: BTreeMap<ModuleId, Copies> = self
            .modules
            .iter()
            .filter(|(id, _)| !for_all_voices.contains(id))
            .filter_map(|(&id, placed)| match placed.voicing {
                Voicing::PerVoice => Some((id, Copies::Voices(group[&id]))),
                // A source among the first so many; past them, it plays as a global module.
                Voicing::PerInputNote
                    if self.modules.range(..id).filter(|(_, other)| other.voicing == Voicing::PerInputNote).count()
                        < crate::module::MOST_NOTE_SOURCES =>
                {
                    Some((id, Copies::Notes(id)))
                }
                _ => None,
            })
            .collect();
        let follows = |id: &ModuleId, copied: &BTreeMap<ModuleId, Copies>| {
            self.modules[id].voicing == Voicing::Follow && !copied.contains_key(id) && !for_all_voices.contains(id)
        };
        // A warper is played by connections to what it governs ([`Document::with_metas`]), so a
        // module that follows follows it as it would them.
        let carrying: Vec<Connection> = self
            .connections
            .values()
            .copied()
            .chain(self.governings.values().filter(|governing| !self.governed_inputs(governing).is_empty()).map(
                |governing| Connection {
                    from: governing.from.port(0),
                    to: governing.to.port(0),
                    side: Side::Both,
                    delayed: governing.delayed,
                    combines: Combines::Multiplies,
                },
            ))
            .collect();
        // A chain of partials is one module played per voice where any member is
        // (`Document::with_partials`), so a join of partials within a group carries the voices
        // either way, whatever a member says of itself: a spectral echo told to play for all
        // voices after a per-voice source is per voice with it, and so is the render after it,
        // which had been settled for all voices and so added once past the voice sum's
        // amplitude, louder by as much as that took away (Rory, 10 November 2026).
        let partials_join = |connection: &Connection| {
            !connection.delayed
                && crate::partials::gives(&*self.modules[&connection.from.module].spec, connection.from.port)
                && group[&connection.from.module] == group[&connection.to.module]
        };
        loop {
            let mut joining: Vec<ModuleId> = carrying
                .iter()
                .filter(|connection| {
                    follows(&connection.to.module, &copied)
                        && copied.get(&connection.from.module) == Some(&Copies::Voices(group[&connection.to.module]))
                        && gives_copies(connection)
                })
                .map(|connection| connection.to.module)
                .collect();
            for connection in self.connections.values().filter(|connection| partials_join(connection)) {
                for (from, to) in
                    [(connection.from.module, connection.to.module), (connection.to.module, connection.from.module)]
                {
                    if copied.get(&from) == Some(&Copies::Voices(group[&to]))
                        && !copied.contains_key(&to)
                        && !for_all_voices.contains(&to)
                        && !joining.contains(&to)
                    {
                        joining.push(to);
                    }
                }
            }
            if joining.is_empty() {
                break;
            }
            for id in joining {
                copied.insert(id, Copies::Voices(group[&id]));
            }
        }
        // The notes, each source's, for what the voices have not taken.
        loop {
            let joining: Vec<(ModuleId, Copies)> = carrying
                .iter()
                .filter(|connection| follows(&connection.to.module, &copied) && gives_copies(connection))
                .filter_map(|connection| match copied.get(&connection.from.module) {
                    Some(&notes @ Copies::Notes(_)) => Some((connection.to.module, notes)),
                    _ => None,
                })
                .collect();
            if joining.is_empty() {
                return copied;
            }
            for (id, notes) in joining {
                copied.entry(id).or_insert(notes);
            }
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
        self.connections.iter().map(|(&id, &connection)| (id, connection))
    }

    /// The connections as they are played, which is as they are made but for mutes, solos, and
    /// bypasses. The second of each is the connection it was played onward through, where it was
    /// played past a bypassed module.
    ///
    /// Sound that is one signal and not a signal for each voice, from a module that plays for
    /// all voices, from the whole half of a module of two halves, or from another sum, connected
    /// to the sound of the summed voices ([`Document::played_as_one`]), is not handed to every
    /// voice to be summed again, which made it as many times louder as there were voices and
    /// stepped it down as they ended (Rory, 4 October 2026: the voice sum's job is not to
    /// multiply). It is played into the sum once, through the sum's amplitude and dB as the
    /// newest voice has them, and out wherever the sum's own sound goes (Rory, 27 November 2026:
    /// "it should still 'go through' the voice sum (the amplitude and db values, if they are
    /// there), it just shouldn't get any louder if it's already one thing"); the planner and the
    /// reference scheduler give the sum a body for it (engine/src/modules/core/voice_sum.rs).
    /// Until then it was played past the sum altogether, to everything the sum fed, and a patch
    /// saved so is loaded so ([`Document::keep_past_the_sums`]).
    ///
    /// A connection the player's mutes and solos silence ([`crate::silence`]) is not played, nor
    /// one played onward through one.
    ///
    /// A bypassed module is gone from what is played: nothing it gives is played, and a
    /// connection into its first sound input is played instead to wherever its first sound
    /// output went, onward past every bypassed module in a row, delayed if any connection on the
    /// way is, and taken up as the last is. It still runs, hearing its inputs' rests, as a muted
    /// module does.
    pub fn connections_played(&self) -> Vec<(ConnectionId, Option<ConnectionId>, Connection)> {
        let played = self.connections_played_through();
        if !self.modules.keys().any(|&id| self.bypassed(id)) {
            return played;
        }
        let silent = crate::silence::silenced(self).connections;
        let mut joined = Vec::new();
        for (id, onward, connection) in played {
            if self.bypassed(connection.from.module) {
                continue;
            }
            self.past_bypasses(id, onward, connection, &silent, &mut Vec::new(), &mut joined);
        }
        joined
    }

    /// A connection as played past any bypassed module it goes into: itself where it goes into
    /// none, otherwise one to each place the bypassed module's sound went, and onward.
    fn past_bypasses(
        &self,
        id: ConnectionId,
        onward: Option<ConnectionId>,
        connection: Connection,
        silent: &std::collections::BTreeSet<ConnectionId>,
        passed: &mut Vec<ModuleId>,
        joined: &mut Vec<(ConnectionId, Option<ConnectionId>, Connection)>,
    ) {
        let to = connection.to.module;
        let through = self.bypassed(to).then(|| bypass_ports(&*self.modules[&to].spec)).flatten();
        let Some((_, output)) = through.filter(|&(input, _)| input == connection.to.port) else {
            joined.push((id, onward, connection));
            return;
        };
        // A ring of bypassed modules goes nowhere.
        if passed.contains(&to) {
            return;
        }
        passed.push(to);
        for (&next_id, &next) in &self.connections {
            if next.from.module == to && next.from.port == output && !silent.contains(&next_id) {
                let past = Connection {
                    from: connection.from,
                    to: next.to,
                    side: next.side,
                    delayed: connection.delayed || next.delayed,
                    combines: next.combines,
                };
                self.past_bypasses(id, Some(next_id), past, silent, passed, joined);
            }
        }
        passed.pop();
    }

    /// [`Document::connections_played`] before bypasses.
    fn connections_played_through(&self) -> Vec<(ConnectionId, Option<ConnectionId>, Connection)> {
        let silent = crate::silence::silenced(self).connections;
        self.connections
            .iter()
            .filter(|(id, _)| !silent.contains(id))
            .map(|(&id, &connection)| (id, None, connection))
            .collect()
    }

    /// For each connection as played, whether it brings sound that is already one signal into the
    /// sound of the summed voices: from a module that plays for all voices, from the whole half
    /// of a module of two halves, or from another sum. Such sound goes through the sum's gain
    /// once, as the newest voice has it, and not through every voice's.
    pub fn played_as_one(&self, played: &[(ConnectionId, Option<ConnectionId>, Connection)]) -> Vec<bool> {
        let per_voice = self.per_voice();
        played
            .iter()
            .map(|(_, _, connection)| {
                let (Some(from), Some(to)) =
                    (self.modules.get(&connection.from.module), self.modules.get(&connection.to.module))
                else {
                    return false;
                };
                let already_summed = !per_voice.contains(&connection.from.module)
                    || from.spec.sums_voices()
                    || from.spec.outputs().get(connection.from.port).is_some_and(|output| output.half == Half::Whole);
                let into_sound = to.spec.inputs().get(connection.to.port).is_some_and(|input| input.audio);
                already_summed && into_sound && to.spec.sums_voices()
            })
            .collect()
    }

    /// Makes of the patch what a patch saved before 27 November 2026 played: each connection
    /// that brings one signal into the sound of the summed voices was then played past the sum
    /// altogether, to everything the sum fed, untouched by its amplitude and dB, and is here
    /// made into just those connections, each as the sum's own there adds or multiplies, on its
    /// side, and delayed if either was. So a patch saved then sounds as it did, and says in its
    /// tree what it does. One that fed nothing, the sum feeding nothing, is left as it is.
    pub fn keep_past_the_sums(&mut self) {
        let all: Vec<(ConnectionId, Option<ConnectionId>, Connection)> =
            self.connections.iter().map(|(&id, &connection)| (id, None, connection)).collect();
        let as_one = self.played_as_one(&all);
        for ((id, _, connection), _) in all.iter().zip(&as_one).filter(|&(_, &as_one)| as_one) {
            let onward: Vec<Connection> = self
                .connections
                .values()
                .filter(|onward| onward.from.module == connection.to.module)
                .copied()
                .collect();
            if onward.is_empty() {
                continue;
            }
            self.connections.remove(id);
            for onward in onward {
                let already =
                    self.connections.values().any(|other| other.from == connection.from && other.to == onward.to);
                if already {
                    continue;
                }
                let made = ConnectionId(self.next_connection);
                self.next_connection += 1;
                self.connections.insert(
                    made,
                    Connection {
                        from: connection.from,
                        to: onward.to,
                        side: onward.side,
                        delayed: connection.delayed || onward.delayed,
                        combines: onward.combines,
                    },
                );
            }
        }
    }

    /// Adds a module, named by its kind and the first number no module of that name has: "VA1",
    /// "VA2"; or, for one of the kinds every patch has one of, by its kind alone.
    pub fn add(&mut self, spec: impl ModuleSpec + 'static) -> ModuleId {
        // A core module has its plain name, unless a second is added, as tests do; names are
        // never shared.
        let name = if spec.is_core() && !self.modules.values().any(|placed| placed.name == spec.short_name()) {
            spec.short_name().to_string()
        } else {
            self.first_free_name(spec.short_name())
        };
        self.add_named(Arc::new(spec), name)
    }

    /// Adds a module, already shared, with a name of the caller's, which is taken as it is.
    pub fn add_named(&mut self, spec: Arc<dyn ModuleSpec>, name: String) -> ModuleId {
        let id = ModuleId(self.next_module);
        self.next_module += 1;
        let voicing = spec.voicing();
        let placed = Placed {
            spec,
            voicing,
            name,
            generation: 0,
            muted: false,
            soloed: false,
            bypassed: false,
            synced: false,
            stack: 1,
            flow: None,
            pins: BTreeMap::new(),
            mixing: false,
        };
        self.modules.insert(id, placed);
        id
    }

    /// `stem` and the first number from 1 that no module's name has after it.
    pub fn first_free_name(&self, stem: &str) -> String {
        (1..)
            .map(|number| format!("{stem}{number}"))
            .find(|name| !self.modules.values().any(|placed| &placed.name == name))
            .expect("some number is free")
    }

    /// What the player calls a module.
    pub fn name(&self, id: ModuleId) -> Option<&str> {
        self.modules.get(&id).map(|placed| placed.name.as_str())
    }

    /// Renames a module. The name must have something in it besides spaces, and no other module
    /// may have it.
    pub fn rename(&mut self, id: ModuleId, name: &str) -> Result<(), EditError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(EditError::NoName);
        }
        if self.modules.iter().any(|(&other, placed)| other != id && placed.name == name) {
            return Err(EditError::NameTaken);
        }
        let placed = self.modules.get_mut(&id).ok_or(EditError::NoSuchModule)?;
        placed.name = name.to_string();
        Ok(())
    }

    /// Counts the times a module's spec has been replaced.
    pub fn generation(&self, id: ModuleId) -> Option<u32> {
        self.modules.get(&id).map(|placed| placed.generation)
    }

    /// Whether the player has muted a module: what it gives is heard nowhere.
    pub fn muted(&self, id: ModuleId) -> bool {
        self.modules.get(&id).is_some_and(|placed| placed.muted)
    }

    /// Whether the player has soloed a module: what would be heard beside it is silenced.
    pub fn soloed(&self, id: ModuleId) -> bool {
        self.modules.get(&id).is_some_and(|placed| placed.soloed)
    }

    pub fn set_muted(&mut self, id: ModuleId, muted: bool) -> Result<(), EditError> {
        self.modules.get_mut(&id).ok_or(EditError::NoSuchModule)?.muted = muted;
        Ok(())
    }

    pub fn set_soloed(&mut self, id: ModuleId, soloed: bool) -> Result<(), EditError> {
        self.modules.get_mut(&id).ok_or(EditError::NoSuchModule)?.soloed = soloed;
        Ok(())
    }

    /// Whether the player has bypassed a module: its sound goes past it.
    pub fn bypassed(&self, id: ModuleId) -> bool {
        self.modules.get(&id).is_some_and(|placed| placed.bypassed && bypass_ports(&*placed.spec).is_some())
    }

    /// Bypasses a module, or puts it back; refused for a core module and for one without both
    /// a sound input and a sound output.
    pub fn set_bypassed(&mut self, id: ModuleId, bypassed: bool) -> Result<(), EditError> {
        let placed = self.modules.get_mut(&id).ok_or(EditError::NoSuchModule)?;
        if bypassed && (placed.spec.is_core() || bypass_ports(&*placed.spec).is_none()) {
            return Err(EditError::CannotBypass);
        }
        placed.bypassed = bypassed;
        Ok(())
    }

    /// Puts back every bypassed module; how many were bypassed.
    pub fn clear_bypasses(&mut self) -> usize {
        let mut count = 0;
        for placed in self.modules.values_mut() {
            count += usize::from(placed.bypassed);
            placed.bypassed = false;
        }
        count
    }

    /// Whether a module follows the host's tempo; nothing for one that has no input that is a
    /// time, and so does not offer [`TEMPO_SYNC`].
    pub fn tempo_synced(&self, id: ModuleId) -> Option<bool> {
        let placed = self.modules.get(&id)?;
        offers_tempo_sync(&*placed.spec).then_some(placed.synced)
    }

    /// Makes a module follow the host's tempo, or not; refused for one that has no input that
    /// is a time.
    pub fn set_tempo_synced(&mut self, id: ModuleId, synced: bool) -> Result<(), EditError> {
        let placed = self.modules.get_mut(&id).ok_or(EditError::NoSuchModule)?;
        if !offers_tempo_sync(&*placed.spec) {
            return Err(EditError::NoSuchSetting);
        }
        placed.synced = synced;
        Ok(())
    }

    /// How many of a module are played in a row, each hearing the one before at its first input
    /// for sound (engine/src/stacked.rs): 1 for a module alone, and for one that cannot be
    /// stacked.
    pub fn stacked(&self, id: ModuleId) -> usize {
        match self.modules.get(&id) {
            Some(placed) if placed.stack > 1 && crate::stacked::stack_ports(&*placed.spec).is_some() => placed.stack,
            _ => 1,
        }
    }

    /// Stacks a module so many times, from 1, the module alone, to
    /// [`MOST_STACKED`](crate::stacked::MOST_STACKED); refused for one that does not work on
    /// sound. A count changed builds the module anew, so what it held while playing is lost.
    pub fn set_stacked(&mut self, id: ModuleId, count: usize) -> Result<(), EditError> {
        let placed = self.modules.get_mut(&id).ok_or(EditError::NoSuchModule)?;
        if crate::stacked::stack_ports(&*placed.spec).is_none() {
            return Err(EditError::NoSuchSetting);
        }
        if !(1..=crate::stacked::MOST_STACKED).contains(&count) {
            return Err(EditError::OutOfRange);
        }
        if placed.stack != count {
            placed.stack = count;
            placed.generation = placed.generation.wrapping_add(1);
        }
        Ok(())
    }

    /// A module's settings as the player meets them: its spec's, then [`TEMPO_SYNC`] and
    /// [`AUTOSTACK`] where it offers them.
    pub fn settings(&self, id: ModuleId) -> Vec<Setting> {
        let Some(placed) = self.modules.get(&id) else {
            return Vec::new();
        };
        let mut settings = placed.spec.settings();
        if offers_tempo_sync(&*placed.spec) {
            settings.push(Setting { name: TEMPO_SYNC, value: SettingValue::Switch(placed.synced), category: "" });
        }
        if crate::stacked::stack_ports(&*placed.spec).is_some() {
            let value =
                SettingValue::Whole { value: placed.stack as i64, least: 1, most: crate::stacked::MOST_STACKED as i64 };
            settings.push(Setting { name: AUTOSTACK, value, category: "" });
        }
        settings
    }

    /// Whether a module, or one of its inputs or settings, is pinned against Randomize: as the
    /// player set it, or else as [`rolling::pinned_by_default`](crate::rolling::pinned_by_default)
    /// says. A part the module does not have is not pinned.
    pub fn pinned(&self, id: ModuleId, part: &PinPart) -> bool {
        let Some(placed) = self.modules.get(&id) else {
            return false;
        };
        placed.pins.get(part).copied().unwrap_or_else(|| crate::rolling::pinned_by_default(&*placed.spec, part))
    }

    /// Pins a module, or one of its inputs or settings by name, or unpins it.
    pub fn set_pinned(&mut self, id: ModuleId, part: PinPart, pinned: bool) -> Result<(), EditError> {
        let has = match &part {
            PinPart::Module => self.modules.contains_key(&id),
            PinPart::Input(name) => self.module(id).is_some_and(|spec| spec.inputs().iter().any(|i| i.name == name)),
            PinPart::Setting(name) => self.settings(id).iter().any(|s| s.name == name),
        };
        if !has {
            return Err(if self.modules.contains_key(&id) { EditError::NoSuchPort } else { EditError::NoSuchModule });
        }
        let placed = self.modules.get_mut(&id).expect("looked for above");
        // Only a pin unlike the default is kept, so that a default changed reaches old patches.
        if pinned == crate::rolling::pinned_by_default(&*placed.spec, &part) {
            placed.pins.remove(&part);
        } else {
            placed.pins.insert(part, pinned);
        }
        Ok(())
    }

    /// The pins the player has set on a module that differ from its defaults, for saving.
    pub fn pins_set(&self, id: ModuleId) -> Vec<(PinPart, bool)> {
        self.modules
            .get(&id)
            .map(|placed| placed.pins.iter().map(|(part, &pinned)| (part.clone(), pinned)).collect())
            .unwrap_or_default()
    }

    /// The flow that holds a module, or none for one of the patch itself.
    pub fn flow(&self, id: ModuleId) -> Option<ModuleId> {
        self.modules.get(&id).and_then(|placed| placed.flow)
    }

    /// Whether a module is a flow, which holds others.
    pub fn is_flow(&self, id: ModuleId) -> bool {
        self.modules.get(&id).is_some_and(|placed| placed.spec.name() == "flow")
    }

    /// Puts a module into a flow, or out of every flow into the patch itself. Refused where the
    /// flow is not one, or is the module or held by it, which would make a flow hold itself.
    pub fn set_flow(&mut self, id: ModuleId, flow: Option<ModuleId>) -> Result<(), EditError> {
        if !self.modules.contains_key(&id) {
            return Err(EditError::NoSuchModule);
        }
        if let Some(flow) = flow {
            if !self.is_flow(flow) {
                return Err(EditError::NotAFlow);
            }
            // The modules every patch has stay the patch's; only a note goes within a flow, as
            // a group's (docs/ideas.md, section 2.6).
            let spec = &self.modules[&id].spec;
            if spec.is_core() && spec.voice_settings().is_none() {
                return Err(EditError::Core);
            }
            if self.flows_around(flow).contains(&id) || flow == id {
                return Err(EditError::FlowInItself);
            }
            let for_all_voices =
                std::iter::once(flow).chain(self.flows_around(flow)).any(|each| self.plays_for_all_voices(each));
            if for_all_voices && (self.module(id).is_some_and(fixed_per_voice) || self.holds_fixed_per_voice(id)) {
                return Err(EditError::PerVoiceInFlowForAllVoices);
            }
        }
        self.modules.get_mut(&id).expect("looked for above").flow = flow;
        Ok(())
    }

    /// Whether a module is one every patch has, the patch's own and outside every flow: its
    /// note, voice sum, or output. A note within a flow is a group's (docs/ideas.md, section
    /// 2.6), and is not.
    /// Which inputs of a module hear note numbers, a bit for each from the first
    /// (`Numbering::numbers`): each reached by one connection alone, from an output that gives
    /// them, adding to a rest of 0 or multiplying one of 1, both ends copied for one source's
    /// notes, so that each copy hears its own channel's numbers and not their sum
    /// (docs/ideas.md, section 2.2). `copies` is [`Document::voice_groups`].
    pub fn numbered_inputs(&self, id: ModuleId, copies: &BTreeMap<ModuleId, Copies>) -> u64 {
        let Some(&Copies::Notes(source)) = copies.get(&id) else { return 0 };
        let mut numbered = 0;
        let mut reached = 0u64;
        for connection in self.connections.values().filter(|connection| connection.to.module == id) {
            let port = connection.to.port;
            if port >= 64 {
                continue;
            }
            // Added to a rest of 0, or multiplying a rest of 1, the number arrives as it was.
            let rest = self.rest(id.port(port)).unwrap_or(f32::NAN);
            let unchanged = match connection.combines {
                crate::module::Combines::Adds => rest == 0.0,
                crate::module::Combines::Multiplies => rest == 1.0,
            };
            let gives = unchanged
                && copies.get(&connection.from.module) == Some(&Copies::Notes(source))
                && self
                    .module(connection.from.module)
                    .and_then(|spec| spec.outputs().get(connection.from.port).map(|output| output.numbers))
                    .unwrap_or(false);
            if reached & (1 << port) != 0 {
                numbered &= !(1u64 << port);
            } else if gives {
                numbered |= 1 << port;
            }
            reached |= 1 << port;
        }
        numbered
    }

    pub fn is_core(&self, id: ModuleId) -> bool {
        self.modules.get(&id).is_some_and(|placed| placed.spec.is_core() && placed.flow.is_none())
    }

    /// Whether a module is a flow set to play everything within it for all voices.
    fn plays_for_all_voices(&self, flow: ModuleId) -> bool {
        self.module(flow).is_some_and(|spec| spec.plays_within_for_all_voices())
    }

    /// Whether a module is within a flow for all voices, which makes it global whatever its own
    /// voicing says; the voicing is kept for when the flow is no longer for all voices.
    pub fn for_all_voices(&self, id: ModuleId) -> bool {
        self.flows_around(id).into_iter().any(|flow| self.plays_for_all_voices(flow))
    }

    /// Whether anything within a flow is per voice by its nature; false for a module that is
    /// not a flow, which holds nothing.
    fn holds_fixed_per_voice(&self, flow: ModuleId) -> bool {
        self.is_flow(flow) && self.within(flow).into_iter().any(|id| self.module(id).is_some_and(fixed_per_voice))
    }

    /// The flows a module is within, the nearest first.
    pub fn flows_around(&self, id: ModuleId) -> Vec<ModuleId> {
        let mut around = Vec::new();
        let mut at = self.flow(id);
        while let Some(flow) = at {
            if around.contains(&flow) {
                break;
            }
            around.push(flow);
            at = self.flow(flow);
        }
        around
    }

    /// How many times the host's rate a module is built and run at (docs/engine/flows.md, section
    /// 10): the oversampling of the nearest flow around it that says one, or 1. The note, the
    /// voice sum, the output, flows themselves, and sources of notes, whose channels are counted
    /// by notes and not by samples, are always at the host's rate, as is a crossing between rates.
    pub fn zone_factor(&self, id: ModuleId) -> usize {
        let Some(spec) = self.module(id) else { return 1 };
        if !Self::may_change_rate(spec) {
            return 1;
        }
        let by_flow = self
            .flows_around(id)
            .into_iter()
            .find_map(|flow| self.module(flow).and_then(|spec| spec.oversamples_within()))
            .map_or(1, |factor| factor.times());
        // An oversampler that governs it (docs/engine/metamodules.md, section 5): the higher.
        self.governings
            .values()
            .filter(|governing| governing.to == id)
            .filter_map(|governing| match self.module(governing.from)?.governs()? {
                Governs::Faster(factor) => Some(factor.times()),
                _ => None,
            })
            .fold(by_flow, usize::max)
    }

    /// Whether a module of `spec` may be built and run at another rate than the host's: not one
    /// every patch has, a flow, a metamodule, a crossing between rates, a source of notes, nor
    /// one that hears or gives partials.
    pub fn may_change_rate(spec: &dyn ModuleSpec) -> bool {
        !(spec.is_core()
            || spec.name() == "flow"
            || spec.governs().is_some()
            || spec.name() == crate::zones::CROSSING
            || spec.note_channels().is_some()
            || spec.plays_keys()
            || crate::partials::carries(spec)
            || spec.name() == crate::partials::CHAIN)
    }

    /// The patch as the planner and the reference play it, where an autostack metamodule applies
    /// to anything (engine/src/grouped.rs); nothing where none does. Each module stacked is so
    /// many modules: itself, the first copy, and each other copy a hidden module named by its
    /// number with the copy's above it, with its rests, its flags, and what else governs it, so
    /// that a copy's minimixer is played as the module's is and an undersampler on the module is
    /// on every copy. A modulation that hears a module of a stack and moves only modules of that
    /// stack is copied with them.
    ///
    /// Each connection played to or from a copied module is made again, the first by its own
    /// number and the others by it with the copy's above:
    ///
    /// * **Within a stack,** copy to copy.
    /// * **A row:** in a row, each module with a first input and a first output for sound; in
    ///   turn, each run of modules joined first sound output to first sound input, by a
    ///   connection that is played and not delayed, with the same voices and in the same flow.
    ///   A hidden connection joins each copy's last module to the next copy's first, and a
    ///   row's first input for sound hears what is not of the row at its first copy alone.
    /// * **From outside,** to every copy alike.
    /// * **To outside,** and from a module of the stack to a row's first input for sound: a
    ///   row's last copy; of any other module, sound side by side is the copies added or their
    ///   mean, as the mode is, and anything else what the autostack's "outside hears" says, the
    ///   first copy, the copies added, or their mean. Added or their mean, the copies go into a
    ///   hidden module ([`Sum`](crate::grouped::Sum)) that the connection is made from.
    /// * **From a function of the autostack** to a module it stacks: from an output of the
    ///   autostack as played ([`Factors`](crate::grouped::Factors)) that gives the function's
    ///   value at that copy and at the module's place in its run.
    ///
    /// A connection out of a stack that would close a loop the patch has not, a row's last copy
    /// heard by its own first, is delayed. The autostacks' governings are gone from what is
    /// given. Not stacked: a module bypassed, and one the first autostack that applies to it
    /// leaves at one copy.
    pub fn with_stacks(&self) -> Option<Document> {
        use crate::grouped::{Factors, Mode, Outward, SUM, Sum, main_ports, may_stack};
        // For each module stacked, the autostack that stacks it: the first made that applies.
        let mut owner: BTreeMap<ModuleId, ModuleId> = BTreeMap::new();
        for governing in self.governings.values() {
            let (Some(from), Some(to)) = (self.modules.get(&governing.from), self.modules.get(&governing.to)) else {
                continue;
            };
            if from.spec.as_stacker().is_some_and(|stacker| stacker.count > 1)
                && may_stack(&*to.spec)
                && !self.bypassed(governing.to)
            {
                owner.entry(governing.to).or_insert(governing.from);
            }
        }
        if owner.is_empty() {
            return None;
        }
        let stacker = |stack: ModuleId| self.modules[&stack].spec.as_stacker().expect("found as one above");
        let played = self.connections_played();
        let settled = self.voice_groups();
        let governed: BTreeSet<ModuleId> = owner.keys().copied().collect();
        // The modulations copied with a stack: each whose every connection out goes to a module
        // of the one stack, another such modulation among them, and that hears a module of it,
        // straight or through another.
        let modulations: Vec<ModuleId> =
            self.modules.iter().filter(|(_, placed)| placed.spec.is_modulation()).map(|(&id, _)| id).collect();
        loop {
            let mut grew = false;
            for &id in &modulations {
                if owner.contains_key(&id) {
                    continue;
                }
                let mut stacks = played
                    .iter()
                    .filter(|(_, _, c)| c.from.module == id)
                    .map(|(_, _, c)| owner.get(&c.to.module).copied());
                let Some(Some(first)) = stacks.next() else { continue };
                if stacks.all(|stack| stack == Some(first)) {
                    owner.insert(id, first);
                    grew = true;
                }
            }
            if !grew {
                break;
            }
        }
        let mut hearing = governed.clone();
        loop {
            let before = hearing.len();
            for (_, _, c) in &played {
                let stack = owner.get(&c.to.module);
                if stack.is_some() && stack == owner.get(&c.from.module) && hearing.contains(&c.from.module) {
                    hearing.insert(c.to.module);
                }
            }
            if hearing.len() == before {
                break;
            }
        }
        owner.retain(|id, _| hearing.contains(id));
        let count_of = |id: ModuleId| stacker(owner[&id]).count;

        // The runs: modules stacked together, joined first sound output to first sound input.
        let ports: BTreeMap<ModuleId, (Option<usize>, Option<usize>)> =
            governed.iter().map(|&id| (id, main_ports(&*self.modules[&id].spec))).collect();
        let joins = |c: &Connection| {
            governed.contains(&c.from.module)
                && governed.contains(&c.to.module)
                && owner[&c.from.module] == owner[&c.to.module]
                && c.from.module != c.to.module
                && !c.delayed
                && ports[&c.from.module].1 == Some(c.from.port)
                && ports[&c.to.module].0 == Some(c.to.port)
                && settled.get(&c.from.module) == settled.get(&c.to.module)
                && self.modules[&c.from.module].flow == self.modules[&c.to.module].flow
        };
        let mut next: BTreeMap<ModuleId, ModuleId> = BTreeMap::new();
        let mut joined: BTreeSet<ModuleId> = BTreeSet::new();
        for (_, _, c) in &played {
            if joins(c) && !next.contains_key(&c.from.module) && !joined.contains(&c.to.module) {
                next.insert(c.from.module, c.to.module);
                joined.insert(c.to.module);
            }
        }
        // Each module's place in its run, which a function's `m` is; and the row it is in, by
        // the row's first and last modules.
        let mut place: BTreeMap<ModuleId, usize> = BTreeMap::new();
        let mut row: BTreeMap<ModuleId, (ModuleId, ModuleId)> = BTreeMap::new();
        for &start in governed.iter().filter(|id| !joined.contains(id)) {
            let mut run = vec![start];
            while let Some(&after) = next.get(run.last().expect("a run has a first")) {
                if run.contains(&after) {
                    break;
                }
                run.push(after);
            }
            for (m, &id) in run.iter().enumerate() {
                place.insert(id, m);
            }
            let whole = |id: ModuleId| ports[&id].0.is_some() && ports[&id].1.is_some();
            match stacker(owner[&start]).mode {
                Mode::Serial => {
                    for &id in run.iter().filter(|&&id| whole(id)) {
                        row.insert(id, (id, id));
                    }
                }
                Mode::Alternating => {
                    let (first, last) = (run[0], run[run.len() - 1]);
                    if ports[&first].0.is_some() && ports[&last].1.is_some() {
                        for &id in &run {
                            row.insert(id, (first, last));
                        }
                    }
                }
                Mode::Parallel | Mode::ParallelMean => {}
            }
        }

        let mut made = self.clone();
        made.connections.retain(|_, c| !owner.contains_key(&c.from.module) && !owner.contains_key(&c.to.module));
        let stacks = |governing: &Governing| {
            matches!(self.modules.get(&governing.from).and_then(|placed| placed.spec.governs()), Some(Governs::Stack))
        };
        made.governings.retain(|_, governing| !stacks(governing));
        for (&id, governing) in self.governings.iter().filter(|(_, governing)| !stacks(governing)) {
            if owner.contains_key(&governing.to) {
                for k in 1..count_of(governing.to) {
                    made.governings.insert(id.copied(k), Governing { to: governing.to.copied(k), ..*governing });
                }
            }
        }
        for &id in owner.keys() {
            let placed = &self.modules[&id];
            let count = count_of(id);
            made.stacks.insert(id, count);
            for k in 1..count {
                made.modules.insert(id.copied(k), placed.clone());
            }
            for port in 0..placed.spec.inputs().len() {
                if let Some(&rest) = self.rests.get(&(id, port)) {
                    for k in 1..count {
                        made.rests.insert((id.copied(k), port), rest);
                    }
                }
            }
        }
        // From each copy's last module of a row to the next copy's first.
        let firsts: BTreeSet<(ModuleId, ModuleId)> = row.values().copied().collect();
        for (first, last) in firsts {
            let (Some(input), Some(output)) = (ports[&first].0, ports[&last].1) else { continue };
            for k in 0..count_of(first) - 1 {
                made.connections.insert(
                    ConnectionId(STACK_LINK | first.0 | (k as u64) << COPY_SHIFT),
                    Connection {
                        from: last.copied(k).port(output),
                        to: first.copied(k + 1).port(input),
                        side: Side::Both,
                        delayed: false,
                        combines: Combines::Adds,
                    },
                );
            }
        }
        // The connections within a stack and into one; those out of one are kept for after.
        let mut factors: BTreeMap<ModuleId, Vec<f32>> = BTreeMap::new();
        let mut outward: Vec<(ConnectionId, Connection)> = Vec::new();
        for (id, _, c) in &played {
            let (from_stack, to_stack) = (owner.get(&c.from.module).copied(), owner.get(&c.to.module).copied());
            if from_stack.is_none() && to_stack.is_none() {
                continue;
            }
            // A function of the autostack that stacks the module.
            if to_stack == Some(c.from.module) {
                let stacking = stacker(c.from.module);
                let Some(function) = stacking.functions.get(c.from.port) else { continue };
                let m = place.get(&c.to.module).copied().unwrap_or(0);
                let values = factors.entry(c.from.module).or_default();
                for k in 0..stacking.count {
                    values.push(function.at(k, m, stacking.count));
                    let port = stacking.functions.len() + values.len() - 1;
                    made.connections.insert(
                        id.copied(k),
                        Connection { from: c.from.module.port(port), to: c.to.module.copied(k).port(c.to.port), ..*c },
                    );
                }
                continue;
            }
            // A row's first input for sound hears what is not of the row at its first copy.
            let entry = row.contains_key(&c.to.module) && ports[&c.to.module].0 == Some(c.to.port);
            let one_row = row.contains_key(&c.from.module) && row.get(&c.from.module) == row.get(&c.to.module);
            if from_stack.is_some() && from_stack == to_stack && (!entry || one_row) {
                for k in 0..count_of(c.to.module) {
                    made.connections.insert(
                        id.copied(k),
                        Connection {
                            from: c.from.module.copied(k).port(c.from.port),
                            to: c.to.module.copied(k).port(c.to.port),
                            ..*c
                        },
                    );
                }
            } else if from_stack.is_some() {
                outward.push((*id, *c));
            } else {
                let copies = if entry { 1 } else { count_of(c.to.module) };
                for k in 0..copies {
                    made.connections
                        .insert(id.copied(k), Connection { to: c.to.module.copied(k).port(c.to.port), ..*c });
                }
            }
        }
        // What reaches what without a delay, so far: a connection out of a stack that would
        // close a loop is delayed, as one made by the player is.
        let mut reaches = made.undelayed();
        for (id, c) in outward {
            let stacking = stacker(owner[&c.from.module]);
            let count = stacking.count;
            let from = if row.contains_key(&c.from.module) {
                c.from.module.copied(count - 1).port(c.from.port)
            } else {
                let to = &self.modules[&c.to.module].spec;
                let sound = !to.is_modulation() && to.inputs().get(c.to.port).is_some_and(|input| input.audio);
                let how = match (sound, stacking.mode) {
                    (true, Mode::Parallel) => Outward::Total,
                    (true, Mode::ParallelMean) => Outward::Mean,
                    _ => stacking.outward,
                };
                if how == Outward::First || c.from.port > COPY_MASK as usize {
                    c.from
                } else {
                    let mean = how == Outward::Mean;
                    let name = c.from.module.0 | STACK_SUM | (c.from.port as u64) << COPY_SHIFT | u64::from(mean) << 38;
                    let sum = ModuleId(name);
                    if !made.modules.contains_key(&sum) {
                        let placed = &self.modules[&c.from.module];
                        let spec = Sum {
                            output: placed.spec.outputs()[c.from.port],
                            scale: if mean { 1.0 / count as f32 } else { 1.0 },
                        };
                        made.modules.insert(
                            sum,
                            Placed {
                                generation: spec.stamp(),
                                spec: Arc::new(spec),
                                voicing: Voicing::Follow,
                                name: format!("{SUM} {}", c.from.module.0),
                                muted: false,
                                soloed: false,
                                bypassed: false,
                                synced: false,
                                stack: 1,
                                flow: placed.flow,
                                pins: BTreeMap::new(),
                                mixing: false,
                            },
                        );
                        for k in 0..count {
                            let copy = c.from.module.copied(k);
                            made.connections.insert(
                                ConnectionId(name | (k as u64) << 42),
                                Connection {
                                    from: copy.port(c.from.port),
                                    to: sum.port(0),
                                    side: Side::Both,
                                    delayed: false,
                                    combines: Combines::Adds,
                                },
                            );
                            reaches.entry(copy).or_default().push(sum);
                        }
                    }
                    sum.port(0)
                }
            };
            let entry = row.contains_key(&c.to.module) && ports[&c.to.module].0 == Some(c.to.port);
            let copies = if entry || !owner.contains_key(&c.to.module) { 1 } else { count_of(c.to.module) };
            for k in 0..copies {
                let to = c.to.module.copied(k).port(c.to.port);
                let delayed = c.delayed || closes(&reaches, from.module, to.module);
                if !delayed {
                    reaches.entry(from.module).or_default().push(to.module);
                }
                made.connections.insert(id.copied(k), Connection { from, to, delayed, ..c });
            }
        }
        // Each autostack that has a function heard, as it is played.
        for (stack, values) in factors {
            let spec = Factors { functions: stacker(stack).functions.len(), values };
            let placed = made.modules.get_mut(&stack).expect("the document's own module");
            placed.generation = (placed.generation ^ spec.stamp()).wrapping_mul(0x0100_0193);
            placed.spec = Arc::new(spec);
        }
        Some(made)
    }

    /// What each module reaches without a delay, by a connection or by governing it.
    fn undelayed(&self) -> BTreeMap<ModuleId, Vec<ModuleId>> {
        let mut reaches: BTreeMap<ModuleId, Vec<ModuleId>> = BTreeMap::new();
        for c in self.connections.values().filter(|c| !c.delayed) {
            reaches.entry(c.from.module).or_default().push(c.to.module);
        }
        for governing in self.governings.values().filter(|governing| !governing.delayed) {
            reaches.entry(governing.from).or_default().push(governing.to);
        }
        reaches
    }

    /// The hidden copies of each module stacked ([`Document::with_stacks`]), each with the
    /// module it is a copy of: where a rest of the module set while playing is sent besides.
    pub fn copies(&self) -> Vec<(ModuleId, ModuleId)> {
        self.stacks.iter().flat_map(|(&id, &count)| (1..count).map(move |k| (id, id.copied(k)))).collect()
    }

    /// Every input played on a chain of partials, and where on the chain.
    pub(crate) fn aliases(&self) -> Vec<((ModuleId, usize), End)> {
        self.aliases.iter().map(|(&at, &to)| (at, to)).collect()
    }

    /// Where an input is played: on the chain of partials that plays its module, where one does,
    /// and otherwise where it is.
    pub fn alias(&self, input: End) -> End {
        self.aliases.get(&(input.module, input.port)).copied().unwrap_or(input)
    }

    /// The patch as the planner and the reference play it, where any module hears or gives
    /// partials (docs/engine/partials.md): every chain of modules joined by partials, as the
    /// connections played join them, made one hidden module ([`crate::partials::Chain`]), its
    /// members in an order in which each follows what feeds it. The chain's inputs and outputs are
    /// its members' that are not partials; each connection to or from a member that is played is
    /// made to or from the chain, keeping its number and its side, delayed where it joins the
    /// chain to itself, at once or by way of others; the members' rests go with their inputs. A chain is per voice where any
    /// member is, and in the group of its first member; a connection of partials between two
    /// groups, or delayed, is not played. It is named by its first member's number with the
    /// second highest bit set, and its generation is worked out from what makes it, so the
    /// planner carries its state from plan to plan while it is unchanged. Nothing where no module
    /// hears or gives partials.
    pub fn with_partials(&self) -> Option<Document> {
        use crate::partials::{Chain, Member};
        let members: Vec<ModuleId> = self
            .modules
            .iter()
            .filter(|(_, placed)| crate::partials::carries(&*placed.spec))
            .map(|(&id, _)| id)
            .collect();
        if members.is_empty() {
            return None;
        }
        let is_member = |id: ModuleId| members.binary_search(&id).is_ok();
        let played = self.connections_played();
        let per_voice = self.per_voice();
        let groups: BTreeMap<ModuleId, Option<ModuleId>> = members.iter().map(|&id| (id, self.group_of(id))).collect();
        // The connections of partials that join two members of one group, undelayed.
        let joins: Vec<Connection> = played
            .iter()
            .map(|(_, _, connection)| *connection)
            .filter(|c| {
                is_member(c.from.module)
                    && is_member(c.to.module)
                    && !c.delayed
                    && crate::partials::gives(&*self.modules[&c.from.module].spec, c.from.port)
                    && groups[&c.from.module] == groups[&c.to.module]
            })
            .collect();
        // Chains: the members joined, found by following joins either way.
        let mut chain_of: BTreeMap<ModuleId, usize> = BTreeMap::new();
        let mut chains: Vec<Vec<ModuleId>> = Vec::new();
        for &start in &members {
            if chain_of.contains_key(&start) {
                continue;
            }
            let index = chains.len();
            let mut found = vec![start];
            chain_of.insert(start, index);
            let mut at = 0;
            while at < found.len() {
                let here = found[at];
                for c in &joins {
                    for (a, b) in [(c.from.module, c.to.module), (c.to.module, c.from.module)] {
                        if a == here && !chain_of.contains_key(&b) {
                            chain_of.insert(b, index);
                            found.push(b);
                        }
                    }
                }
                at += 1;
            }
            found.sort();
            chains.push(found);
        }
        let mut made = self.clone();
        made.connections.retain(|_, c| !is_member(c.from.module) && !is_member(c.to.module));
        for &id in &members {
            made.modules.remove(&id);
        }
        made.rests.retain(|(id, _), _| !is_member(*id));
        let mut placed_chains = Vec::new();
        for found in &chains {
            // In order: each after every member that feeds it, the lowest number first among those
            // free to go.
            let mut order: Vec<ModuleId> = Vec::new();
            while order.len() < found.len() {
                let next = found
                    .iter()
                    .copied()
                    .filter(|id| !order.contains(id))
                    .find(|&id| {
                        joins.iter().all(|c| {
                            c.to.module != id || order.contains(&c.from.module) || !found.contains(&c.from.module)
                        })
                    })
                    .unwrap_or_else(|| *found.iter().find(|id| !order.contains(id)).expect("one left"));
                order.push(next);
            }
            let place = |id: ModuleId| order.iter().position(|&other| other == id);
            let chain_members: Vec<Member> = order
                .iter()
                .map(|&id| {
                    let spec = Arc::clone(&self.modules[&id].spec);
                    let inputs = spec.inputs();
                    let outputs = spec.outputs();
                    let fed_by = (0..inputs.len())
                        .filter(|&port| inputs[port].signal == Signal::Partials)
                        .map(|port| {
                            let mut from: Vec<usize> = joins
                                .iter()
                                .filter(|c| c.to == id.port(port))
                                .filter_map(|c| place(c.from.module))
                                .collect();
                            from.sort_unstable();
                            from
                        })
                        .collect();
                    Member {
                        id,
                        spec,
                        fed_by,
                        own_inputs: (0..inputs.len()).filter(|&p| inputs[p].signal != Signal::Partials).collect(),
                        own_outputs: (0..outputs.len()).filter(|&p| outputs[p].signal != Signal::Partials).collect(),
                        bypassed: self.bypassed(id),
                    }
                })
                .collect();
            let voicing =
                if order.iter().any(|id| per_voice.contains(id)) { Voicing::PerVoice } else { Voicing::Global };
            let chain = Chain::new(chain_members, voicing);
            let hidden = ModuleId(CHAINED | order.iter().min().expect("a chain has a member").0);
            // What makes the chain, as a number: its members and their generations, what feeds
            // what, and its voicing.
            let mut hash: u32 = 0x811C_9DC5;
            let mut mix = |value: u32| {
                for byte in value.to_le_bytes() {
                    hash = (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
                }
            };
            mix(u32::from(voicing == Voicing::PerVoice));
            for member in &chain.members {
                mix(member.id.0 as u32);
                mix((member.id.0 >> 32) as u32);
                mix(self.modules[&member.id].generation);
                mix(u32::from(member.bypassed));
                for fed in &member.fed_by {
                    for &at in fed {
                        mix(at as u32);
                    }
                    mix(u32::MAX);
                }
            }
            for (at, member) in chain.members.iter().enumerate() {
                for &port in &member.own_inputs {
                    let to = hidden.port(chain.input_of(at, port).expect("an input of the chain's"));
                    made.aliases.insert((member.id, port), to);
                    if let Some(&rest) = self.rests.get(&(member.id, port)) {
                        made.rests.insert((to.module, to.port), rest);
                    }
                }
            }
            let first = &self.modules[&order[0]];
            made.modules.insert(
                hidden,
                Placed {
                    spec: Arc::new(chain.clone()),
                    voicing,
                    name: format!("{} {}", crate::partials::CHAIN, hidden.0 & !CHAINED),
                    generation: hash,
                    muted: false,
                    soloed: order.iter().any(|id| self.modules[id].soloed),
                    bypassed: false,
                    synced: order.iter().any(|id| self.modules[id].synced),
                    stack: 1,
                    flow: first.flow,
                    pins: BTreeMap::new(),
                    mixing: false,
                },
            );
            placed_chains.push((hidden, chain));
        }
        // Each connection played to or from a member that is not a join, to or from its chain.
        let end_of = |end: End, output: bool| -> Option<End> {
            let index = *chain_of.get(&end.module)?;
            let (hidden, chain) = &placed_chains[index];
            let member = chain.members.iter().position(|m| m.id == end.module)?;
            let port = if output { chain.output_of(member, end.port)? } else { chain.input_of(member, end.port)? };
            Some(hidden.port(port))
        };
        // Those into a chain last, so that where a path leaves a chain and comes back to it,
        // through other modules or other chains, it is the way back in that is delayed.
        let mut reaches = made.undelayed();
        let (into, others): (Vec<_>, Vec<_>) = played.iter().partition(|(_, _, c)| is_member(c.to.module));
        for (id, _, connection) in others.into_iter().chain(into) {
            let (from_member, to_member) = (is_member(connection.from.module), is_member(connection.to.module));
            if !from_member && !to_member {
                continue;
            }
            if from_member && crate::partials::gives(&*self.modules[&connection.from.module].spec, connection.from.port)
            {
                continue;
            }
            let from = if from_member { end_of(connection.from, true) } else { Some(connection.from) };
            let to = if to_member { end_of(connection.to, false) } else { Some(connection.to) };
            let (Some(from), Some(to)) = (from, to) else { continue };
            let delayed = connection.delayed || (to_member && closes(&reaches, from.module, to.module));
            if !delayed {
                reaches.entry(from.module).or_default().push(to.module);
            }
            made.connections.insert(id, Connection { from, to, delayed, ..connection });
        }
        Some(made)
    }

    /// The patch as the planner and the reference play it, where any module is within an
    /// oversampled flow (docs/engine/flows.md, section 9); nothing where none is. Each
    /// connection between modules at two rates goes through a crossing
    /// ([`crate::zones::Crossing`]) between them: raising or lowering where it joins an output
    /// for sound to an input for sound, holding or taking the last sample otherwise. The
    /// connection keeps its name, its place among the connections, its side, its delay, and what
    /// it does to its input, and now comes from the crossing; the crossing hears the connection's
    /// output, multiplying a rest of 1, by a connection named as the connection with the highest
    /// bit set, as the crossing is named. A crossing is within the flow of the module it goes to,
    /// global where that module is global and following otherwise, so it has its voices where
    /// the connection has them, and is muted and soloed as the module the connection comes from
    /// is, so that silencing plays as it would without it.
    pub fn with_zones(&self) -> Option<Document> {
        let factors: BTreeMap<ModuleId, usize> = self.modules.keys().map(|&id| (id, self.zone_factor(id))).collect();
        if factors.values().all(|&factor| factor == 1) {
            return None;
        }
        let settled = self.voice_groups();
        let mut zoned = self.clone();
        for (&id, connection) in &self.connections {
            let (from, to) = (factors[&connection.from.module], factors[&connection.to.module]);
            if from == to {
                continue;
            }
            let source = &self.modules[&connection.from.module];
            let target = &self.modules[&connection.to.module];
            let (Some(output), Some(input)) = (
                source.spec.outputs().get(connection.from.port).copied(),
                target.spec.inputs().get(connection.to.port).copied(),
            ) else {
                continue;
            };
            use crate::zones::Way;
            let way = match (to > from, output.audio && input.audio) {
                (true, true) => Way::Raise,
                (true, false) => Way::Hold,
                (false, true) => Way::Lower,
                (false, false) => Way::Pick,
            };
            let crossing = crate::zones::Crossing {
                way,
                channels: input.signal.channels(),
                from,
                to,
                output,
                input_audio: input.audio,
            };
            let hidden = ModuleId(HIDDEN | id.0);
            zoned.modules.insert(
                hidden,
                Placed {
                    generation: crossing.generation(),
                    spec: crate::zones::crossing(crossing),
                    voicing: if settled.contains_key(&connection.to.module) {
                        Voicing::Follow
                    } else {
                        Voicing::Global
                    },
                    name: format!("{} {}", crate::zones::CROSSING, id.0),
                    muted: source.muted,
                    soloed: source.soloed,
                    bypassed: false,
                    synced: false,
                    stack: 1,
                    flow: target.flow,
                    pins: BTreeMap::new(),
                    mixing: false,
                },
            );
            zoned.connections.insert(
                ConnectionId(HIDDEN | id.0),
                Connection {
                    from: connection.from,
                    to: hidden.port(0),
                    side: Side::Both,
                    delayed: false,
                    combines: crate::module::Combines::Multiplies,
                },
            );
            zoned.connections.get_mut(&id).expect("the document's own connection").from = hidden.port(0);
        }
        Some(zoned)
    }

    /// The modules a flow holds itself, in the order they were added; none holds the patch's
    /// own.
    pub fn members(&self, flow: ModuleId) -> Vec<ModuleId> {
        self.modules.iter().filter(|(_, placed)| placed.flow == Some(flow)).map(|(&id, _)| id).collect()
    }

    /// Every module within a flow, held by it or by a flow within it, in the order they were
    /// added.
    pub fn within(&self, flow: ModuleId) -> Vec<ModuleId> {
        self.modules.keys().filter(|&&id| self.flows_around(id).contains(&flow)).copied().collect()
    }

    /// The nearest flow that holds both modules, or none where only the patch does: where a
    /// modulation between them belongs.
    pub fn shared_flow(&self, a: ModuleId, b: ModuleId) -> Option<ModuleId> {
        let around_b = self.flows_around(b);
        self.flows_around(a).into_iter().find(|flow| around_b.contains(flow))
    }

    /// Unmutes every module; how many were muted.
    pub fn clear_mutes(&mut self) -> usize {
        let mut count = 0;
        for placed in self.modules.values_mut() {
            count += usize::from(placed.muted);
            placed.muted = false;
        }
        count
    }

    /// Unsolos every module; how many were soloed.
    pub fn clear_solos(&mut self) -> usize {
        let mut count = 0;
        for placed in self.modules.values_mut() {
            count += usize::from(placed.soloed);
            placed.soloed = false;
        }
        count
    }

    /// Replaces a module's spec with another, keeping its name, its connections, and the resting
    /// values the patch sets, port for port by number. It may have more ports or fewer, as a
    /// setting such as a splitter's bands says, but not so few that a connection is left with no
    /// port; the rests of the ports it loses are forgotten. It is built anew: whatever it held
    /// while playing is lost.
    pub fn replace(&mut self, id: ModuleId, spec: Arc<dyn ModuleSpec>) -> Result<(), EditError> {
        if !self.modules.contains_key(&id) {
            return Err(EditError::NoSuchModule);
        }
        // The minimixer's inputs come after the module's own, so they go where the new spec has
        // them, by what they do; the module's own are kept port for port.
        let moves = Self::minimixer_moves(&*self.modules[&id].spec, &*spec);
        let (inputs, outputs) = (spec.own_inputs().len(), spec.outputs().len());
        let mixer = |port: usize| moves.iter().any(|&(from, _)| from == port);
        if self.connections.values().any(|connection| {
            (connection.to.module == id && connection.to.port >= inputs && !mixer(connection.to.port))
                || (connection.from.module == id && connection.from.port >= outputs)
        }) {
            return Err(EditError::DifferentPorts);
        }
        self.rests.retain(|&(module, port), _| module != id || port < inputs || mixer(port));
        self.move_minimixer(id, &moves);
        let follows = spec.modulations_follow_range();
        let keeps_ends = spec.keeps_modulation_ends(&*self.modules[&id].spec);
        let before = self.ranges_of(id);
        if (fixed_per_voice(&*spec) && self.for_all_voices(id))
            || (spec.plays_within_for_all_voices() && self.holds_fixed_per_voice(id))
        {
            return Err(EditError::PerVoiceInFlowForAllVoices);
        }
        let placed = self.modules.get_mut(&id).expect("looked for above");
        if spec.voicing_is_fixed() {
            placed.voicing = spec.voicing();
        }
        placed.spec = spec;
        placed.generation += 1;
        if !keeps_ends {
            self.ranges_moved(id, &before, follows);
        }
        // What is no longer a metamodule governs nothing.
        if self.modules[&id].spec.governs().is_none() {
            self.governings.retain(|_, governing| governing.from != id);
        }
        Ok(())
    }

    /// The lowest and highest of each of a module's outputs as the patch stands, for
    /// [`Document::ranges_moved`] after an edit that may move them.
    /// Its rests are found once for them all: found for each, a kit of many inputs and many
    /// outputs made its inputs once an output at every setting, and took half a second to load.
    fn ranges_of(&self, id: ModuleId) -> Vec<(f32, f32)> {
        let Some(placed) = self.modules.get(&id) else {
            return Vec::new();
        };
        let rests = self.rests_of(id);
        (0..placed.spec.outputs().len()).map(|port| placed.spec.output_range(port, &rests)).collect()
    }

    /// Gives every modulation from `id` whose output's range is no longer `before` the new
    /// ends. With `keeps_line`, as a macro's modulations do, the minimum and maximum become
    /// what its line reaches at the new ends, so that the line, as a function of the signal,
    /// is what it was:
    ///
    /// ```text
    /// line(s)  = minimum + (maximum - minimum) * (s - lowest) / (highest - lowest)
    /// minimum' = line(lowest'),  maximum' = line(highest')
    /// ```
    ///
    /// A macro turned from 0 to 1 to -1 to 1 so keeps at its centre what it gave at 0, and at
    /// its top what it gave at its top, and goes on past the old minimum below its centre.
    /// Without, the minimum and maximum stay as the player set them, in the input's own units,
    /// and the new ends are what reach them: a function whose range setting is changed, or a
    /// map whose entries are typed, is heard through the modulation as its output now stands,
    /// where before the modulation kept the ends it was made with and mapped the new output
    /// wrongly until it was made again.
    fn ranges_moved(&mut self, id: ModuleId, before: &[(f32, f32)], keeps_line: bool) {
        let modulations: Vec<(ModuleId, usize)> = self
            .connections
            .values()
            .filter(|connection| {
                connection.from.module == id
                    && connection.to.port == Modulation::SIGNAL
                    && self.modules.get(&connection.to.module).is_some_and(|placed| placed.spec.is_modulation())
            })
            .map(|connection| (connection.to.module, connection.from.port))
            .collect();
        for (modulation, port) in modulations {
            let Some((lowest, highest)) = self.output_range(id.port(port)) else {
                continue;
            };
            if before.get(port) == Some(&(lowest, highest)) {
                continue;
            }
            let Some(spec) = self.spec(modulation) else {
                continue;
            };
            let kept = |name: &str| {
                spec.settings().into_iter().find_map(|setting| match setting.value {
                    SettingValue::Number { value, .. } if setting.name == name => Some(value as f32),
                    _ => None,
                })
            };
            let (Some(was_lowest), Some(was_highest)) = (kept("lowest"), kept("highest")) else {
                continue;
            };
            let minimum = self.rest(modulation.port(Modulation::MINIMUM)).unwrap_or(0.0);
            let maximum = self.rest(modulation.port(Modulation::MAXIMUM)).unwrap_or(0.0);
            let apart = was_highest - was_lowest;
            let line = |signal: f32| {
                if apart == 0.0 { minimum } else { minimum + (maximum - minimum) * (signal - was_lowest) / apart }
            };
            let changed = spec
                .with_setting("lowest", &SettingChange::Number(f64::from(lowest)))
                .and_then(|changed| changed.with_setting("highest", &SettingChange::Number(f64::from(highest))));
            let Ok(changed) = changed else {
                continue;
            };
            let placed = self.modules.get_mut(&modulation).expect("found among the modules");
            placed.spec = changed;
            placed.generation += 1;
            if keeps_line {
                let (new_minimum, new_maximum) = (line(lowest), line(highest));
                self.rests.insert((modulation, Modulation::MINIMUM), new_minimum);
                self.rests.insert((modulation, Modulation::MAXIMUM), new_maximum);
            }
        }
    }

    /// Replaces a module's spec with one whose inputs have moved, as an MSEG's do when a point
    /// is put in or taken out: input `n` of the old is input `moved[n]` of the new, or is gone.
    /// A connection to an input that moved goes with it, and one to an input that is gone is
    /// removed; the modules those came from are given back, for whoever asked to tidy after.
    /// The new spec says where every input rests, so what the patch set is forgotten. Its
    /// outputs are as they were, unless the new spec says where they went
    /// ([`ModuleSpec::outputs_moved`]): a connection from one that moved goes with it, and one
    /// from one that is gone is removed, the module it went to given back likewise. No
    /// connection changes which modules it joins, so the rule is kept.
    pub fn replace_moving(
        &mut self,
        id: ModuleId,
        spec: Arc<dyn ModuleSpec>,
        moved: &[Option<usize>],
    ) -> Result<Vec<ModuleId>, EditError> {
        let outputs_moved = spec.outputs_moved(&*self.modules.get(&id).ok_or(EditError::NoSuchModule)?.spec);
        if !self.modules.contains_key(&id) {
            return Err(EditError::NoSuchModule);
        }
        // The minimixer's inputs go where the new spec has them, by what they do, with their
        // rests; `moved` is of the module's own.
        let moves = Self::minimixer_moves(&*self.modules[&id].spec, &*spec);
        let mixer = |port: usize| moves.iter().any(|&(from, _)| from == port);
        let (inputs, outputs) = (spec.own_inputs().len(), spec.outputs().len());
        let output_fits = |port: usize| match &outputs_moved {
            Some(moved) => moved.get(port).is_some_and(|new| new.is_none_or(|port| port < outputs)),
            None => port < outputs,
        };
        let fits = self.connections.values().all(|connection| {
            (connection.from.module != id || output_fits(connection.from.port))
                && (connection.to.module != id
                    || mixer(connection.to.port)
                    || moved.get(connection.to.port).is_some_and(|new| new.is_none_or(|port| port < inputs)))
        });
        if !fits {
            return Err(EditError::DifferentPorts);
        }
        let mixer_rests: Vec<(usize, f32)> =
            moves.iter().filter_map(|&(from, to)| Some((to?, *self.rests.get(&(id, from))?))).collect();
        let mut cut = Vec::new();
        let mut mixed = Vec::new();
        self.connections.retain(|&connection_id, connection| {
            if connection.from.module == id
                && let Some(moved) = &outputs_moved
            {
                match moved[connection.from.port] {
                    Some(port) => connection.from.port = port,
                    None => {
                        cut.push(connection.to.module);
                        return false;
                    }
                }
            }
            if connection.to.module != id {
                return true;
            }
            if mixer(connection.to.port) {
                mixed.push(connection_id);
                return true;
            }
            match moved[connection.to.port] {
                Some(port) => {
                    connection.to.port = port;
                    true
                }
                None => {
                    cut.push(connection.from.module);
                    false
                }
            }
        });
        self.rests.retain(|&(module, _), _| module != id);
        for (to, rest) in mixer_rests {
            self.rests.insert((id, to), rest);
        }
        for connection_id in mixed {
            let connection = self.connections.get_mut(&connection_id).expect("kept above");
            match moves.iter().find(|&&(from, _)| from == connection.to.port).and_then(|&(_, to)| to) {
                Some(to) => connection.to.port = to,
                None => {
                    cut.push(connection.from.module);
                    self.connections.remove(&connection_id);
                }
            }
        }
        let placed = self.modules.get_mut(&id).expect("looked for above");
        placed.spec = spec;
        placed.generation += 1;
        Ok(cut)
    }

    /// Whether each macro, from 0, gives out -1 to 1: as the first macro module that reads it
    /// says, and 0 to 1 where none does.
    pub fn bipolar_macros(&self) -> Vec<bool> {
        let mut bipolar = vec![false; crate::MACROS];
        for (index, from_minus_1) in self.macros_read() {
            bipolar[index] = from_minus_1;
        }
        bipolar
    }

    /// Each macro a module reads, from 0, in order, and whether it gives out -1 to 1, as the
    /// first macro module that reads it says.
    pub fn macros_read(&self) -> Vec<(usize, bool)> {
        let mut read: Vec<(usize, bool)> = Vec::new();
        for placed in self.modules.values() {
            if placed.spec.name() != "macro" {
                continue;
            }
            let settings = placed.spec.settings();
            let index = settings.iter().find_map(|setting| match setting.value {
                SettingValue::Whole { value, .. } if setting.name == "macro" => usize::try_from(value - 1).ok(),
                _ => None,
            });
            let range = settings.iter().find_map(|setting| match setting.value {
                SettingValue::Choice { chosen, .. } if setting.name == "range" => Some(chosen),
                _ => None,
            });
            if let Some(index) = index.filter(|&index| index < crate::MACROS && read.iter().all(|r| r.0 != index)) {
                read.push((index, range == Some(1)));
            }
        }
        read.sort_by_key(|r| r.0);
        read
    }

    /// Where each of a module's inputs rests, in the order of its spec's inputs: what the patch
    /// sets, or else what the spec says. Empty for a module the patch does not have.
    pub fn rests_of(&self, module: ModuleId) -> Vec<f32> {
        let Some(placed) = self.modules.get(&module) else {
            return Vec::new();
        };
        placed
            .spec
            .inputs()
            .iter()
            .enumerate()
            .map(|(port, input)| self.rests.get(&(module, port)).copied().unwrap_or(input.rest))
            .collect()
    }

    /// The lowest and highest an output reaches as the patch stands, by
    /// [`ModuleSpec::output_range`] with where the module's inputs rest.
    pub fn output_range(&self, output: End) -> Option<(f32, f32)> {
        let placed = self.modules.get(&output.module)?;
        placed.spec.outputs().get(output.port)?;
        Some(placed.spec.output_range(output.port, &self.rests_of(output.module)))
    }

    /// What an input hears with nothing connected to it: what the patch sets, or else what its
    /// module's spec says.
    pub fn rest(&self, input: End) -> Option<f32> {
        let placed = self.modules.get(&input.module)?;
        // Set, it is the patch's; otherwise the spec's, whose inputs are made only then, as a
        // module of many inputs makes them all.
        match self.rest_set(input) {
            Some(rest) => Some(rest),
            None => Some(placed.spec.inputs().get(input.port)?.rest),
        }
    }

    /// Where the patch has set an input to rest, where it has; [`Document::rest`] gives the
    /// spec's otherwise.
    pub fn rest_set(&self, input: End) -> Option<f32> {
        self.rests.get(&(input.module, input.port)).copied()
    }

    /// A module's minimixer where it is played (engine/src/minimixer.rs): where an input of it
    /// rests other than where it starts, or has something connected, or one has been set while
    /// playing ([`Document::play_minimixer`]). One not played costs nothing.
    pub fn minimixer_in_use(&self, module: ModuleId) -> Option<crate::minimixer::Shape> {
        let placed = self.modules.get(&module)?;
        let shape = placed.spec.minimixer()?;
        let moved = shape.inputs().enumerate().any(|(at, input)| {
            let port = shape.first + at;
            self.rests.get(&(module, port)).is_some_and(|&rest| rest.to_bits() != input.rest.to_bits())
        });
        let connected = || {
            self.connections
                .values()
                .any(|connection| connection.to.module == module && shape.role(connection.to.port).is_some())
        };
        (placed.mixing || moved || connected()).then_some(shape)
    }

    /// Has a module's minimixer played from now on, so that one of its inputs set while playing
    /// is heard moving there from where it was, with no new plan. Says whether it was not
    /// played before, and so wants a new plan before the rest is set.
    pub fn play_minimixer(&mut self, module: ModuleId) -> bool {
        let was = self.minimixer_in_use(module).is_some();
        match self.modules.get_mut(&module) {
            Some(placed) if placed.spec.minimixer().is_some() => {
                placed.mixing = true;
                !was
            }
            _ => false,
        }
    }

    /// Where each of the minimixer's inputs of a module whose spec was `before` is in `after`,
    /// by what it does: the module's own inputs may be more or fewer, and its minimixer's come
    /// after them.
    fn minimixer_moves(before: &dyn ModuleSpec, after: &dyn ModuleSpec) -> Vec<(usize, Option<usize>)> {
        let (Some(was), now) = (before.minimixer(), after.minimixer()) else {
            return Vec::new();
        };
        was.roles
            .iter()
            .enumerate()
            .map(|(at, &role)| (was.first + at, now.as_ref().and_then(|now| now.port(role))))
            .collect()
    }

    /// Moves the rests and connections of a module's minimixer to where its new spec has them.
    fn move_minimixer(&mut self, id: ModuleId, moves: &[(usize, Option<usize>)]) {
        let rests: Vec<(usize, Option<usize>, f32)> = moves
            .iter()
            .filter_map(|&(from, to)| self.rests.remove(&(id, from)).map(|rest| (from, to, rest)))
            .collect();
        for (_, to, rest) in rests {
            if let Some(to) = to {
                self.rests.insert((id, to), rest);
            }
        }
        let mut gone = Vec::new();
        for (&connection_id, connection) in &mut self.connections {
            if connection.to.module != id {
                continue;
            }
            if let Some(&(_, to)) = moves.iter().find(|&&(from, _)| from == connection.to.port) {
                match to {
                    Some(to) => connection.to.port = to,
                    None => gone.push(connection_id),
                }
            }
        }
        for connection in gone {
            self.connections.remove(&connection);
        }
    }

    /// Sets what an input hears with nothing connected to it, in its own units. It changes no
    /// module's state: a note sounding goes on sounding.
    pub fn set_rest(&mut self, input: End, value: f32) -> Result<(), EditError> {
        let placed = self.modules.get(&input.module).ok_or(EditError::NoSuchModule)?;
        if input.port >= placed.spec.inputs().len() {
            return Err(EditError::NoSuchPort);
        }
        // A rest may move an output's range, as a map's entries do: the modulations from the
        // module take the new ends.
        let before = self.ranges_of(input.module);
        self.rests.insert((input.module, input.port), value);
        self.ranges_moved(input.module, &before, false);
        Ok(())
    }

    /// Forgets what the patch sets an input to rest at, so that it rests where its module says.
    pub fn forget_rest(&mut self, input: End) {
        self.rests.remove(&(input.module, input.port));
    }

    /// Removes a module and every connection to or from it; a flow, with everything within it.
    pub fn remove(&mut self, id: ModuleId) -> Result<(), EditError> {
        if id == self.output {
            return Err(EditError::OutputCannotBeRemoved);
        }
        if !self.modules.contains_key(&id) {
            return Err(EditError::NoSuchModule);
        }
        let mut gone = self.within(id);
        gone.push(id);
        for id in gone {
            self.modules.remove(&id);
            self.connections.retain(|_, connection| connection.from.module != id && connection.to.module != id);
            self.governings.retain(|_, governing| governing.from != id && governing.to != id);
            self.rests.retain(|&(module, _), _| module != id);
        }
        Ok(())
    }

    /// Connects an output port to an input port. A connection that would close a cycle is made
    /// delayed.
    pub fn connect(&mut self, from: End, to: End) -> Result<Connected, EditError> {
        self.connect_side(from, to, Side::Both)
    }

    /// Connects an output port to one side of an input port, or to both. One side is refused
    /// where the input has one channel. The same two ports may be connected once to each side
    /// and once to both.
    pub fn connect_side(&mut self, from: End, to: End, side: Side) -> Result<Connected, EditError> {
        let combines = self.may_connect(from, to, side)?;
        let delayed = self.reaches(to.module, from.module);
        let id = ConnectionId(self.next_connection);
        self.next_connection += 1;
        self.connections.insert(id, Connection { from, to, side, delayed, combines });
        Ok(Connected { id, delayed })
    }

    /// Whether an output may be connected to an input, on a side, as things are: what the input
    /// usually does with a connection if so, and why not otherwise.
    fn may_connect(&self, from: End, to: End, side: Side) -> Result<Combines, EditError> {
        let source = self.modules.get(&from.module).ok_or(EditError::NoSuchModule)?;
        let destination = self.modules.get(&to.module).ok_or(EditError::NoSuchModule)?;
        let inputs = destination.spec.inputs();
        let input = inputs.get(to.port).ok_or(EditError::NoSuchPort)?;
        let Some(output) = source.spec.outputs().get(from.port).copied() else {
            return Err(EditError::NoSuchPort);
        };
        // An oscillator's copies, so many channels, join only an input of as many: what they
        // would be on one or two channels is not defined, and a modulation's input has two.
        if matches!(output.signal, Signal::Many(_)) != matches!(input.signal, Signal::Many(_))
            || (matches!(output.signal, Signal::Many(_)) && output.signal != input.signal)
        {
            return Err(EditError::Copies);
        }
        // Partials join only partials: sound read as a list is no list. An input fed by two or
        // more has them merged by the chain (docs/engine/partials.md, section 3).
        if (output.signal == Signal::Partials) != (input.signal == Signal::Partials) {
            return Err(EditError::Partials);
        }
        if side != Side::Both && input.signal != Signal::Stereo {
            return Err(EditError::OneChannel);
        }
        if self
            .connections
            .values()
            .any(|connection| connection.from == from && connection.to == to && connection.side == side)
        {
            return Err(EditError::AlreadyConnected);
        }
        Ok(input.usually)
    }

    /// Gives connections new ends and sides, all at once, each keeping its number, and so its
    /// place in the order connections are heard in, how it combines, and its delay: what swapping
    /// two modules or moving a connection's end is made of (Rory, 5 November 2026). Each new
    /// pair of ends is checked as [`Document::connect_side`] checks one, against the patch as it
    /// will be, so that two connections may trade ends. One that closes a cycle with no delay in
    /// it is made delayed, and its number is in what comes back; the gestures refuse those. On a
    /// refusal nothing has changed.
    pub fn reroute(&mut self, changes: &[(ConnectionId, End, End, Side)]) -> Result<Vec<ConnectionId>, EditError> {
        let mut taken = Vec::with_capacity(changes.len());
        for &(id, ..) in changes {
            match self.connections.remove(&id) {
                Some(connection) => taken.push((id, connection)),
                None => {
                    for (id, connection) in taken {
                        self.connections.insert(id, connection);
                    }
                    return Err(EditError::NoSuchConnection);
                }
            }
        }
        let mut made = Vec::with_capacity(changes.len());
        for (&(id, from, to, side), &(_, was)) in changes.iter().zip(&taken) {
            if let Err(error) = self.may_connect(from, to, side) {
                for (id, _) in &made {
                    self.connections.remove(id);
                }
                for (id, connection) in taken {
                    self.connections.insert(id, connection);
                }
                return Err(error);
            }
            self.connections.insert(id, Connection { from, to, side, ..was });
            made.push((id, was.delayed));
        }
        // Each rerouted connection that closes a cycle of connections not delayed is delayed,
        // in order, as connecting them one by one would.
        let mut delayed = Vec::new();
        for (id, was_delayed) in made {
            let connection = self.connections[&id];
            if !was_delayed && self.reaches_past(connection.to.module, connection.from.module, id) {
                self.connection_mut(id)?.delayed = true;
                delayed.push(id);
            }
        }
        Ok(delayed)
    }

    /// Modulates an input from an output, by way of a new [`Modulation`] that gives out
    /// `minimum` where the output is at its lowest and `maximum` where it is at its highest.
    /// The connection to the input does what the input usually has done. Either connection that
    /// would close a cycle is made delayed, as [`Document::connect`] does.
    pub fn modulate(&mut self, from: End, to: End, minimum: f32, maximum: f32) -> Result<Modulated, EditError> {
        self.modulate_side(from, to, Side::Both, minimum, maximum)
    }

    /// As [`Document::modulate`], the modulation heard by one side of the input, or by both.
    pub fn modulate_side(
        &mut self,
        from: End,
        to: End,
        side: Side,
        minimum: f32,
        maximum: f32,
    ) -> Result<Modulated, EditError> {
        let source = self.modules.get(&from.module).ok_or(EditError::NoSuchModule)?;
        source.spec.outputs().get(from.port).ok_or(EditError::NoSuchPort)?;
        let (lowest, highest) = source.spec.output_range(from.port, &self.rests_of(from.module));
        let destination = self.modules.get(&to.module).ok_or(EditError::NoSuchModule)?;
        let input = *destination.spec.inputs().get(to.port).ok_or(EditError::NoSuchPort)?;
        // Checked before the modulation is made, so that a refusal leaves the patch as it was.
        if side != Side::Both && input.signal != Signal::Stereo {
            return Err(EditError::OneChannel);
        }
        let modulation = self.add(Modulation { lowest, highest, minimum, maximum });
        // A modulation belongs to the nearest flow that holds both ends.
        self.modules.get_mut(&modulation).expect("just added").flow = self.shared_flow(from.module, to.module);
        let into = self.connect(from, modulation.port(Modulation::SIGNAL))?;
        let out = self.connect_side(modulation.port(0), to, side)?;
        Ok(Modulated { modulation, from: into, to: out })
    }

    pub fn disconnect(&mut self, id: ConnectionId) -> Result<(), EditError> {
        self.connections.remove(&id).map(drop).ok_or(EditError::NoSuchConnection)
    }

    /// Has a metamodule govern a module: its meta output to the other's meta input
    /// (docs/engine/metamodules.md). Refused from a module that is no metamodule, to a
    /// metamodule or a module with nothing it changes, and twice between the same two. One that
    /// would close a loop, the metamodule moved by what it governs, is made delayed, as
    /// [`Document::connect`] makes a connection.
    pub fn govern(&mut self, from: ModuleId, to: ModuleId) -> Result<Connected, EditError> {
        let metamodule = self.modules.get(&from).ok_or(EditError::NoSuchModule)?;
        let governed = self.modules.get(&to).ok_or(EditError::NoSuchModule)?;
        let governs = metamodule.spec.governs().ok_or(EditError::NotAMetamodule)?;
        if governed.spec.governs().is_some() || !Self::has_governed(governs, &*governed.spec) {
            return Err(EditError::NothingToGovern);
        }
        if self.governings.values().any(|governing| governing.from == from && governing.to == to) {
            return Err(EditError::AlreadyConnected);
        }
        let delayed = self.reaches(to, from);
        let id = ConnectionId(self.next_connection);
        self.next_connection += 1;
        self.governings.insert(id, Governing { from, to, delayed });
        Ok(Connected { id, delayed })
    }

    /// Whether a module of `spec` has anything a metamodule that `governs` so changes.
    fn has_governed(governs: Governs, spec: &dyn ModuleSpec) -> bool {
        match governs {
            Governs::Time => spec.inputs().iter().any(|input| time_output(input).is_some()),
            Governs::Faster(_) => Self::may_change_rate(spec),
            Governs::Slower { .. } => crate::slowed::may_slow(spec),
            Governs::Compand { .. } => crate::companded::may_compand(spec),
            Governs::Part { .. } => crate::mid_sided::may_process(spec),
            Governs::Stack => crate::grouped::may_stack(spec),
        }
    }

    /// Whether a metamodule that governs so could govern the module: what a controller offers.
    pub fn may_govern(&self, governs: Governs, id: ModuleId) -> bool {
        self.modules
            .get(&id)
            .is_some_and(|placed| placed.spec.governs().is_none() && Self::has_governed(governs, &*placed.spec))
    }

    pub fn governing(&self, id: ConnectionId) -> Option<Governing> {
        self.governings.get(&id).copied()
    }

    /// What every metamodule governs, in the order made.
    pub fn governings(&self) -> impl Iterator<Item = (ConnectionId, Governing)> {
        self.governings.iter().map(|(&id, &governing)| (id, governing))
    }

    /// Takes a module from under a metamodule.
    pub fn ungovern(&mut self, id: ConnectionId) -> Result<(), EditError> {
        self.governings.remove(&id).map(drop).ok_or(EditError::NoSuchConnection)
    }

    /// The inputs a governing reaches, each with the output of the metamodule as played that it
    /// hears: none where either module is gone, or the one no longer governs.
    fn governed_inputs(&self, governing: &Governing) -> Vec<(usize, usize)> {
        let (Some(from), Some(to)) = (self.modules.get(&governing.from), self.modules.get(&governing.to)) else {
            return Vec::new();
        };
        match from.spec.governs() {
            Some(Governs::Time) => to
                .spec
                .inputs()
                .iter()
                .enumerate()
                .filter_map(|(port, input)| Some((port, time_output(input)?)))
                .collect(),
            // A builder is played by no connection.
            Some(
                Governs::Faster(_)
                | Governs::Slower { .. }
                | Governs::Compand { .. }
                | Governs::Part { .. }
                | Governs::Stack,
            )
            | None => Vec::new(),
        }
    }

    /// The patch as the planner and the reference play it, where a metamodule governs anything
    /// (docs/engine/metamodules.md); nothing where none does. A warper is played by connections:
    /// each time multiplier that governs is the module as played, with its outputs
    /// ([`TimeMultiplier::played`](crate::modules::TimeMultiplier::played)), and each input in
    /// hertz of a module it governs hears its multiplier, and each in seconds, milliseconds, or
    /// beats one over it, by a multiplying connection, delayed where the governing is, named by
    /// the governing's number and the input's with the second highest bit set, so that it comes
    /// after every connection of the player's and keeps its name from plan to plan. Where the
    /// time multiplier's tempo sync is on and it is not muted, every module it governs is synced.
    /// The warpers' governings are gone from what is given, the connections standing for them.
    pub fn with_metas(&self) -> Option<Document> {
        let governed: Vec<(ConnectionId, Governing, Vec<(usize, usize)>)> = self
            .governings
            .iter()
            .map(|(&id, governing)| (id, *governing, self.governed_inputs(governing)))
            .filter(|(_, _, inputs)| !inputs.is_empty())
            .collect();
        if governed.is_empty() {
            return None;
        }
        let mut made = self.clone();
        // A builder's governings are kept, for what is built to be found by.
        made.governings.retain(|_, governing| {
            self.modules.get(&governing.from).and_then(|placed| placed.spec.governs()).is_some_and(Governs::builds)
        });
        for (id, governing, inputs) in governed {
            let synced = {
                let from = &self.modules[&governing.from];
                from.synced && !from.muted
            };
            made.modules.get_mut(&governing.from).expect("the document's own module").spec =
                Arc::new(crate::modules::TimeMultiplier::played());
            let to = made.modules.get_mut(&governing.to).expect("the document's own module");
            if synced && offers_tempo_sync(&*to.spec) {
                to.synced = true;
            }
            for (port, output) in inputs {
                // A number for each input of each governing: 16 bits of the governing's and 14
                // of the input's. Past them, which no patch reaches, the input is left as it is.
                if id.0 >= 1 << 16 || port >= 1 << 14 {
                    continue;
                }
                made.connections.insert(
                    ConnectionId(WARPED | id.0 << 14 | port as u64),
                    Connection {
                        from: governing.from.port(output),
                        to: governing.to.port(port),
                        side: Side::Both,
                        delayed: governing.delayed,
                        combines: Combines::Multiplies,
                    },
                );
            }
        }
        Some(made)
    }

    /// Puts one sample of latency on a connection, or takes it off. Taking it off is refused
    /// where that would leave a cycle with no delay in it.
    pub fn set_delayed(&mut self, id: ConnectionId, delayed: bool) -> Result<(), EditError> {
        if let Some(&governing) = self.governings.get(&id) {
            if governing.delayed && !delayed && self.reaches(governing.to, governing.from) {
                return Err(EditError::WouldCloseCycle);
            }
            self.governings.get_mut(&id).expect("found above").delayed = delayed;
            return Ok(());
        }
        let connection = *self.connections.get(&id).ok_or(EditError::NoSuchConnection)?;
        if connection.delayed && !delayed && self.reaches(connection.to.module, connection.from.module) {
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
        self.connections.get_mut(&id).ok_or(EditError::NoSuchConnection)
    }

    /// Whether `to` is `from`, or can be reached from it along connections that are not delayed.
    fn reaches(&self, from: ModuleId, to: ModuleId) -> bool {
        self.reaches_past(from, to, ConnectionId(u64::MAX))
    }

    /// As [`Document::reaches`], not along the connection `past`.
    fn reaches_past(&self, from: ModuleId, to: ModuleId, past: ConnectionId) -> bool {
        let mut seen = BTreeSet::from([from]);
        let mut pending = vec![from];
        while let Some(module) = pending.pop() {
            if module == to {
                return true;
            }
            for (&id, connection) in &self.connections {
                if id != past
                    && connection.from.module == module
                    && !connection.delayed
                    && seen.insert(connection.to.module)
                {
                    pending.push(connection.to.module);
                }
            }
            // A metamodule reaches what it governs, as the connections it is played by do.
            for (&id, governing) in &self.governings {
                if id != past && governing.from == module && !governing.delayed && seen.insert(governing.to) {
                    pending.push(governing.to);
                }
            }
        }
        false
    }
}

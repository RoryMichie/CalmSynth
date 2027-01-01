//! The plan: a patch arranged for running, and what is handed over with it.
//!
//! A plan is the schedule and nothing else: the order the modules run in, which buffers they read
//! and write, and what every connection does. It holds no state, and it does not change once it
//! is built.
//!
//! State is kept apart from it, place for place with the plan's slots and rings. It is of two
//! kinds, the modules themselves and the delay rings on connections. It is built once, when what
//! it belongs to is added to the patch, from whatever the module's spec suggests it start as, and
//! from then on it passes from each handover to the next for as long as the patch still contains
//! what it belongs to. An edit therefore builds state only for what it added.
//!
//! Buffers are scratch: nothing is read from one that was not written earlier in the same span,
//! but for the inputs that hear their rest and nothing else, which are written once, when the
//! handover is built.
//!
//! A [`Handover`] is what the editing side gives the audio side after an edit: the plan, scratch
//! for it, the state of what the edit added, and where the state of everything else is to be
//! found in the handover before.
//!
//! A module has as many voices as the patch if it is per voice, and one if it is global. Each
//! channel of each of its ports has a buffer for every voice it has.
//!
//! # What a connection brings
//!
//! The signal at one channel of the input a connection arrives at is made in three steps, in
//! this order, and the order is part of what a patch means:
//!
//! 1. Channels. For each voice of the module the connection starts from: the same channel of
//!    its output where both ends have as many; its one channel where it has one; and half the
//!    sum of its two where the input has one. A connection to one [`Side`] of an input brings
//!    this to that channel, and nothing to the other.
//! 2. Voices. Where the connection starts from a signal for every voice and arrives at a module
//!    with one, the sounding voices are added in the order of their numbers, starting from
//!    nothing; from a modulation, the newest sounding voice alone is taken. Where it goes the
//!    other way, every voice hears the same.
//! 3. Delay, where the connection has one.
//!
//! The input then takes it up as [`Combines`](crate::Combines) sets out, the connections that add
//! first, then the input's [`Map`], then those that multiply.
//!
//! # Voices side by side
//!
//! A plan may split the patch's voices among so many shards, to be run side by side, one task to
//! a shard: voice v belongs to shard v mod n, where it is voice v div n. Every shard has the
//! per-voice modules of the whole patch, built for as many voices as the fullest shard has, with
//! their buffers and the rings that are for every voice; global modules, and the rings and
//! buffers that are not for every voice, are the audio thread's alone. The run order is cut into
//! phases: those run on the audio thread, and those whose groups are all per voice and cross no
//! voice within, which every shard runs for its voices, side by side. What a per-voice module
//! hears from beyond its voice, a global module or the voices added together, is made ready on
//! the audio thread before its phase; what it gives to beyond its voice, into a ring, is added up
//! after. The voices are added in the order of their numbers, as they are whole, and a module
//! starts each voice from its number in the patch, so a patch sounds the same to the bit however
//! its voices are split.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use calmsynth_dsp::delay::DelayRing;

use crate::document::{ConnectionId, Copies, Document, End, ModuleId, Side};
use crate::module::{
    Buffer, CHUNK, Combines, EngineConfig, Half, HalfPorts, Inputs, LANES, Layout, MACROS, MIDI_CONTROLS, MOST_LANES,
    Map, Module, Note, Numbering, Outputs, Pace, Report, Rest, Voices, body_ports, half_ports, rest_glide_samples,
};
use crate::modules::Modulation;
use crate::polyphony::{Glide, OldNotes, PolyGlide, Polyphony, VoiceSettings, fade_gain};

/// Runs work on each of a handover's shards side by side: in a plugin, the host's thread pool.
pub trait Parallel {
    /// Calls `work` once on each shard, in any order and on any threads, and returns once every
    /// call has. Nothing may be allocated, locked, or waited for but the calls themselves.
    fn each(&self, shards: &mut [Shard], work: &(dyn Fn(&mut Shard) + Sync));
}

/// Runs each shard in turn, on the thread that asks.
pub struct Serial;

impl Parallel for Serial {
    fn each(&self, shards: &mut [Shard], work: &(dyn Fn(&mut Shard) + Sync)) {
        for shard in shards {
            work(shard);
        }
    }
}

/// A module's place in the run order.
struct Slot {
    /// The module, as the document names it.
    module: ModuleId,
    per_voice: bool,
    /// The group of voices it has, by its place among the plan's, where it is per voice; for a
    /// global body, the group whose notes it is told of: a module of two halves', its voice
    /// half's, and every other's the patch's own, 0.
    group: usize,
    /// For each of its ports, the module's own index for it, or nothing for the hidden link of a
    /// module of two halves (module::Half), whose two bodies are two slots of the one module.
    document_ports: Vec<Option<usize>>,
    /// The same for its outputs.
    document_outputs: Vec<Option<usize>>,
    /// How many voices the module has: in each shard, if it is per voice.
    voices: usize,
    /// Its input ports among `ports`.
    ports: Range<usize>,
    /// Those of them that hear anything but their rest, among `live`.
    live: Range<usize>,
    /// Its output ports among `connected` and `listened`.
    heard: Range<usize>,
    /// The places of the first buffer of each of its ports, among `firsts`.
    input_firsts: Range<usize>,
    output_firsts: Range<usize>,
    /// Its buffers: a shard's, if it is per voice, and the audio thread's if not.
    inputs: Range<usize>,
    outputs: Range<usize>,
    feeds: Range<usize>,
    /// Whether its spec says it is pure ([`ModuleSpec::pure`]): where all its inputs stand
    /// still, a span of it is its first sample.
    /// How many of its own samples each of the host's carries: 1, or its oversampled flow's
    /// factor (docs/engine/flows.md, section 9).
    phases: usize,
    pure: bool,
    /// Whether, pure, it may keep its outputs from the span before where it hears nothing new:
    /// none of its inputs follows the pitch or the tempo, which move unseen.
    settles: bool,
    /// Whether a pure module hears it, and so is told whether its outputs stand still.
    watched: bool,
    /// Whether its spec says it may be advanced a sample at a time ([`ModuleSpec::ticks`]).
    ticks: bool,
}

/// An input port.
struct Port {
    /// The first of its buffers, among all the input buffers of the module's side.
    first: usize,
    channels: usize,
    /// The channels of each of its phases: all of them, but within an oversampled flow.
    base: usize,
    rest: f32,
    /// Whether a rest set while playing is heard at once ([`Input::steps`](crate::module::Input::steps)).
    steps: bool,
    map: Map,
    /// How it follows the host's tempo: free unless its module is synced and it is a time.
    pace: Pace,
    /// Its connections among `sources`: those that add, in the order they were made, and then
    /// those that multiply likewise.
    sources: Range<usize>,
    /// The first of its connections that multiply, among `sources`.
    multiplying: usize,
    /// Whether any of its connections comes from within the module's own cycle, for a module on
    /// one: such an input is taken a sample at a time with the module, and the rest once a span.
    inside: bool,
}

/// How much of a module's step to take. A module in chunks takes the whole step at once. One
/// on a cycle advances a sample at a time, but what it hears from outside the cycle is complete
/// for the span before the cycle begins, so those inputs are taken once over the span, and only
/// the inputs from within the cycle are taken with each sample: the same bits, as every input
/// is filled sample by sample either way, and far less of the plumbing, which for a string of ten
/// inputs and a hammer on a cycle was a sixth of the piano's cost (docs/engine/performance.md, section 4).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Whole,
    /// The inputs from outside the cycle, over the span; the module is not advanced.
    FromOutside,
    /// The inputs from within the cycle, and the module advanced.
    WithinCycle,
}

impl Step {
    fn takes(self, port: &Port) -> bool {
        match self {
            Self::Whole => true,
            Self::FromOutside => !port.inside,
            Self::WithinCycle => port.inside,
        }
    }

    fn advances(self) -> bool {
        self != Self::FromOutside
    }
}

/// A port of the patch listened to as it plays ([`Engine::process_tapped`](crate::Engine)): an
/// input, as its module hears it, its rest, every connection, and its map taken; or an output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tapped {
    Input(End),
    Output(End),
}

/// Where a tapped port's buffers are in a handover.
#[derive(Clone, Copy)]
pub(crate) struct TapPlace {
    pub(crate) per_voice: bool,
    pub(crate) group: usize,
    input: bool,
    first: usize,
    pub(crate) channels: usize,
    voices: usize,
}

/// A run of slots that are scheduled together.
struct Group {
    slots: Range<usize>,
    /// True for the modules on a cycle, which advance together one sample at a time. Everything
    /// else advances a span at a time.
    one_sample_at_a_time: bool,
    /// True where every member is per voice and no connection between members crosses from
    /// voice to voice, so that each shard can run the group for its own voices.
    within_voices: bool,
    /// For a cycle whose members all tick, its program among `ticks` (section [`Tick`]).
    program: Option<Range<usize>>,
}

/// One step of a cycle's program (docs/engine/planning.md, section 6.1): a value made for one
/// channel of a member's input, the member advanced a sample, or a delayed connection from it
/// written. Every place is found when the plan is made, for a voice's own as the place plus the
/// voice, and a step making an input says which of the member's it makes, `into`, so that
/// nothing is looked up or asked while it runs.
#[derive(Clone, Copy)]
enum Tick {
    /// The channel was taken over the span, from outside the cycle, or is constant: its buffer
    /// at the sample.
    Taken { buffer: usize, into: u8 },
    /// The rest of a channel taken here, at the sample.
    Rest { port: usize, into: u8 },
    /// What a connection brings straight from an output on the same side: one buffer, or two
    /// halved together.
    Straight { combines: Combines, one: usize, other: Option<usize>, into: u8 },
    /// What a connection brings through a ring.
    Ring { combines: Combines, ring: usize, into: u8 },
    /// What a connection brings from the voices added together, made ready over the span in
    /// this prepared buffer of the audio thread's before the program runs (`ready_sums`).
    Ready { combines: Combines, buffer: usize, into: u8 },
    /// The input's map, once what adds has been added.
    Map { port: usize, into: u8 },
    /// The input brought to the host's tempo.
    Pace { port: usize, into: u8 },
    /// The member advanced by a sample, hearing its first `inputs`, its outputs' buffers
    /// `places` of the plan's `places`.
    Advance { slot: usize, inputs: u8, places: (u32, u32) },
    /// A delayed connection from it written: from one buffer or two halved, into a ring.
    Feed { one: usize, other: Option<usize>, ring: usize },
}

/// The most input channels, and output channels, a member of a cycle's program has.
const TICK_INPUTS: usize = 64;
const TICK_OUTPUTS: usize = 16;

/// A run of groups: either run by every shard side by side, or on the audio thread.
#[derive(Clone)]
struct Phase {
    groups: Range<usize>,
    side_by_side: bool,
}

/// What a connection does about voices.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Across {
    /// Both ends have the same voices: each voice hears its own.
    Level,
    /// From one signal to a per-voice module: every voice hears the same.
    Spread,
    /// From a signal for every voice to a global module: the sum of the voices.
    Summed,
    /// From a modulation for every voice to a global module: the newest sounding voice's, as
    /// what moves one thing is one value and not a sum that grows with the notes held.
    Newest,
    /// From where the voices are summed to a per-voice module, or from one group's voices to
    /// another's: the sum, heard by every voice.
    SummedAndSpread,
    /// From a modulation for one group's voices to another's: the newest sounding voice's, heard
    /// by every voice.
    NewestAndSpread,
    /// From what is copied for a source's notes to a group's voices (docs/engine/voices.md,
    /// section 2.3): each voice hears the channel its note came by while that channel still
    /// carries its note, and after, what it last heard.
    ByNote,
    /// From what is copied for a source's notes into a stack's block of inputs for that source
    /// (engine/src/modules/notes/stack.rs): each of the stack's channels carrying a note of the source
    /// hears the source's channel it carries, and every other channel nothing.
    Block,
}

impl Across {
    /// The voices of `group` a connection brings together: the newest alone, or every one
    /// sounding.
    fn voices<'a>(self, playing: &Playing<'a>, group: usize) -> &'a [usize] {
        let group = &playing.groups[group];
        if matches!(self, Self::Newest | Self::NewestAndSpread) { group.newest } else { group.sounding }
    }

    /// Whether the connection carries a signal for every voice along its length, and so has a
    /// ring for each where it has any.
    fn is_voiced(self, from: &Slot) -> bool {
        self == Self::Level && from.per_voice
    }
}

/// The output port a connection starts from.
#[derive(Clone, Copy, Debug)]
struct Tap {
    /// The first of the port's buffers, among all the output buffers of the module's side.
    first: usize,
    channels: usize,
    /// How many of the host's samples each of its own is: 1, or within an oversampled flow its
    /// factor, its channels phase by phase (`Signal::Phased`, docs/engine/flows.md, section 9).
    /// A connection joins ports of one factor alone, a crossing standing between any others.
    phases: usize,
    /// How many voices the module has: in each shard, if it is per voice; and their group.
    voices: usize,
    group: usize,
}

/// A connection, seen from the input port it arrives at.
struct Source {
    tap: Tap,
    /// The slot of the module it starts from.
    from: usize,
    /// The first of the connection's rings, where it has a delay: for each channel of the input
    /// in turn, one, or one for each voice. Those for every voice are a shard's; the rest are the
    /// audio thread's.
    ring: Option<usize>,
    across: Across,
    combines: Combines,
    /// Which channels of the input hear it, of each phase of `base` channels.
    side: Side,
    base: usize,
    /// By note: what each voice hears, and what it last heard.
    by_note: Option<ByNote>,
    /// Into a stack's block: which block, and what each of the stack's channels hears.
    block: Option<StackBlock>,
}

impl Source {
    /// Whether the input's channel `channel` hears it.
    #[inline]
    fn reaches(&self, channel: usize) -> bool {
        self.side.reaches(channel % self.base)
    }
}

/// A connection into a stack's block of inputs (`Across::Block`): the block, the stack's group
/// and how many channels it runs, and the first of the buffers each of its channels hears in, a
/// channel of the input's at a time, among the prepared.
#[derive(Clone, Copy)]
struct StackBlock {
    block: u8,
    group: usize,
    running: usize,
    prepared: usize,
}

/// A connection by note (`Across::ByNote`): the group whose voices hear it, how many it runs,
/// and for each channel of the input and each of those voices in turn, the first of the
/// buffers it is made ready in, among the prepared after one per source and channel, and the
/// first of the values each voice last heard. A delayed one's rings are likewise a channel's
/// voices in turn. `early` where it runs from before a group that plays its cables' notes into
/// after it (docs/engine/planning.md, section 4.1): what is on its way to a voice is then put in
/// its ring as the voice takes it up, a voice begun within the span having had none of the span
/// before it.
#[derive(Clone, Copy)]
struct ByNote {
    group: usize,
    running: usize,
    prepared: usize,
    held: usize,
    early: bool,
}

impl ByNote {
    fn at(self, channel: usize, voice: usize) -> usize {
        channel * self.running + voice
    }
}

/// A connection with a delay on it, seen from the module it starts from.
struct Feed {
    tap: Tap,
    /// How many channels the input it arrives at has, and which of them hear it: the rings of
    /// the rest are neither written nor read.
    channels: usize,
    side: Side,
    /// The channels of each of its phases.
    base: usize,
    ring: usize,
    across: Across,
    by_note: Option<ByNote>,
}

impl Feed {
    /// Whether the input's channel `channel` hears it.
    #[inline]
    fn reaches(&self, channel: usize) -> bool {
        self.side.reaches(channel % self.base)
    }
}

/// A level that may silence sound for a whole chunk (docs/engine/planning.md, section 9): an
/// option of a choice that plays for all voices, through a modulation, into the level input of
/// a module that silences a sound with it, a gain's amplitude; multiplying it, or adding to a
/// level that rests at 0 where nothing else adds.
struct Gate {
    /// The choice's slot, and the option's output port.
    choice: usize,
    port: usize,
    /// The modulation's minimum and maximum, among the ports, and its lowest and scale: closed
    /// where, at the level the option holds, it gives exactly 0.
    minimum: usize,
    maximum: usize,
    lowest: f32,
    scale: f32,
    /// The level's own rest, among the ports, where the modulation adds to it: it must rest at
    /// exactly 0 too.
    level: Option<usize>,
}

impl Gate {
    /// Whether the gate is closed for the chunk beginning, the option holding `held`.
    fn closed(&self, rests: &[Rest], held: Option<f32>) -> bool {
        let (minimum, maximum) = (&rests[self.minimum], &rests[self.maximum]);
        let level_rests = self.level.is_none_or(|level| !rests[level].moving() && rests[level].target() == 0.0);
        level_rests
            && !minimum.moving()
            && !maximum.moving()
            && held.is_some_and(|held| {
                Modulation::gives(self.lowest, self.scale, held, minimum.target(), maximum.target()) == 0.0
            })
    }
}

/// A slot that may stand still while what hears it does not, and where its outputs go.
struct Still {
    slot: usize,
    onward: Range<usize>,
}

/// Where a connection from a slot that may stand still arrives: a slot, and the gates that
/// silence the input it arrives at, any one of which, closed, leaves it unheard.
struct Onward {
    to: usize,
    gates: Range<usize>,
}

/// The rings of a connection that has one for every voice, in each shard.
struct VoicedRings {
    first: usize,
    channels: usize,
    voices: usize,
    /// The group whose voices they carry.
    group: usize,
}

/// The schedule. It holds no state.
pub struct Plan {
    slots: Vec<Slot>,
    groups: Vec<Group>,
    phases: Vec<Phase>,
    ports: Vec<Port>,
    /// The ports that are not constant, each slot's together: all that a module's step goes
    /// through, as a module may have thousands of inputs at rest, an MSEG's points, and going
    /// through them only to pass them over was heard (benchmarked; docs/engine/performance.md, section 2).
    live: Vec<usize>,
    /// For each output port of each slot, whether a connection hears it.
    connected: Vec<bool>,
    /// The same, and whether a tap hears it: what a module is told is heard.
    listened: Vec<bool>,
    /// For each slot, whether a tap listens at any of its ports, which reads its buffers whole:
    /// it is never run for a span's first sample alone.
    tapped: Vec<bool>,
    sources: Vec<Source>,
    feeds: Vec<Feed>,
    /// The cycles' programs, and the places of their members' outputs.
    ticks: Vec<Tick>,
    places: Vec<usize>,
    firsts: Vec<usize>,
    voiced_rings: Vec<VoicedRings>,
    /// Every connection by note, with its rings where it has a delay, and how many channels.
    by_notes: Vec<(ByNote, Option<usize>, usize)>,
    /// The slots of the modules that report, asked after every span.
    reporters: Vec<usize>,
    /// The slots told where every chunk begins.
    chunked: Vec<usize>,
    /// The gates, the slots that may stand still, the last in the run order first, where each
    /// one's outputs go, and the gates of each of those, by their places among `gates`.
    gates: Vec<Gate>,
    stills: Vec<Still>,
    onward: Vec<Onward>,
    gated: Vec<usize>,
    /// The first input buffer of the output module: its left channel, and its right is next.
    heard: usize,
    /// The output module, which the engine's safety tells of (crate::safety).
    output: ModuleId,
    /// The groups of voices, the patch's own first (docs/ideas.md, section 2.6).
    voice_groups: Vec<VoiceGroup>,
    /// The groups that play the notes their cables bring, and the first phase of what runs
    /// after their notes are found; every phase where there are none.
    cabled: Vec<Cabled>,
    /// For each group of a source's channels other than the keys, its source's gate, the output
    /// that gives note numbers, where it has one: read after each span, so that the engine knows
    /// which of its channels began a note last (`Handover::source_gate`).
    source_gates: Vec<Option<Tap>>,
    split_phase: usize,
    /// The semitones the pitch wheel bends at its ends.
    bend_range: f32,
    wheel_start: f32,
    note_seed: crate::module::NoteSeed,
    shards: usize,
    sample_rate: f64,
    latency: usize,
    memory: usize,
    /// Where an input of a module played within a chain of partials is, on the chain
    /// ([`Document::alias`]).
    aliases: Vec<((ModuleId, usize), End)>,
    /// Each hidden copy of a module stacked, after the module it is a copy of
    /// ([`Document::copies`]).
    copies: Vec<(ModuleId, ModuleId)>,
    /// The inputs that rest where another does: a module's input, and the port of the sum's body
    /// for sound that is already one signal that hears the same rest.
    mirrors: Vec<((ModuleId, usize), usize)>,
}

/// A group that plays the notes its cables bring (docs/ideas.md, section 2.4): the group, the
/// group of channels its notes come from, and the outputs that bring their pitch, gate, velocity,
/// and pressure, the gate's always.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cabled {
    pub(crate) group: usize,
    pub(crate) lanes: usize,
    taps: [Option<Tap>; 4],
}

/// A group of voices as a plan has it (docs/ideas.md, section 2.6), or a source's notes, whose
/// channels the modules copied for them have as a group has voices (section 2.3).
#[derive(Clone, Debug)]
pub struct VoiceGroup {
    /// The flow that has them, or none for the patch's own.
    pub key: Option<ModuleId>,
    /// The source, where these are notes and not voices, and whether it plays the keys.
    pub notes: Option<ModuleId>,
    pub keys: bool,
    /// How its notes become voices.
    pub settings: VoiceSettings,
    /// How many voices the engine runs for it, its own and its spares, and how many each shard
    /// has.
    pub running: usize,
    in_a_shard: usize,
    /// For a stack, the group of the source each block of its inputs carries, where a source
    /// feeds it (engine/src/modules/notes/stack.rs).
    pub blocks: Vec<Option<usize>>,
}

impl Plan {
    /// The groups of voices, the patch's own first.
    pub fn voice_groups(&self) -> &[VoiceGroup] {
        &self.voice_groups
    }

    /// How many connections are by note, for tests.
    #[doc(hidden)]
    pub fn by_note_connections(&self) -> usize {
        self.by_notes.len()
    }

    /// How many groups play the notes their cables bring, for tests.
    #[doc(hidden)]
    pub fn cabled_groups(&self) -> usize {
        self.cabled.len()
    }

    /// Whether the patch's own group plays the notes its cables bring, so that the global
    /// modules hear the keys in place of its notes.
    pub(crate) fn root_cabled(&self) -> bool {
        self.cabled.iter().any(|cabled| cabled.group == 0)
    }

    /// The most notes the patch's own group can sound at once.
    pub fn voices(&self) -> usize {
        self.voice_groups[0].settings.voices()
    }

    /// How many voices the engine runs for the patch's own group: its own, and in a poly patch
    /// the spares its taken notes fade out in.
    pub fn running_voices(&self) -> usize {
        self.voice_groups[0].running
    }

    /// The most notes held at once, or none for as many as there are voices.
    pub fn held(&self) -> Option<usize> {
        self.voice_groups[0].settings.held
    }

    /// Seconds a key's release is held back.
    pub fn release_hold(&self) -> f64 {
        self.voice_groups[0].settings.release_hold()
    }

    /// What becomes of the notes before when one begins.
    pub fn old_notes(&self) -> OldNotes {
        self.voice_groups[0].settings.old_notes()
    }

    /// Seconds a note faded out takes.
    pub fn fade_time(&self) -> f64 {
        self.voice_groups[0].settings.fade_time()
    }

    /// The semitones the pitch wheel bends at its ends.
    pub fn bend_range(&self) -> f32 {
        self.bend_range
    }

    /// Where the mod wheel is until it is moved.
    pub fn wheel_start(&self) -> f32 {
        self.wheel_start
    }

    pub fn note_seed(&self) -> crate::module::NoteSeed {
        self.note_seed
    }

    /// Smart poly glide, and its window.
    pub fn poly_glide(&self) -> PolyGlide {
        self.voice_groups[0].settings.poly_glide()
    }

    /// How many shards the voices are split among, to be run side by side.
    pub fn shards(&self) -> usize {
        self.shards
    }

    /// Poly or mono, and how; and how a mono patch with glide glides.
    pub fn polyphony(&self) -> (Polyphony, Glide) {
        let settings = &self.voice_groups[0].settings;
        (settings.polyphony, settings.glide)
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    /// The output module.
    pub fn output(&self) -> ModuleId {
        self.output
    }

    /// How many samples late the patch's output is: the longest path to the output, counting
    /// each module's latency.
    pub fn latency(&self) -> usize {
        self.latency
    }

    /// How many bytes the patch's state and the scratch for this plan take, as declared by the
    /// modules.
    pub fn memory(&self) -> usize {
        self.memory
    }
}

/// What the audio thread runs itself: the global modules, the rings that are not for every
/// voice, and the buffers of both, with what the per-voice modules are to hear from beyond their
/// voices, made ready.
struct Main {
    modules: Vec<Option<Box<dyn Module>>>,
    rings: Vec<Option<DelayRing>>,
    inputs: Vec<Buffer>,
    outputs: Vec<Buffer>,
    /// For each output buffer, the one value it holds through the span, where it holds one, and
    /// whether that is not what it held the span before.
    steady: Vec<Option<f32>>,
    changed: Vec<bool>,
    /// For each slot, how its outputs are asked whether they stand still, and, for a pure one,
    /// whether all it hears does.
    asking: Vec<Asking>,
    trying: Vec<Asking>,
    /// What a connection brings, while it is being made.
    brought: Buffer,
    /// One voice of it, while the voices are being added.
    one: Buffer,
    /// For each source that arrives at a per-voice module from beyond its voice, and each
    /// channel of the input, what it brings, and the one value that is where it is one.
    prepared: Vec<Buffer>,
    prepared_steady: Vec<Option<f32>>,
    prepared_changed: Vec<bool>,
    /// For each connection by note, each channel, and each voice, what it last heard.
    held: Vec<f32>,
    /// For each slot, whether a global module there gave out a sample that is not finite this
    /// span (section [`Handover::unsound`]).
    unsound: Vec<bool>,
    /// For each slot, whether it stands still this chunk; and for each gate, whether it is
    /// closed (docs/engine/planning.md, section 9).
    still: Vec<bool>,
    closed: Vec<bool>,
}

/// Every so many voices of the patch, with the per-voice modules for them, their buffers, and
/// the rings that are for every voice; run by one task.
pub struct Shard {
    number: usize,
    modules: Vec<Option<Box<dyn Module>>>,
    rings: Vec<Option<DelayRing>>,
    inputs: Vec<Buffer>,
    outputs: Vec<Buffer>,
    /// For each output buffer, the one value it holds through the span, where it holds one, and
    /// whether that is not what it held the span before.
    steady: Vec<Option<f32>>,
    changed: Vec<bool>,
    /// For each slot, how its outputs are asked whether they stand still, and, for a pure one,
    /// how its voices are asked whether all they hear does.
    asking: Vec<Asking>,
    trying: Vec<Asking>,
    /// The voices of a pure module run for a span's first sample, and those run whole, while
    /// they are being found.
    once: [usize; MOST_LANES],
    whole: [usize; MOST_LANES],
    brought: Buffer,
    /// For each group, the shard's own numbers for its sounding voices, rising, in the first
    /// `counts` places, and the note of each of its voices.
    sounding: Vec<[usize; MOST_LANES]>,
    counts: Vec<usize>,
    notes: Vec<[Note; MOST_LANES]>,
    /// For each slot, whether a per-voice module there gave out a sample that is not finite
    /// this span, for a voice sounding.
    unsound: Vec<bool>,
}

impl Shard {
    /// Runs a cycle's program for the shard's sounding voices (`run_ticks`).
    fn run_ticks(
        &mut self,
        plan: &Plan,
        program: &[Tick],
        members: Range<usize>,
        span: (usize, usize),
        rests: &[Rest],
        pace: f32,
    ) {
        let group = plan.slots[members.start].group;
        let Self { modules, rings, inputs, outputs, steady, changed, sounding, counts, notes, unsound, .. } = self;
        let voices = &sounding[group][..counts[group]];
        run_ticks(plan, program, voices, span, modules, inputs, outputs, rings, rests, &notes[group][..], pace, &[]);
        ticked_soundly(plan, members, outputs, steady, changed, voices, span, unsound);
    }

    fn made(&self) -> Made<'_> {
        Made { buffers: &self.outputs, steady: &self.steady, changed: &self.changed }
    }

    /// Takes up which of its voices are sounding, and their notes, from each group's.
    fn hear(&mut self, playing: &Playing<'_>, shards: usize) {
        for (group, heard) in playing.groups.iter().enumerate().take(self.counts.len()) {
            let count = &mut self.counts[group];
            *count = 0;
            for &voice in heard.sounding {
                if voice % shards == self.number {
                    self.sounding[group][*count] = voice / shards;
                    *count += 1;
                }
            }
            // Only as many as the group has: the rest are never read.
            let own_count = heard.notes.len().saturating_sub(self.number).div_ceil(shards);
            for (own, note) in self.notes[group].iter_mut().enumerate().take(own_count) {
                *note = heard.notes[self.number + own * shards];
            }
        }
    }

    /// How many voices it has sounding, in every group.
    fn busy(&self) -> bool {
        self.counts.iter().any(|&count| count > 0)
    }
}

/// For each place in a handover's state, where what belongs there is to be found in the
/// handover before: for the modules, which are in the same place of the audio thread's or of
/// every shard's; the audio thread's rings; and every shard's rings.
pub(crate) struct Carried {
    modules: Vec<Option<usize>>,
    rings: Vec<Option<usize>>,
    voiced: Vec<Option<usize>>,
    /// For each slot, the slot of the same module and half in the handover before, whether or
    /// not the module itself is carried: when it was last found unsound goes with it, so that a
    /// module built anew for being unsound and unsound again at once is not told of twice in a
    /// second.
    told: Vec<Option<usize>>,
}

/// What is being played, as the engine tells it to a handover: each group's voices, in the
/// plan's order of the groups, and what is the patch's.
pub(crate) struct Playing<'a> {
    pub(crate) groups: &'a [GroupPlaying<'a>],
    /// The note of a global module's one voice.
    pub(crate) global: &'a [Note; 1],
    pub(crate) macros: &'a [f32; MACROS],
    pub(crate) midi: &'a [f32; MIDI_CONTROLS],
    /// The host's tempo over [`SYNC_TEMPO`](crate::module::SYNC_TEMPO), which synced inputs follow.
    pub(crate) pace: f32,
    /// Where the host's song is, and the sample of the stream the span begins at.
    pub(crate) transport: crate::module::Transport,
    pub(crate) now: u64,
    /// The keys held, by MIDI notes' channels, and every key's note.
    pub(crate) keys_held: &'a [usize],
    pub(crate) keys: &'a [Note],
    /// What the host sends in.
    pub(crate) host_input: crate::module::HostInput<'a>,
}

/// What one group's voices are playing.
#[derive(Clone, Copy)]
pub(crate) struct GroupPlaying<'a> {
    /// The numbers of the voices that are sounding, rising.
    pub(crate) sounding: &'a [usize],
    /// The sounding voice whose note began last, or nothing where none sounds.
    pub(crate) newest: &'a [usize],
    /// The note of every voice, sounding or not.
    pub(crate) notes: &'a [Note],
    /// For every voice, how many samples into its fade it was at the span's start, if it is
    /// fading; and how long a fade is.
    pub(crate) fades: &'a [Option<u32>],
    pub(crate) fade_length: u32,
    /// For every voice, whether its note still holds the channel it came by, at the source of
    /// its notes (docs/engine/voices.md, section 2.3).
    pub(crate) owns: &'a [bool],
    /// For a stack's channels, the source's channel each carries, its block being its note's
    /// lane (engine/src/modules/notes/stack.rs).
    pub(crate) stacked: &'a [u16],
}

/// What the editing side gives the audio side after an edit.
pub struct Handover {
    plan: Plan,
    main: Main,
    shards: Vec<Shard>,
    carried: Carried,
    /// Where each input port rests, place for place with the plan's ports: state, set while the
    /// patch plays, and carried from handover to handover.
    rests: Vec<Rest>,
    /// The ports whose rests have moved since their buffers, if they hear nothing else, were
    /// last filled; and how many there are.
    unsettled: Vec<bool>,
    settling: usize,
    /// For each slot, the sample of the stream at which its module was last found unsound and
    /// told of, if it ever was.
    unsound_at: Vec<Option<u64>>,
}

/// How long after a module is found unsound it is not told of again: a second.
const UNSOUND_HOLD_SECONDS: f64 = 1.0;

fn installed<T: ?Sized>(place: &mut Option<Box<T>>) -> &mut T {
    place.as_deref_mut().expect("a handover is run only once it is installed")
}

impl Handover {
    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// Tells the modules which outputs `taps` hear, beside those connections hear, so that they
    /// write them: a module may leave an output nothing hears unwritten.
    pub fn listen(&mut self, taps: &[Tapped]) {
        let plan = &mut self.plan;
        plan.listened.copy_from_slice(&plan.connected);
        plan.tapped.fill(false);
        for &tapped in taps {
            let module = match tapped {
                Tapped::Input(end) | Tapped::Output(end) => end.module,
            };
            for (place, slot) in plan.slots.iter().enumerate().filter(|(_, slot)| slot.module == module) {
                plan.tapped[place] = true;
                let Tapped::Output(end) = tapped else { continue };
                if let Some(at) = slot.document_outputs.iter().position(|&index| index == Some(end.port)) {
                    plan.listened[slot.heard.start + at] = true;
                }
            }
        }
    }

    /// Moves into this handover the state it carries over from the handover before.
    pub(crate) fn carry_from(&mut self, before: &mut Handover) {
        for (place, &from) in self.carried.modules.iter().enumerate() {
            let Some(from) = from else { continue };
            // A module that has become per voice, or global, is carried over only where there is
            // one shard, and goes from the one side to the other.
            let per_voice = self.plan.slots[place].per_voice;
            let wherever = std::iter::once(&mut before.main.modules[from])
                .chain(before.shards.iter_mut().map(|was| &mut was.modules[from]));
            let was_still = before.main.still[from];
            for (index, module) in wherever.enumerate() {
                let Some(mut module) = module.take() else { continue };
                // A new plan begins with nothing standing still: what stood still is heard again.
                if was_still {
                    module.forget();
                }
                let shard = index.saturating_sub(1);
                if per_voice {
                    self.shards[shard].modules[place] = Some(module);
                } else {
                    self.main.modules[place] = Some(module);
                }
            }
        }
        // A rest goes on as it was, moving or not, unless the edit set it elsewhere.
        for (place, &from) in self.carried.modules.iter().enumerate() {
            let Some(from) = from else { continue };
            let now = self.plan.slots[place].ports.clone();
            let was = before.plan.slots[from].ports.clone();
            for (port, old) in now.zip(was) {
                if before.rests[old].target() == self.rests[port].target() {
                    self.rests[port] = before.rests[old];
                    self.unsettled[port] = before.unsettled[old];
                }
            }
        }
        self.settling = self.unsettled.iter().filter(|&&unsettled| unsettled).count();
        for (place, &from) in self.carried.told.iter().enumerate() {
            if let Some(from) = from {
                self.unsound_at[place] = before.unsound_at[from];
            }
        }
        for (place, &from) in self.carried.rings.iter().enumerate() {
            if let Some(from) = from {
                self.main.rings[place] = before.main.rings[from].take();
            }
        }
        for (place, &from) in self.carried.voiced.iter().enumerate() {
            if let Some(from) = from {
                for (shard, was) in self.shards.iter_mut().zip(&mut before.shards) {
                    shard.rings[place] = was.rings[from].take();
                }
            }
        }
    }

    /// The samples most lately given to the output, left and right.
    pub(crate) fn heard(&self, span: usize) -> [&[f32]; 2] {
        [0, 1].map(|channel| &self.main.inputs[self.plan.heard + channel][..span])
    }

    /// Where a tapped port's buffers are, or nothing where the patch has no such port.
    pub(crate) fn tap_place(&self, tapped: Tapped) -> Option<TapPlace> {
        let (end, input) = match tapped {
            Tapped::Input(end) => (end, true),
            Tapped::Output(end) => (end, false),
        };
        self.plan.slots.iter().find_map(|slot| {
            if slot.module != end.module {
                return None;
            }
            let (first, channels) = if input {
                let at = slot.document_ports.iter().position(|&index| index == Some(end.port))?;
                let port = &self.plan.ports[slot.ports.start + at];
                (port.first, port.base)
            } else {
                let at = slot.document_outputs.iter().position(|&index| index == Some(end.port))?;
                let firsts = &self.plan.firsts[slot.output_firsts.clone()];
                let next = firsts.get(at + 1).copied().unwrap_or(slot.outputs.len());
                (slot.outputs.start + firsts[at], (next - firsts[at]) / slot.voices / slot.phases)
            };
            // Within an oversampled flow, a tap hears the first of the zone's samples within each
            // of the host's: its first phase.
            Some(TapPlace { per_voice: slot.per_voice, group: slot.group, input, first, channels, voices: slot.voices })
        })
    }

    /// One channel of a tapped port over the span just run, for a voice of its group, or for a
    /// global module its one voice, whatever `voice` is.
    pub(crate) fn tapped(&self, place: TapPlace, voice: usize, channel: usize, span: usize) -> &[f32] {
        let (inputs, outputs, own) = if place.per_voice {
            let shards = self.plan.shards;
            let shard = &self.shards[voice % shards];
            (&shard.inputs, &shard.outputs, voice / shards)
        } else {
            (&self.main.inputs, &self.main.outputs, 0)
        };
        let buffers = if place.input { inputs } else { outputs };
        &buffers[place.first + channel * place.voices + own][..span]
    }

    /// A key has been pressed at sample `now`, and the voice of `group` is to play it;
    /// `time_seed` is the engine's, for what draws by time. The global modules are told of the
    /// notes of the patch's own group, 0, alone.
    pub(crate) fn note_on(&mut self, group: usize, voice: usize, first: bool, now: u64, time_seed: u64) {
        let shards = self.plan.shards;
        let (shard, own) = (&mut self.shards[voice % shards], voice / shards);
        let globals = group == 0 && !self.plan.root_cabled();
        for (place, slot) in self.plan.slots.iter().enumerate() {
            if slot.per_voice {
                if slot.group == group {
                    let time_seed = Numbering::time_seed(time_seed, slot.module.copy());
                    installed(&mut shard.modules[place]).note_on_at(own, first, now, time_seed);
                    // What the voice's modules held through the spans before was the last note's.
                    forget_steady(
                        &mut shard.steady[slot.outputs.clone()],
                        &mut shard.changed[slot.outputs.clone()],
                        &self.plan.firsts[slot.output_firsts.clone()],
                        slot.voices,
                        own,
                    );
                }
            } else if globals {
                let time_seed = Numbering::time_seed(time_seed, slot.module.copy());
                installed(&mut self.main.modules[place]).note_on_at(0, first, now, time_seed);
            }
        }
        for rings in self.plan.voiced_rings.iter().filter(|rings| rings.group == group) {
            for channel in 0..rings.channels {
                let ring = rings.first + channel * rings.voices + own;
                ring_of(&mut shard.rings, ring).restart();
            }
        }
        // What a voice heard by note, and what was on its way to it, was its note before's.
        for &(by_note, ring, channels) in self.plan.by_notes.iter().filter(|(by_note, ..)| by_note.group == group) {
            for channel in 0..channels {
                self.main.held[by_note.held + by_note.at(channel, voice)] = 0.0;
                if let Some(ring) = ring {
                    ring_of(&mut self.main.rings, ring + by_note.at(channel, voice)).restart();
                }
            }
        }
    }

    /// A key has been pressed, where the patch's own group plays its cables' notes: the global
    /// modules are told of the keys, as they come, in place of its notes.
    pub(crate) fn key_on(&mut self, first: bool, now: u64, time_seed: u64) {
        if !self.plan.root_cabled() {
            return;
        }
        for (place, slot) in self.plan.slots.iter().enumerate() {
            if !slot.per_voice {
                let time_seed = Numbering::time_seed(time_seed, slot.module.copy());
                installed(&mut self.main.modules[place]).note_on_at(0, first, now, time_seed);
            }
        }
    }

    /// The voice's note has moved to another key, legato, without a new note.
    pub(crate) fn note_moved(&mut self, group: usize, voice: usize) {
        let shards = self.plan.shards;
        let (shard, own) = (&mut self.shards[voice % shards], voice / shards);
        let globals = group == 0 && !self.plan.root_cabled();
        for (place, slot) in self.plan.slots.iter().enumerate() {
            if slot.per_voice {
                if slot.group == group {
                    installed(&mut shard.modules[place]).note_moved(own);
                }
            } else if globals {
                installed(&mut self.main.modules[place]).note_moved(0);
            }
        }
    }

    /// The voice has been let go, and what rings in its modules is to be stilled.
    pub(crate) fn voice_ended(&mut self, group: usize, voice: usize) {
        let shards = self.plan.shards;
        let (shard, own) = (&mut self.shards[voice % shards], voice / shards);
        for (place, slot) in self.plan.slots.iter().enumerate() {
            if slot.per_voice && slot.group == group {
                installed(&mut shard.modules[place]).voice_ended(own);
            }
        }
    }

    /// Sets where an input rests, from the next sample: it moves there in a straight line over
    /// [`REST_GLIDE_SECONDS`](crate::module::REST_GLIDE_SECONDS). Says whether the patch has the
    /// input.
    pub(crate) fn set_rest(&mut self, input: End, value: f32) -> bool {
        // Every copy of a stacked module rests where the module does (engine/src/grouped.rs).
        for at in 0..self.plan.copies.len() {
            let (of, copy) = self.plan.copies[at];
            if of == input.module {
                self.set_one_rest(copy.port(input.port), value);
            }
        }
        self.set_one_rest(input, value)
    }

    fn set_one_rest(&mut self, input: End, value: f32) -> bool {
        let input =
            self.plan.aliases.iter().find(|(at, _)| *at == (input.module, input.port)).map_or(input, |&(_, to)| to);
        let Some(port) = self.plan.slots.iter().find_map(|slot| {
            (slot.module == input.module)
                .then(|| slot.document_ports.iter().position(|&index| index == Some(input.port)))
                .flatten()
                .map(|place| slot.ports.start + place)
        }) else {
            return false;
        };
        let length = if self.plan.ports[port].steps { 1 } else { rest_glide_samples(self.plan.sample_rate) };
        self.rests[port].set(value, length);
        if !std::mem::replace(&mut self.unsettled[port], true) {
            self.settling += 1;
        }
        // And whatever rests where it does.
        for at in 0..self.plan.mirrors.len() {
            let (of, port) = self.plan.mirrors[at];
            if of == (input.module, input.port) {
                self.rests[port].set(value, length);
                if !std::mem::replace(&mut self.unsettled[port], true) {
                    self.settling += 1;
                }
            }
        }
        self.tell_rest(input.module, input.port, value);
        true
    }

    /// Gives every body of a module a sample in place of the one it plays
    /// ([`Module::take_sample`]), and says whether the plan has the module.
    pub(crate) fn set_sample(
        &mut self,
        module: ModuleId,
        sample: &std::sync::Arc<calmsynth_dsp::sample::Prepared>,
        was: &mut dyn FnMut(std::sync::Arc<calmsynth_dsp::sample::Prepared>),
    ) -> bool {
        let mut found = false;
        for (place, slot) in self.plan.slots.iter().enumerate() {
            if slot.module != module {
                continue;
            }
            found = true;
            if let Some(body) = self.main.modules.get_mut(place).and_then(Option::as_deref_mut) {
                body.take_sample(sample, was);
            }
            for shard in &mut self.shards {
                if let Some(body) = shard.modules.get_mut(place).and_then(Option::as_deref_mut) {
                    body.take_sample(sample, was);
                }
            }
        }
        found
    }

    /// Tells the module's bodies that play for all voices where one of its inputs rests
    /// ([`Module::rest_moved`]).
    fn tell_rest(&mut self, module: ModuleId, port: usize, value: f32) {
        for (place, slot) in self.plan.slots.iter().enumerate() {
            if slot.module == module && !slot.per_voice {
                installed(&mut self.main.modules[place]).rest_moved(port, value);
            }
        }
    }

    /// Tells every module's bodies that play for all voices where each of its inputs rests, as
    /// a plan begins to run: where each is going, as the patch or what came before has it.
    pub(crate) fn tell_rests(&mut self) {
        for place in 0..self.plan.slots.len() {
            let module = self.plan.slots[place].module;
            let ports = self.plan.slots[place].ports.clone();
            for (at, index) in ports.enumerate() {
                if let Some(port) = self.plan.slots[place].document_ports[at] {
                    let value = self.rests[index].target();
                    self.tell_rest(module, port, value);
                }
            }
        }
    }

    /// Fills the buffers of every input that hears its rest and nothing else, where its rest has
    /// moved, for the whole chunk from the span beginning now: the one after it arrives fills
    /// them with where it arrived, and they are left alone again.
    fn settle(&mut self) {
        if self.settling == 0 {
            return;
        }
        let Self { plan, main, shards, rests, unsettled, settling, .. } = self;
        for slot in &plan.slots {
            for index in slot.ports.clone() {
                if !unsettled[index] {
                    continue;
                }
                let (port, rest) = (&plan.ports[index], &rests[index]);
                if port.is_constant() {
                    let buffers = port.channels * slot.voices;
                    let fill = |inputs: &mut [Buffer]| {
                        for buffer in &mut inputs[port.first..port.first + buffers] {
                            for (at, sample) in buffer.iter_mut().enumerate() {
                                *sample = rest.ahead(at);
                            }
                        }
                    };
                    if slot.per_voice {
                        shards.iter_mut().for_each(|shard| fill(&mut shard.inputs));
                    } else {
                        fill(&mut main.inputs);
                    }
                }
                if !rest.moving() {
                    unsettled[index] = false;
                    *settling -= 1;
                }
            }
        }
    }

    /// Moves every moving rest on by a span.
    fn advance_rests(&mut self, span: usize) {
        if self.settling == 0 {
            return;
        }
        for (rest, &unsettled) in self.rests.iter_mut().zip(&self.unsettled) {
            if unsettled {
                rest.advance(span);
            }
        }
    }

    /// Hands every module's reports to `out`, with the module each is from, whether it is per
    /// voice, and its group; a per-voice module's are asked for shard by shard.
    pub(crate) fn report(&mut self, out: &mut dyn FnMut(ModuleId, bool, usize, Report)) {
        for &place in &self.plan.reporters {
            let slot = &self.plan.slots[place];
            let (module, per_voice, group) = (slot.module, slot.per_voice, slot.group);
            // A hidden copy of a stacked module tells nothing: the module itself, the first, does.
            let mut hand_on = |report| {
                if module.copy() == 0 {
                    out(module, per_voice, group, report);
                }
            };
            if per_voice {
                for shard in &mut self.shards {
                    installed(&mut shard.modules[place]).report(&mut hand_on);
                }
            } else {
                installed(&mut self.main.modules[place]).report(&mut hand_on);
            }
        }
    }

    /// The modules found unsound this span: one that gave out a sample that is not finite, in
    /// any output, for any voice sounding, at the span's last sample, which a state that has
    /// become not a number shows at once. Each is told of once, and not again within
    /// [`UNSOUND_HOLD_SECONDS`] of the stream, at `now`, so that a module nobody builds anew is
    /// told of once a second and not once a span. The flags are cleared. Nothing is allocated.
    pub(crate) fn unsound(&mut self, now: u64, out: &mut dyn FnMut(ModuleId)) {
        let hold = (UNSOUND_HOLD_SECONDS * self.plan.sample_rate) as u64;
        for slot in 0..self.plan.slots.len() {
            let mut found = std::mem::take(&mut self.main.unsound[slot]);
            for shard in &mut self.shards {
                found |= std::mem::take(&mut shard.unsound[slot]);
            }
            if !found {
                continue;
            }
            if let Some(since) = self.unsound_at[slot] {
                if now.saturating_sub(since) < hold {
                    continue;
                }
            }
            self.unsound_at[slot] = Some(now);
            out(self.plan.slots[slot].module);
        }
    }

    /// Whether any module has more to say for the voice of `group`.
    pub(crate) fn holds(&self, group: usize, voice: usize) -> bool {
        let shards = self.plan.shards;
        let (shard, own) = (&self.shards[voice % shards], voice / shards);
        let modules = self.plan.slots.iter().zip(&shard.modules).zip(&self.main.still);
        // A module standing still holds no voice: nothing hears it.
        modules.into_iter().any(|((slot, module), &still)| {
            slot.per_voice
                && slot.group == group
                && !still
                && module.as_ref().expect("a handover is run only once it is installed").holds(own)
        })
    }

    /// Whether any module but a chain of partials holds the voice of `group` of its own accord
    /// (`Note::held`).
    pub(crate) fn held_apart(&self, group: usize, voice: usize) -> bool {
        let shards = self.plan.shards;
        let (shard, own) = (&self.shards[voice % shards], voice / shards);
        let modules = self.plan.slots.iter().zip(&shard.modules).zip(&self.main.still);
        modules.into_iter().any(|((slot, module), &still)| {
            slot.per_voice
                && slot.group == group
                && !still
                && module.as_ref().expect("a handover is run only once it is installed").holds_of_itself(own)
        })
    }

    /// A chunk begins (docs/engine/planning.md, section 9): the modules that ask are told, and
    /// what stands still for the chunk is settled, the last in the run order first; a module
    /// heard again forgets what it held.
    pub(crate) fn begin_chunk(&mut self) {
        let Self { plan, main, shards, rests, .. } = self;
        for &slot in &plan.chunked {
            if plan.slots[slot].per_voice {
                for shard in shards.iter_mut() {
                    installed(&mut shard.modules[slot]).chunk_begins();
                }
            } else {
                installed(&mut main.modules[slot]).chunk_begins();
            }
        }
        if plan.stills.is_empty() {
            return;
        }
        for (closed, gate) in main.closed.iter_mut().zip(&plan.gates) {
            *closed = gate.closed(rests, installed(&mut main.modules[gate.choice]).held(gate.port));
        }
        for still in &plan.stills {
            let now = plan.onward[still.onward.clone()].iter().all(|onward| {
                main.still[onward.to] || plan.gated[onward.gates.clone()].iter().any(|&gate| main.closed[gate])
            });
            if std::mem::replace(&mut main.still[still.slot], now) && !now {
                if plan.slots[still.slot].per_voice {
                    for shard in shards.iter_mut() {
                        installed(&mut shard.modules[still.slot]).forget();
                    }
                } else {
                    installed(&mut main.modules[still.slot]).forget();
                }
            }
        }
    }

    /// How many modules stand still this chunk, for tests.
    #[doc(hidden)]
    pub fn standing_still(&self) -> usize {
        self.main.still.iter().filter(|&&still| still).count()
    }

    /// Advances every module by one span of between 1 and [`CHUNK`] samples, the phases that
    /// may be run side by side by `parallel`.
    pub(crate) fn run(&mut self, span: usize, playing: &Playing<'_>, parallel: &dyn Parallel) {
        self.settle();
        let phases = 0..self.plan.phases.len();
        self.run_phases(phases, 0, span, playing, parallel);
        self.advance_rests(span);
    }

    /// The groups that play the notes their cables bring (docs/ideas.md, section 2.4).
    pub(crate) fn cabled(&self) -> &[Cabled] {
        &self.plan.cabled
    }

    /// Advances what runs before any group that plays its cables' notes finds them, over the
    /// whole span: the first of the three parts of a span of such a plan, the second being what
    /// runs after, in pieces, and the third [`Handover::end_span`].
    pub(crate) fn run_before(&mut self, span: usize, playing: &Playing<'_>, parallel: &dyn Parallel) {
        self.settle();
        let phases = 0..self.plan.split_phase;
        self.run_phases(phases, 0, span, playing, parallel);
    }

    /// Advances what runs after the groups that play their cables' notes have found them, over
    /// the samples `from..to` of the span.
    pub(crate) fn run_after(&mut self, from: usize, to: usize, playing: &Playing<'_>, parallel: &dyn Parallel) {
        let phases = self.plan.split_phase..self.plan.phases.len();
        self.run_phases(phases, from, to, playing, parallel);
    }

    /// Ends a span run in parts.
    pub(crate) fn end_span(&mut self, span: usize) {
        self.advance_rests(span);
    }

    /// What a cabled group's cable `part` (pitch, gate, velocity, pressure) brings on channel
    /// `lane` at sample `at` of the span; none where that part is not connected.
    /// A stereo output brings both its channels, halved, as into any input of one channel.
    pub(crate) fn cable(&self, cabled: usize, part: usize, lane: usize, at: usize) -> Option<f32> {
        let tap = self.plan.cabled[cabled].taps[part]?;
        let shards = self.plan.shards;
        let (shard, own) = (&self.shards[lane % shards], lane / shards);
        let of = |channel: usize| {
            let buffer = tap.first + channel * tap.voices + own;
            shard.steady[buffer].unwrap_or(shard.outputs[buffer][at])
        };
        Some(if tap.channels == 1 { of(0) } else { (of(0) + of(1)) * 0.5 })
    }

    /// What the gate of the source whose channels are group `group` gave on channel `lane` at
    /// sample `at` of the span just run; nothing where the group is no source's channels, or
    /// its source has no gate.
    pub(crate) fn source_gate(&self, group: usize, lane: usize, at: usize) -> Option<f32> {
        let tap = (*self.plan.source_gates.get(group)?)?;
        let shards = self.plan.shards;
        let (shard, own) = (&self.shards[lane % shards], lane / shards);
        let buffer = tap.first + own;
        Some(shard.steady[buffer].unwrap_or(shard.outputs[buffer][at]))
    }

    /// Runs the phases `phases` over the samples `from..to` of the span.
    fn run_phases(
        &mut self,
        phases: Range<usize>,
        from: usize,
        to: usize,
        playing: &Playing<'_>,
        parallel: &dyn Parallel,
    ) {
        let Self { plan, main, shards, rests, .. } = self;
        let rests = &rests[..];
        for shard in shards.iter_mut() {
            shard.hear(playing, plan.shards);
        }
        for phase in &plan.phases[phases] {
            if !phase.side_by_side {
                for group in &plan.groups[phase.groups.clone()] {
                    if group.one_sample_at_a_time {
                        for slot in group.slots.clone() {
                            step_here(plan, slot, from, to, main, shards, playing, rests, Step::FromOutside);
                        }
                        // A program here is of modules for all voices (`Planner`).
                        if let Some(program) = program_of(plan, group) {
                            ready_sums(plan, group.slots.clone(), (from, to), main, shards, playing);
                            let Main { modules, rings, inputs, outputs, steady, changed, unsound, prepared, .. } =
                                &mut *main;
                            run_ticks(
                                plan,
                                program,
                                &[0],
                                (from, to),
                                modules,
                                inputs,
                                outputs,
                                rings,
                                rests,
                                playing.global,
                                playing.pace,
                                prepared,
                            );
                            ticked_soundly(
                                plan,
                                group.slots.clone(),
                                outputs,
                                steady,
                                changed,
                                &[0],
                                (from, to),
                                unsound,
                            );
                            continue;
                        }
                        for sample in from..to {
                            for slot in group.slots.clone() {
                                step_here(
                                    plan,
                                    slot,
                                    sample,
                                    sample + 1,
                                    main,
                                    shards,
                                    playing,
                                    rests,
                                    Step::WithinCycle,
                                );
                            }
                        }
                    } else {
                        for slot in group.slots.clone() {
                            step_here(plan, slot, from, to, main, shards, playing, rests, Step::Whole);
                        }
                    }
                }
                continue;
            }
            let groups = &plan.groups[phase.groups.clone()];
            let slots = groups[0].slots.start..groups[groups.len() - 1].slots.end;
            for slot in slots.clone() {
                prepare(plan, slot, from, to, main, shards, playing, Step::Whole);
            }
            let prepared =
                Made { buffers: &main.prepared, steady: &main.prepared_steady, changed: &main.prepared_changed };
            let (given, still) = (Given::of(playing), &main.still[..]);
            // Shards are worked side by side only where more than one has a voice sounding:
            // asking the host's threads costs their waking, which in silence was the whole of
            // a block and more, four times over now and then (docs/engine/performance.md, section 5). Each shard is
            // worked alike either way, so the samples are the same.
            let busy = shards.iter().filter(|shard| shard.busy()).count();
            let parallel: &dyn Parallel = if busy > 1 { parallel } else { &Serial };
            parallel.each(shards, &|shard| {
                for group in groups {
                    if group.one_sample_at_a_time {
                        for slot in group.slots.clone() {
                            step_voices(
                                plan,
                                slot,
                                from,
                                to,
                                shard,
                                prepared,
                                given,
                                rests,
                                Step::FromOutside,
                                still[slot],
                            );
                        }
                        if let Some(program) = program_of(plan, group) {
                            shard.run_ticks(plan, program, group.slots.clone(), (from, to), rests, given.pace);
                            continue;
                        }
                        for sample in from..to {
                            for slot in group.slots.clone() {
                                step_voices(
                                    plan,
                                    slot,
                                    sample,
                                    sample + 1,
                                    shard,
                                    prepared,
                                    given,
                                    rests,
                                    Step::WithinCycle,
                                    still[slot],
                                );
                            }
                        }
                    } else {
                        for slot in group.slots.clone() {
                            step_voices(plan, slot, from, to, shard, prepared, given, rests, Step::Whole, still[slot]);
                        }
                    }
                }
            });
            for slot in slots {
                finish(plan, slot, from, to, main, shards, playing);
            }
        }
    }
}

/// Advances one module over the samples `from..to` of the span on the audio thread: a global
/// one, or a per-voice one in every shard in turn, with what it hears from beyond its voices
/// made ready before and what it gives beyond them added up after.
fn step_here(
    plan: &Plan,
    slot: usize,
    from: usize,
    to: usize,
    main: &mut Main,
    shards: &mut [Shard],
    playing: &Playing<'_>,
    rests: &[Rest],
    step: Step,
) {
    if plan.slots[slot].per_voice {
        prepare(plan, slot, from, to, main, shards, playing, step);
        let still = main.still[slot];
        for shard in shards.iter_mut() {
            let prepared =
                Made { buffers: &main.prepared, steady: &main.prepared_steady, changed: &main.prepared_changed };
            step_voices(plan, slot, from, to, shard, prepared, Given::of(playing), rests, step, still);
        }
        if step.advances() {
            finish(plan, slot, from, to, main, shards, playing);
        }
    } else {
        step_global(plan, slot, from, to, main, shards, playing, rests, step);
    }
}

/// Makes ready what a per-voice module hears from beyond its voices over `from..to`: from a
/// global module, or from the voices added together, straight or by way of a ring.
fn prepare(
    plan: &Plan,
    slot: usize,
    from: usize,
    to: usize,
    main: &mut Main,
    shards: &[Shard],
    playing: &Playing<'_>,
    step: Step,
) {
    let Main { rings, outputs, steady, one, changed, prepared, prepared_steady, prepared_changed, held, .. } = main;
    let made = Made { buffers: outputs, steady, changed };
    // What a prepared buffer holds now, and whether that is new.
    let mut settle_ready = |at: usize, now: Option<f32>| {
        prepared_changed[at] = now.is_none() || prepared_steady[at].map(f32::to_bits) != now.map(f32::to_bits);
        prepared_steady[at] = now;
    };
    let one = &mut one[from..to];
    for &live in &plan.live[plan.slots[slot].live.clone()] {
        let port = &plan.ports[live];
        if !step.takes(port) {
            continue;
        }
        for (index, source) in plan.sources[port.sources.clone()].iter().enumerate() {
            if source.across == Across::Level {
                continue;
            }
            if let Some(block) = source.block {
                // Each of the stack's channels carrying a note of this block hears the source's
                // channel it carries; every other, nothing.
                let voices = &playing.groups[block.group];
                for channel in (0..port.channels).filter(|&channel| source.reaches(channel)) {
                    for &voice in voices.sounding {
                        let at = block.prepared + channel * block.running + voice;
                        let ready = &mut prepared[at][from..to];
                        let now = if voices.notes[voice].lane == block.block {
                            let lane = usize::from(voices.stacked[voice]);
                            let (shard, own) = (&shards[lane % plan.shards], lane / plan.shards);
                            source.tap.voice(ready, &shard.outputs, (channel, port.channels), own, from);
                            source.tap.steady(shard.made(), (channel, port.channels), own)
                        } else {
                            ready.fill(0.0);
                            Some(0.0)
                        };
                        settle_ready(at, now);
                    }
                }
                continue;
            }
            if let Some(by_note) = source.by_note {
                let voices = &playing.groups[by_note.group];
                for channel in (0..port.channels).filter(|&channel| source.reaches(channel)) {
                    for &voice in voices.sounding {
                        let at = by_note.at(channel, voice);
                        let ready = &mut prepared[by_note.prepared + at][from..to];
                        let now = match source.ring {
                            Some(ring) if by_note.early => {
                                let last = &mut held[by_note.held + at];
                                by_note_voice(
                                    source.tap,
                                    ready,
                                    last,
                                    shards,
                                    plan.shards,
                                    voices,
                                    voice,
                                    (channel, port.channels),
                                    from,
                                );
                                let ring = ring_of(rings, ring + at);
                                ring.write(ready);
                                ring.read(ready);
                                None
                            }
                            Some(ring) => {
                                ring_of(rings, ring + at).read(ready);
                                None
                            }
                            None => {
                                let last = &mut held[by_note.held + at];
                                by_note_voice(
                                    source.tap,
                                    ready,
                                    last,
                                    shards,
                                    plan.shards,
                                    voices,
                                    voice,
                                    (channel, port.channels),
                                    from,
                                )
                            }
                        };
                        settle_ready(by_note.prepared + at, now);
                    }
                }
                continue;
            }
            let at = port.sources.start + index;
            for channel in (0..port.channels).filter(|&channel| source.reaches(channel)) {
                let ready = &mut prepared[2 * at + channel][from..to];
                let channels = (channel, port.channels);
                let now = match (source.ring, source.across) {
                    (Some(ring), _) => {
                        ring_of(rings, ring + channel).read(ready);
                        None
                    }
                    (None, Across::Spread) => {
                        source.tap.voice(ready, outputs, channels, 0, from);
                        source.tap.steady(made, channels, 0)
                    }
                    (None, across) => {
                        let voices = across.voices(playing, source.tap.group);
                        source.tap.sum_across(ready, one, shards, channels, playing, voices, from);
                        source.tap.steady_across(shards, channels, playing, voices)
                    }
                };
                settle_ready(2 * at + channel, now);
            }
        }
    }
}

/// What one voice of a group hears by note over `from..to`, into `ready`: the channel its note
/// came by, where its note still holds it, `last` then becoming the last of it; or `last`
/// throughout; and the one value it is, where it stands still through the span.
#[allow(clippy::too_many_arguments)]
fn by_note_voice(
    tap: Tap,
    ready: &mut [f32],
    last: &mut f32,
    shards: &[Shard],
    shard_count: usize,
    voices: &GroupPlaying<'_>,
    voice: usize,
    channels: (usize, usize),
    from: usize,
) -> Option<f32> {
    if voices.owns[voice] {
        let lane = usize::from(voices.notes[voice].lane);
        let (shard, own) = (&shards[lane % shard_count], lane / shard_count);
        tap.voice(ready, &shard.outputs, channels, own, from);
        *last = ready[ready.len() - 1];
        tap.steady(shard.made(), channels, own)
    } else {
        ready.fill(*last);
        Some(*last)
    }
}

/// Writes into their rings what a per-voice module gives beyond its voices over `from..to`: the
/// voices added together.
fn finish(plan: &Plan, slot: usize, from: usize, to: usize, main: &mut Main, shards: &[Shard], playing: &Playing<'_>) {
    let Main { rings, brought, one, held, .. } = main;
    let (brought, one) = (&mut brought[from..to], &mut one[from..to]);
    for feed in &plan.feeds[plan.slots[slot].feeds.clone()] {
        if feed.across == Across::Level {
            continue;
        }
        if let Some(by_note) = feed.by_note {
            if by_note.early {
                continue;
            }
            let voices = &playing.groups[by_note.group];
            for channel in (0..feed.channels).filter(|&channel| feed.reaches(channel)) {
                for &voice in voices.sounding {
                    let at = by_note.at(channel, voice);
                    let last = &mut held[by_note.held + at];
                    by_note_voice(
                        feed.tap,
                        brought,
                        last,
                        shards,
                        plan.shards,
                        voices,
                        voice,
                        (channel, feed.channels),
                        from,
                    );
                    ring_of(rings, feed.ring + at).write(brought);
                }
            }
            continue;
        }
        for channel in (0..feed.channels).filter(|&channel| feed.reaches(channel)) {
            let channels = (channel, feed.channels);
            let voices = feed.across.voices(playing, feed.tap.group);
            feed.tap.sum_across(brought, one, shards, channels, playing, voices, from);
            ring_of(rings, feed.ring + channel).write(brought);
        }
    }
}

/// What the host gives every voice alike: the macros, and the tempo's pace.
#[derive(Clone, Copy)]
struct Given<'a> {
    macros: &'a [f32; MACROS],
    midi: &'a [f32; MIDI_CONTROLS],
    pace: f32,
    transport: crate::module::Transport,
    now: u64,
    keys_held: &'a [usize],
    keys: &'a [Note],
    host_input: crate::module::HostInput<'a>,
}

impl<'a> Given<'a> {
    fn of(playing: &Playing<'a>) -> Self {
        Self {
            macros: playing.macros,
            midi: playing.midi,
            pace: playing.pace,
            transport: playing.transport,
            now: playing.now,
            keys_held: playing.keys_held,
            keys: playing.keys,
            host_input: playing.host_input,
        }
    }
}

/// Where one connection into one channel of an input comes from, for one voice.
#[derive(Clone, Copy)]
enum Arriving {
    /// Made ready on the audio thread, in this prepared buffer.
    Prepared(usize),
    /// Through this ring.
    Ring(usize),
    /// Straight from an output on the same side.
    Straight,
}

impl Arriving {
    /// For a per-voice module's voice `voice`, of the shard `number`, which has `voices`.
    fn of(plan: &Plan, source: &Source, at: usize, channel: usize, voice: usize, number: usize, voices: usize) -> Self {
        if let Some(by_note) = source.by_note {
            Self::Prepared(by_note.prepared + by_note.at(channel, voice * plan.shards + number))
        } else if let Some(block) = source.block {
            Self::Prepared(block.prepared + channel * block.running + voice * plan.shards + number)
        } else if source.across != Across::Level {
            Self::Prepared(2 * at + channel)
        } else if let Some(ring) = source.ring {
            Self::Ring(ring + channel * voices + voice)
        } else {
            Self::Straight
        }
    }
}

/// How a module's outputs were made over a span, for [`settle`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ran {
    /// For the span's first sample alone, which each output holds through the span.
    Once,
    /// Over the span, each output then compared for whether it holds one value throughout.
    Compared,
    /// Over the span, and not compared: none is said to stand still.
    Whole,
    /// Over the span or a sample of a cycle, its outputs already said to hold nothing, and
    /// left: those of a module that is not pure and no pure module hears, which are never said
    /// to stand still; and those of one on a cycle, said so once as the span began, when what
    /// the cycle hears from outside it was taken.
    Left,
}

/// Settles, for the voices `voices` of a module just run as `ran` says over `span`, the one
/// value each output buffer holds through the span, where it holds one, and whether that is not
/// what it held the span before; and says whether every output is finite at the span's end. The
/// buffers are the module's outputs, laid out as `firsts` says, a buffer for each voice of each
/// channel of each port. One sample a buffer for soundness, as a state that is not a number
/// stays so. What nothing hears may not have been written, and is said to hold nothing. Says
/// too whether any output stands still.
#[allow(clippy::too_many_arguments)]
fn settle(
    outputs: &mut [Buffer],
    steady: &mut [Option<f32>],
    changed: &mut [bool],
    firsts: &[usize],
    heard: &[bool],
    voices: usize,
    sounding: &[usize],
    (from, to): (usize, usize),
    ran: Ran,
) -> (bool, bool) {
    let (mut sound, mut any) = (true, false);
    for (port, &first) in firsts.iter().enumerate() {
        let end = firsts.get(port + 1).copied().unwrap_or(outputs.len());
        for channel in 0..(end - first) / voices {
            for &voice in sounding {
                let buffer = first + channel * voices + voice;
                if !heard[port] {
                    if ran != Ran::Left && steady[buffer].is_some() {
                        steady[buffer] = None;
                    }
                    continue;
                }
                let samples = &outputs[buffer][from..to];
                sound &= samples[samples.len() - 1].is_finite();
                let now = match ran {
                    Ran::Left => continue,
                    Ran::Once => Some(samples[0]),
                    Ran::Compared if samples.iter().all(|sample| sample.to_bits() == samples[0].to_bits()) => {
                        Some(samples[0])
                    }
                    Ran::Compared | Ran::Whole => None,
                };
                // What stands still is held in every sample of the chunk, so that, kept in a
                // span cut elsewhere, it is there to be read.
                if let Some(value) = now {
                    outputs[buffer].fill(value);
                }
                // Whether a buffer that holds nothing has changed is never asked.
                match now {
                    Some(value) => {
                        any = true;
                        changed[buffer] = steady[buffer].map(f32::to_bits) != Some(value.to_bits());
                        steady[buffer] = now;
                    }
                    None if steady[buffer].is_some() => steady[buffer] = None,
                    None => {}
                }
            }
        }
    }
    (sound, any)
}

/// Whether every output a voice of a module gives that something hears stands still through
/// the span before, so that, hearing nothing new, a pure module may keep it; and if so, says of
/// each that it has not changed.
fn keep(
    steady: &[Option<f32>],
    changed: &mut [bool],
    firsts: &[usize],
    heard: &[bool],
    voices: usize,
    voice: usize,
) -> bool {
    let buffers = |port: usize| {
        let first = firsts[port];
        let end = firsts.get(port + 1).copied().unwrap_or(steady.len());
        (0..(end - first) / voices).map(move |channel| first + channel * voices + voice)
    };
    let kept =
        (0..firsts.len()).filter(|&port| heard[port]).all(|port| buffers(port).all(|buffer| steady[buffer].is_some()));
    if kept {
        for port in (0..firsts.len()).filter(|&port| heard[port]) {
            for buffer in buffers(port) {
                changed[buffer] = false;
            }
        }
    }
    kept
}

/// Says that a voice of a module's outputs hold nothing they held, as a new note begins in it.
fn forget_steady(steady: &mut [Option<f32>], changed: &mut [bool], firsts: &[usize], voices: usize, voice: usize) {
    for (port, &first) in firsts.iter().enumerate() {
        let end = firsts.get(port + 1).copied().unwrap_or(steady.len());
        for channel in 0..(end - first) / voices {
            steady[first + channel * voices + voice] = None;
            changed[first + channel * voices + voice] = true;
        }
    }
}

/// Takes one channel of an input for one voice over the span, as docs/engine/planning.md,
/// section 5.2, has it: the rest, every connection that adds in the order made, the map, every
/// connection that multiplies, and the pace. Where everything it hears stands still through the
/// span, the one value it holds is worked out once, by the same arithmetic in the same order as
/// each sample, and given back, `heard` left unwritten; otherwise `heard` is filled, and nothing
/// is given back. A ring is always read, so that it keeps in step.
#[allow(clippy::too_many_arguments)]
fn take_input(
    plan: &Plan,
    port: &Port,
    rest: &Rest,
    channel: usize,
    (voice, number, voices): (usize, usize, usize),
    heard: &mut [f32],
    from: usize,
    note: &Note,
    pace: f32,
    made: Made<'_>,
    prepared: Made<'_>,
    rings: &mut [Option<DelayRing>],
    brought: &mut [f32],
) -> Option<f32> {
    let to = from + heard.len();
    let mut value = (!rest.moving()).then(|| rest.target());
    if value.is_none() {
        fill_rest(heard, rest, from);
    }
    let mut mapped = false;
    for (index, source) in plan.sources[port.sources.clone()].iter().enumerate() {
        let at = port.sources.start + index;
        if !mapped && at == port.multiplying {
            take_map(port, &mut value, heard, note);
            mapped = true;
        }
        if !source.reaches(channel) {
            continue;
        }
        let arriving = Arriving::of(plan, source, at, channel, voice, number, voices);
        let steady = match arriving {
            Arriving::Prepared(ready) => prepared.steady[ready],
            Arriving::Ring(_) => None,
            Arriving::Straight => source.tap.steady(made, (channel, port.channels), voice),
        };
        match (value, steady) {
            (Some(was), Some(brought)) => value = Some(source.combine(was, brought)),
            (None, Some(brought)) => source.take_up_steady(heard, brought),
            (_, None) => {
                if let Some(was) = value.take() {
                    heard.fill(was);
                }
                match arriving {
                    Arriving::Prepared(ready) => source.take_up(heard, &prepared.buffers[ready][from..to]),
                    Arriving::Ring(ring) => {
                        ring_of(rings, ring).read(brought);
                        source.take_up(heard, brought);
                    }
                    Arriving::Straight => source.tap.take_up_voice(
                        source.combines,
                        heard,
                        made.buffers,
                        (channel, port.channels),
                        voice,
                        from,
                    ),
                }
            }
        }
    }
    if !mapped {
        take_map(port, &mut value, heard, note);
    }
    take_pace(port, &mut value, heard, pace);
    value
}

/// Whether everything a voice of a pure module hears stands still through the span, every
/// connection into it bringing one value, but one through a ring, which may change unseen; and
/// whether, besides, each brings what it brought the span before. Rests are not looked at here.
fn standing(
    plan: &Plan,
    place: &Slot,
    (voice, number): (usize, usize),
    made: Made<'_>,
    prepared: Made<'_>,
) -> (bool, bool) {
    let mut unchanged = true;
    for &live in &plan.live[place.live.clone()] {
        let port = &plan.ports[live];
        for channel in 0..port.channels {
            for (index, source) in plan.sources[port.sources.clone()].iter().enumerate() {
                if !source.reaches(channel) {
                    continue;
                }
                let (still, same) = match Arriving::of(
                    plan,
                    source,
                    port.sources.start + index,
                    channel,
                    voice,
                    number,
                    place.voices,
                ) {
                    Arriving::Prepared(ready) => (prepared.steady[ready].is_some(), !prepared.changed[ready]),
                    Arriving::Ring(_) => (false, false),
                    Arriving::Straight => {
                        let channels = (channel, port.channels);
                        (
                            source.tap.steady(made, channels, voice).is_some(),
                            source.tap.unchanged(made, channels, voice),
                        )
                    }
                };
                if !still {
                    return (false, false);
                }
                unchanged &= same;
            }
        }
    }
    (true, unchanged)
}

/// Takes one channel of an input for one voice through the input's map, once what adds has been
/// added: the one value it holds, or its samples.
fn take_map(port: &Port, value: &mut Option<f32>, heard: &mut [f32], note: &Note) {
    if port.map == Map::Nothing {
        return;
    }
    match value {
        Some(value) => {
            let mut one = [*value];
            port.map.apply(&mut one, note);
            *value = one[0];
        }
        None => port.map.apply(heard, note),
    }
}

/// Brings one channel of an input for one voice to the host's tempo, once it has heard
/// everything else: the one value it holds, or its samples.
fn take_pace(port: &Port, value: &mut Option<f32>, heard: &mut [f32], pace: f32) {
    if port.pace == Pace::Free {
        return;
    }
    let factor = port.pace.factor(pace);
    match value {
        Some(value) => *value *= factor,
        None => {
            for sample in heard {
                *sample *= factor;
            }
        }
    }
}

/// Takes the inputs of a per-voice module a port at a time for the voices `voices`, as section
/// 5.2 of docs/engine/planning.md has it, every sample: the way for voices that do not stand
/// still, the buffers of a port's voices lying side by side.
#[allow(clippy::too_many_arguments)]
fn take_ports(
    plan: &Plan,
    place: &Slot,
    voices: &[usize],
    (from, to): (usize, usize),
    step: Step,
    rests: &[Rest],
    inputs: &mut [Buffer],
    made: Made<'_>,
    prepared: Made<'_>,
    rings: &mut [Option<DelayRing>],
    brought: &mut [f32],
    notes: &[Note],
    (number, pace): (usize, f32),
) {
    for &live in &plan.live[place.live.clone()] {
        let (port, rest) = (&plan.ports[live], &rests[live]);
        if !step.takes(port) {
            continue;
        }
        // One connection that adds, voice for voice, straight from where it was made, into a
        // still rest with no map, no pace, and nothing multiplying: the rest and what it brings
        // added in one pass, which is the rest filled in and the connection added to it, to the
        // bit, and half the passes over the port's buffers.
        let lone = (port.sources.len() == 1
            && port.multiplying == port.sources.end
            && port.map == Map::Nothing
            && port.pace == Pace::Free
            && !rest.moving())
        .then(|| &plan.sources[port.sources.start])
        .filter(|source| {
            source.across == Across::Level
                && source.ring.is_none()
                && source.by_note.is_none()
                && source.block.is_none()
                && source.combines == Combines::Adds
        });
        for channel in 0..port.channels {
            let first = port.first + channel * place.voices;
            if let Some(source) = lone.filter(|source| source.reaches(channel)) {
                let resting = rest.target();
                for &voice in voices {
                    let heard = &mut inputs[first + voice][from..to];
                    source.tap.rest_and_voice(resting, heard, made.buffers, (channel, port.channels), voice, from);
                }
                continue;
            }
            for &voice in voices {
                fill_rest(&mut inputs[first + voice][from..to], rest, from);
            }
            let mut mapped = false;
            for (index, source) in plan.sources[port.sources.clone()].iter().enumerate() {
                let at = port.sources.start + index;
                if !mapped && at == port.multiplying {
                    port.take_through_map(inputs, first, voices, notes, from..to, rest);
                    mapped = true;
                }
                if !source.reaches(channel) {
                    continue;
                }
                if let Some(by_note) = source.by_note {
                    for &voice in voices {
                        let ready = &prepared.buffers
                            [by_note.prepared + by_note.at(channel, voice * plan.shards + number)]
                            [from..to];
                        source.take_up(&mut inputs[first + voice][from..to], ready);
                    }
                    continue;
                }
                if let Some(block) = source.block {
                    for &voice in voices {
                        let ready = &prepared.buffers
                            [block.prepared + channel * block.running + voice * plan.shards + number]
                            [from..to];
                        source.take_up(&mut inputs[first + voice][from..to], ready);
                    }
                    continue;
                }
                if source.across != Across::Level {
                    let ready = &prepared.buffers[2 * at + channel][from..to];
                    for &voice in voices {
                        source.take_up(&mut inputs[first + voice][from..to], ready);
                    }
                    continue;
                }
                for &voice in voices {
                    let heard = &mut inputs[first + voice][from..to];
                    match source.ring {
                        Some(ring) => {
                            let ring = ring + channel * place.voices + voice;
                            ring_of(rings, ring).read(brought);
                            source.take_up(heard, brought);
                        }
                        // Straight from where it was made into where it is heard.
                        None => source.tap.take_up_voice(
                            source.combines,
                            heard,
                            made.buffers,
                            (channel, port.channels),
                            voice,
                            from,
                        ),
                    }
                }
            }
            if !mapped {
                port.take_through_map(inputs, first, voices, notes, from..to, rest);
            }
            port.take_pace(inputs, first, voices, from..to, pace);
        }
    }
}

/// How a module that is heard by a pure one is asked whether its outputs stand still: after
/// each span, unless the last asking found nothing standing still, after which it waits 1, 3,
/// 7, and at most 15 spans before asking again. Not asking says nothing stands still, which
/// costs speed and never a sample.
#[derive(Clone, Copy, Default)]
struct Asking {
    wait: u8,
    misses: u8,
}

impl Asking {
    /// Whether to ask after this span.
    fn now(&mut self) -> bool {
        if self.wait > 0 {
            self.wait -= 1;
            return false;
        }
        true
    }

    /// What the asking found.
    fn found(&mut self, any: bool) {
        if any {
            self.misses = 0;
        } else {
            self.misses = (self.misses + 1).min(4);
            self.wait = (1u8 << self.misses) - 1;
        }
    }
}

/// Advances a per-voice module over the samples `from..to` of the span, for a shard's sounding
/// voices.
#[allow(clippy::too_many_arguments)]
fn step_voices(
    plan: &Plan,
    slot: usize,
    from: usize,
    to: usize,
    shard: &mut Shard,
    prepared: Made<'_>,
    given: Given<'_>,
    rests: &[Rest],
    step: Step,
    still: bool,
) {
    let Shard {
        number,
        modules,
        rings,
        inputs,
        outputs,
        steady,
        changed,
        asking,
        trying,
        once,
        whole,
        brought,
        sounding,
        counts,
        notes,
        unsound,
        ..
    } = shard;
    let number = *number;
    let place = &plan.slots[slot];
    let (sounding, brought) = (&sounding[place.group][..counts[place.group]], &mut brought[from..to]);
    let notes = &notes[place.group];
    let outputs_here = place.outputs.clone();
    let firsts = &plan.firsts[place.output_firsts.clone()];
    let heard = &plan.listened[place.heard.clone()];

    // A pure module whose every input stands still through a whole span is run for its first
    // sample alone, and one hearing nothing new since the span before is not run at all
    // (docs/engine/planning.md, section 5.4). A rest moving where nothing is connected is
    // filled apart (`Handover::settle`).
    // Where no voice's inputs all stood still when last asked, a while passes before asking again.
    let trial = place.pure
        && step == Step::Whole
        && to - from > 1
        && !still
        && !plan.tapped[slot]
        && trying[slot].now()
        && place.ports.clone().all(|port| !rests[port].moving());
    let mut stood = false;
    let (mut once_count, mut whole_count) = (0, 0);
    if trial {
        for &voice in sounding {
            let made = Made { buffers: outputs, steady, changed };
            let (stands, unchanged) = standing(plan, place, (voice, number), made, prepared);
            if !stands {
                whole[whole_count] = voice;
                whole_count += 1;
                continue;
            }
            stood = true;
            if place.settles
                && unchanged
                && keep(
                    &steady[outputs_here.clone()],
                    &mut changed[outputs_here.clone()],
                    firsts,
                    heard,
                    place.voices,
                    voice,
                )
            {
                continue;
            }
            // Every input stands still: each is worked out once, and written at the first sample.
            for &live in &plan.live[place.live.clone()] {
                let (port, rest) = (&plan.ports[live], &rests[live]);
                for channel in 0..port.channels {
                    let buffer = port.first + channel * place.voices + voice;
                    let made = Made { buffers: outputs, steady, changed };
                    let taken = take_input(
                        plan,
                        port,
                        rest,
                        channel,
                        (voice, number, place.voices),
                        &mut inputs[buffer][from..to],
                        from,
                        &notes[voice],
                        given.pace,
                        made,
                        prepared,
                        rings,
                        brought,
                    );
                    if let Some(value) = taken {
                        inputs[buffer][from] = value;
                    }
                }
            }
            once[once_count] = voice;
            once_count += 1;
        }
        trying[slot].found(stood || sounding.is_empty());
    }
    // The voices run whole: those found so, or every one sounding.
    let whole: &[usize] = if trial { &whole[..whole_count] } else { sounding };
    let made = Made { buffers: outputs, steady, changed };
    take_ports(
        plan,
        place,
        whole,
        (from, to),
        step,
        rests,
        inputs,
        made,
        prepared,
        rings,
        brought,
        notes,
        (number, given.pace),
    );
    if step == Step::FromOutside {
        // On a cycle, nothing it gives stands still.
        for &voice in sounding {
            forget_steady(
                &mut steady[outputs_here.clone()],
                &mut changed[outputs_here.clone()],
                firsts,
                place.voices,
                voice,
            );
        }
    }
    if !step.advances() {
        return;
    }

    // Standing still, it gives out nothing, which its feeds carry on.
    if still {
        for buffer in &mut outputs[outputs_here.clone()] {
            buffer[from..to].fill(0.0);
        }
        steady[outputs_here.clone()].fill(None);
        changed[outputs_here].fill(true);
    } else {
        // A pure module, and one a pure module hears, is asked whether what it gives stands
        // still, as it may whatever it hears: an envelope at its sustain, a gain at nothing.
        // One a tap listens at is not, as it reads the samples of the block before the span.
        let ran = match step {
            Step::WithinCycle => Ran::Left,
            _ if !place.pure && !place.watched => Ran::Left,
            _ if !plan.tapped[slot] && asking[slot].now() => Ran::Compared,
            _ => Ran::Whole,
        };
        for (voices, span, ran) in [(&once[..once_count], (from, from + 1), Ran::Once), (whole, (from, to), ran)] {
            // A module is run with no voice sounding as ever, as one may keep its own time; a
            // pure one need not be.
            if voices.is_empty() && (ran == Ran::Once || place.pure) {
                continue;
            }
            installed(&mut modules[slot]).process(
                &Voices::new(voices, &notes[..], given.macros)
                    .with_midi(given.midi)
                    .with_pace(given.pace)
                    .with_transport(given.transport, given.now + from as u64)
                    .with_keys(given.keys_held, given.keys)
                    .with_host_input(given.host_input),
                Inputs::new(
                    &inputs[place.inputs.clone()],
                    Layout::new(&plan.firsts[place.input_firsts.clone()], place.voices),
                    span.0,
                    span.1,
                ),
                Outputs::new(&mut outputs[outputs_here.clone()], Layout::new(firsts, place.voices), span.0, span.1)
                    .hearing(heard),
            );
            let (sound, any) = settle(
                &mut outputs[outputs_here.clone()],
                &mut steady[outputs_here.clone()],
                &mut changed[outputs_here.clone()],
                firsts,
                heard,
                place.voices,
                voices,
                span,
                ran,
            );
            if ran == Ran::Compared {
                asking[slot].found(any);
            }
            if !sound {
                unsound[slot] = true;
            }
        }
    }

    let made = Made { buffers: outputs, steady, changed };
    for feed in &plan.feeds[place.feeds.clone()] {
        if feed.across != Across::Level {
            continue;
        }
        for channel in (0..feed.channels).filter(|&channel| feed.reaches(channel)) {
            for &voice in sounding {
                feed.tap.voice(brought, made.buffers, (channel, feed.channels), voice, from);
                let ring = feed.ring + channel * place.voices + voice;
                ring_of(rings, ring).write(brought);
            }
        }
    }
}

/// Advances a global module over the samples `from..to` of the span, on the audio thread.
#[allow(clippy::too_many_arguments)]
fn step_global(
    plan: &Plan,
    slot: usize,
    from: usize,
    to: usize,
    main: &mut Main,
    shards: &[Shard],
    playing: &Playing<'_>,
    rests: &[Rest],
    step: Step,
) {
    let Main { modules, rings, inputs, outputs, steady, changed, asking, trying, brought, one, unsound, still, .. } =
        main;
    let (brought, one) = (&mut brought[from..to], &mut one[from..to]);
    let place = &plan.slots[slot];
    let (sounding, notes): (&[usize], &[Note]) = (&[0], playing.global);
    let still = still[slot];
    let outputs_here = place.outputs.clone();
    let firsts = &plan.firsts[place.output_firsts.clone()];
    let heard = &plan.listened[place.heard.clone()];

    // As a per-voice module (`step_voices`).
    let trial = place.pure
        && step == Step::Whole
        && to - from > 1
        && !still
        && !plan.tapped[slot]
        && trying[slot].now()
        && place.ports.clone().all(|port| !rests[port].moving());
    let made = Made { buffers: outputs, steady, changed };
    let (pure, unchanged) = if trial { standing_here(plan, place, made) } else { (false, false) };
    if trial {
        trying[slot].found(pure);
    }
    if pure {
        if place.settles
            && unchanged
            && keep(&steady[outputs_here.clone()], &mut changed[outputs_here.clone()], firsts, heard, 1, 0)
        {
            return feed_global(plan, place, from, rings, brought, one, outputs, steady, changed);
        }
        for &live in &plan.live[place.live.clone()] {
            let (port, rest) = (&plan.ports[live], &rests[live]);
            for channel in 0..port.channels {
                let buffer = port.first + channel;
                let made = Made { buffers: outputs, steady, changed };
                let taken = take_global_input(
                    plan,
                    port,
                    rest,
                    channel,
                    &mut inputs[buffer][from..to],
                    from,
                    notes,
                    playing,
                    made,
                    shards,
                    rings,
                    brought,
                    one,
                );
                if let Some(value) = taken {
                    inputs[buffer][from] = value;
                }
            }
        }
    } else {
        let made = Made { buffers: outputs, steady, changed };
        for &live in &plan.live[place.live.clone()] {
            let (port, rest) = (&plan.ports[live], &rests[live]);
            if !step.takes(port) {
                continue;
            }
            for channel in 0..port.channels {
                let first = port.first + channel;
                fill_rest(&mut inputs[first][from..to], rest, from);
                let mut mapped = false;
                for (index, source) in plan.sources[port.sources.clone()].iter().enumerate() {
                    if !mapped && port.sources.start + index == port.multiplying {
                        port.take_through_map(inputs, first, sounding, notes, from..to, rest);
                        mapped = true;
                    }
                    if !source.reaches(channel) {
                        continue;
                    }
                    let channels = (channel, port.channels);
                    match (source.ring, source.across) {
                        (Some(ring), _) => ring_of(rings, ring + channel).read(brought),
                        (None, Across::Level) => {
                            // Straight from where it was made into where it is heard.
                            let heard = &mut inputs[first][from..to];
                            source.tap.take_up_voice(source.combines, heard, made.buffers, channels, 0, from);
                            continue;
                        }
                        (None, across) => {
                            let voices = across.voices(playing, source.tap.group);
                            source.tap.sum_across(brought, one, shards, channels, playing, voices, from);
                        }
                    }
                    source.take_up(&mut inputs[first][from..to], brought);
                }
                if !mapped {
                    port.take_through_map(inputs, first, sounding, notes, from..to, rest);
                }
                port.take_pace(inputs, first, sounding, from..to, playing.pace);
            }
        }
    }
    if step == Step::FromOutside {
        // On a cycle, nothing it gives stands still.
        forget_steady(&mut steady[outputs_here.clone()], &mut changed[outputs_here.clone()], firsts, 1, 0);
    }
    if !step.advances() {
        return;
    }

    // Standing still, it gives out nothing, which its feeds carry on.
    if still {
        for buffer in &mut outputs[outputs_here.clone()] {
            buffer[from..to].fill(0.0);
        }
        steady[outputs_here.clone()].fill(None);
        changed[outputs_here].fill(true);
    } else {
        let (span, ran) = if pure {
            ((from, from + 1), Ran::Once)
        } else {
            let ran = match step {
                Step::WithinCycle => Ran::Left,
                _ if !place.pure && !place.watched => Ran::Left,
                _ if !plan.tapped[slot] && asking[slot].now() => Ran::Compared,
                _ => Ran::Whole,
            };
            ((from, to), ran)
        };
        installed(&mut modules[slot]).process(
            &Voices::of_patch(
                sounding,
                notes,
                playing.macros,
                playing.groups[place.group].sounding,
                playing.groups[place.group].notes,
            )
            .with_midi(playing.midi)
            .with_pace(playing.pace)
            .with_transport(playing.transport, playing.now + from as u64)
            .with_keys(playing.keys_held, playing.keys)
            .with_host_input(playing.host_input),
            Inputs::new(
                &inputs[place.inputs.clone()],
                Layout::new(&plan.firsts[place.input_firsts.clone()], place.voices),
                span.0,
                span.1,
            ),
            Outputs::new(&mut outputs[outputs_here.clone()], Layout::new(firsts, place.voices), span.0, span.1)
                .hearing(heard),
        );
        let (sound, any) = settle(
            &mut outputs[outputs_here.clone()],
            &mut steady[outputs_here.clone()],
            &mut changed[outputs_here],
            firsts,
            heard,
            place.voices,
            sounding,
            span,
            ran,
        );
        if ran == Ran::Compared {
            asking[slot].found(any);
        }
        if !sound {
            unsound[slot] = true;
        }
    }
    feed_global(plan, place, from, rings, brought, one, outputs, steady, changed);
}

/// Writes into their rings what a global module gives over the span, which it may have kept
/// from the span before.
#[allow(clippy::too_many_arguments)]
fn feed_global(
    plan: &Plan,
    place: &Slot,
    from: usize,
    rings: &mut [Option<DelayRing>],
    brought: &mut [f32],
    one: &mut [f32],
    outputs: &[Buffer],
    steady: &[Option<f32>],
    changed: &[bool],
) {
    let made = Made { buffers: outputs, steady, changed };
    for feed in &plan.feeds[place.feeds.clone()] {
        for channel in (0..feed.channels).filter(|&channel| feed.reaches(channel)) {
            let channels = (channel, feed.channels);
            match feed.across {
                Across::Level | Across::Spread => {
                    feed.tap.voice(brought, made.buffers, channels, 0, from);
                }
                _ => feed.tap.sum(brought, one, made.buffers, channels, &[0], from),
            }
            ring_of(rings, feed.ring + channel).write(brought);
        }
    }
}

/// [`standing`] for a global module: what comes straight from another global module; a sum
/// across voices, or what comes through a ring, is not taken to stand still.
fn standing_here(plan: &Plan, place: &Slot, made: Made<'_>) -> (bool, bool) {
    let mut unchanged = true;
    for &live in &plan.live[place.live.clone()] {
        let port = &plan.ports[live];
        for channel in 0..port.channels {
            for source in &plan.sources[port.sources.clone()] {
                if !source.reaches(channel) {
                    continue;
                }
                if source.ring.is_some() || source.across != Across::Level {
                    return (false, false);
                }
                let channels = (channel, port.channels);
                if source.tap.steady(made, channels, 0).is_none() {
                    return (false, false);
                }
                unchanged &= source.tap.unchanged(made, channels, 0);
            }
        }
    }
    (true, unchanged)
}

/// [`take_input`] for a global module, whose connections come straight from another global
/// module, through a ring, or added up across voices.
#[allow(clippy::too_many_arguments)]
fn take_global_input(
    plan: &Plan,
    port: &Port,
    rest: &Rest,
    channel: usize,
    heard: &mut [f32],
    from: usize,
    notes: &[Note],
    playing: &Playing<'_>,
    made: Made<'_>,
    shards: &[Shard],
    rings: &mut [Option<DelayRing>],
    brought: &mut [f32],
    one: &mut [f32],
) -> Option<f32> {
    let mut value = (!rest.moving()).then(|| rest.target());
    if value.is_none() {
        fill_rest(heard, rest, from);
    }
    let mut mapped = false;
    for (index, source) in plan.sources[port.sources.clone()].iter().enumerate() {
        if !mapped && port.sources.start + index == port.multiplying {
            take_map(port, &mut value, heard, &notes[0]);
            mapped = true;
        }
        if !source.reaches(channel) {
            continue;
        }
        let channels = (channel, port.channels);
        // What it brings: one value, or its samples in `brought`; straight from a global module
        // it is taken up without the buffer between.
        let steady = match (source.ring, source.across) {
            (Some(ring), _) => {
                ring_of(rings, ring + channel).read(brought);
                None
            }
            (None, Across::Level) => match source.tap.steady(made, channels, 0) {
                Some(steady) => Some(steady),
                None => {
                    if let Some(was) = value.take() {
                        heard.fill(was);
                    }
                    source.tap.take_up_voice(source.combines, heard, made.buffers, channels, 0, from);
                    continue;
                }
            },
            (None, across) => {
                let voices = across.voices(playing, source.tap.group);
                source.tap.sum_across(brought, one, shards, channels, playing, voices, from);
                None
            }
        };
        match (value, steady) {
            (Some(was), Some(brought)) => value = Some(source.combine(was, brought)),
            (None, Some(brought)) => source.take_up_steady(heard, brought),
            (_, None) => {
                if let Some(was) = value.take() {
                    heard.fill(was);
                }
                source.take_up(heard, brought);
            }
        }
    }
    if !mapped {
        take_map(port, &mut value, heard, &notes[0]);
    }
    take_pace(port, &mut value, heard, playing.pace);
    value
}

/// Runs a cycle's program over the samples `from..to` for the voices `voices`, up to [`LANES`]
/// side by side, as docs/engine/planning.md, section 6.1, has it: the same arithmetic in the
/// same order as the cycle's general step a sample at a time, without it.
#[allow(clippy::too_many_arguments)]
fn run_ticks(
    plan: &Plan,
    program: &[Tick],
    voices: &[usize],
    (from, to): (usize, usize),
    modules: &mut [Option<Box<dyn Module>>],
    inputs: &[Buffer],
    outputs: &mut [Buffer],
    rings: &mut [Option<DelayRing>],
    rests: &[Rest],
    notes: &[Note],
    pace: f32,
    ready: &[Buffer],
) {
    let combine = |combines: Combines, heard: &mut f32, brought: f32| match combines {
        Combines::Adds => *heard += brought,
        Combines::Multiplies => *heard *= brought,
    };
    let (mut taken, mut made) = ([[0.0f32; LANES]; TICK_INPUTS], [[0.0f32; LANES]; TICK_OUTPUTS]);
    for lanes in voices.chunks(LANES) {
        for sample in from..to {
            for &tick in program {
                match tick {
                    Tick::Taken { buffer, into } => {
                        let heard = &mut taken[usize::from(into)];
                        for (lane, &voice) in lanes.iter().enumerate() {
                            heard[lane] = inputs[buffer + voice][sample];
                        }
                    }
                    Tick::Rest { port, into } => {
                        let rest = &rests[port];
                        taken[usize::from(into)] =
                            [if rest.moving() { rest.ahead(sample) } else { rest.target() }; LANES];
                    }
                    Tick::Straight { combines, one, other, into } => {
                        let heard = &mut taken[usize::from(into)];
                        for (lane, &voice) in lanes.iter().enumerate() {
                            let brought = match other {
                                None => outputs[one + voice][sample],
                                Some(other) => (outputs[one + voice][sample] + outputs[other + voice][sample]) * 0.5,
                            };
                            combine(combines, &mut heard[lane], brought);
                        }
                    }
                    Tick::Ring { combines, ring, into } => {
                        let heard = &mut taken[usize::from(into)];
                        for (lane, &voice) in lanes.iter().enumerate() {
                            let mut brought = [0.0];
                            ring_of(rings, ring + voice).read(&mut brought);
                            combine(combines, &mut heard[lane], brought[0]);
                        }
                    }
                    Tick::Ready { combines, buffer, into } => {
                        let brought = ready[buffer][sample];
                        for heard in &mut taken[usize::from(into)][..lanes.len()] {
                            combine(combines, heard, brought);
                        }
                    }
                    Tick::Map { port, into } => {
                        let heard = &mut taken[usize::from(into)];
                        for (lane, &voice) in lanes.iter().enumerate() {
                            plan.ports[port].map.apply(&mut heard[lane..=lane], &notes[voice]);
                        }
                    }
                    Tick::Pace { port, into } => {
                        let factor = plan.ports[port].pace.factor(pace);
                        for heard in &mut taken[usize::from(into)] {
                            *heard *= factor;
                        }
                    }
                    Tick::Advance { slot, inputs, places } => {
                        let places = &plan.places[places.0 as usize..places.1 as usize];
                        installed(&mut modules[slot]).tick_lanes(
                            lanes,
                            notes,
                            &taken[..usize::from(inputs)],
                            &mut made[..places.len()],
                        );
                        for (&place, made) in places.iter().zip(&made) {
                            for (lane, &voice) in lanes.iter().enumerate() {
                                outputs[place + voice][sample] = made[lane];
                            }
                        }
                    }
                    Tick::Feed { one, other, ring } => {
                        for &voice in lanes {
                            let brought = match other {
                                None => outputs[one + voice][sample],
                                Some(other) => (outputs[one + voice][sample] + outputs[other + voice][sample]) * 0.5,
                            };
                            ring_of(rings, ring + voice).write(&[brought]);
                        }
                    }
                }
            }
        }
    }
}

/// Adds up over the span, for the members of a cycle for all voices about to run its program,
/// what each connection from the voices into an input taken within the cycle brings, into the
/// prepared buffer its `Tick::Ready` reads: the same sum, sample by sample, as the general step
/// makes a sample at a time.
fn ready_sums(
    plan: &Plan,
    members: Range<usize>,
    (from, to): (usize, usize),
    main: &mut Main,
    shards: &[Shard],
    playing: &Playing<'_>,
) {
    let Main { prepared, one, .. } = main;
    let one = &mut one[from..to];
    for slot in members {
        for port in &plan.ports[plan.slots[slot].ports.clone()] {
            if !port.inside {
                continue;
            }
            for (index, source) in plan.sources[port.sources.clone()].iter().enumerate() {
                if source.ring.is_some() || source.across == Across::Level {
                    continue;
                }
                let at = port.sources.start + index;
                let voices = source.across.voices(playing, source.tap.group);
                for channel in (0..port.channels).filter(|&channel| source.reaches(channel)) {
                    let ready = &mut prepared[2 * at + channel][from..to];
                    source.tap.sum_across(ready, one, shards, (channel, port.channels), playing, voices, from);
                }
            }
        }
    }
}

/// Says, for the members of a cycle just run by its program, whether every output they give is
/// finite at the span's end.
fn ticked_soundly(
    plan: &Plan,
    members: Range<usize>,
    outputs: &mut [Buffer],
    steady: &mut [Option<f32>],
    changed: &mut [bool],
    voices: &[usize],
    span: (usize, usize),
    unsound: &mut [bool],
) {
    for slot in members {
        let place = &plan.slots[slot];
        let (sound, _) = settle(
            &mut outputs[place.outputs.clone()],
            &mut steady[place.outputs.clone()],
            &mut changed[place.outputs.clone()],
            &plan.firsts[place.output_firsts.clone()],
            &plan.listened[place.heard.clone()],
            place.voices,
            voices,
            span,
            Ran::Left,
        );
        if !sound {
            unsound[slot] = true;
        }
    }
}

/// A cycle's program, where it has one and no tap listens at any of its members, which reads
/// what the general step writes.
fn program_of<'p>(plan: &'p Plan, group: &Group) -> Option<&'p [Tick]> {
    let program = group.program.clone()?;
    group.slots.clone().all(|slot| !plan.tapped[slot]).then(|| &plan.ticks[program])
}

/// Writes into `ticks` one member's part of a cycle's program: each channel of each input, in
/// the order the module takes them, then the member advanced, then its delayed connections that
/// stay within its voices. Says whether it could: a member that does not tick, or hears from or
/// gives to another voice within the cycle, has none.
#[allow(clippy::too_many_arguments)]
fn program_member(
    slot: usize,
    place: &Slot,
    ports: &[Port],
    sources: &[Source],
    feeds: &[Feed],
    firsts: &[usize],
    ticks: &mut Vec<Tick>,
    places: &mut Vec<usize>,
) -> bool {
    if !place.ticks {
        return false;
    }
    let voices = place.voices;
    let channels: usize = ports[place.ports.clone()].iter().map(|port| port.channels).sum();
    if channels > TICK_INPUTS {
        return false;
    }
    let mut into = 0u8;
    for index in place.ports.clone() {
        let port = &ports[index];
        for channel in 0..port.channels {
            let buffer = port.first + channel * voices;
            if !port.inside {
                ticks.push(Tick::Taken { buffer, into });
                into += 1;
                continue;
            }
            ticks.push(Tick::Rest { port: index, into });
            let mut mapped = false;
            for (at, source) in sources[port.sources.clone()].iter().enumerate() {
                if !mapped && port.sources.start + at == port.multiplying {
                    if port.map != Map::Nothing {
                        ticks.push(Tick::Map { port: index, into });
                    }
                    mapped = true;
                }
                if !source.reaches(channel) {
                    continue;
                }
                let combines = source.combines;
                ticks.push(match (source.ring, source.across, place.per_voice) {
                    (_, _, true) if source.by_note.is_some() || source.block.is_some() => return false,
                    (Some(ring), Across::Level, true) => Tick::Ring { combines, ring: ring + channel * voices, into },
                    (Some(ring), _, false) => Tick::Ring { combines, ring: ring + channel, into },
                    (None, Across::Level, _) => {
                        let (one, other) = source.tap.bringing((channel, port.channels), 0);
                        Tick::Straight { combines, one, other, into }
                    }
                    (None, _, false) => Tick::Ready { combines, buffer: 2 * (port.sources.start + at) + channel, into },
                    _ => return false,
                });
            }
            if !mapped && port.map != Map::Nothing {
                ticks.push(Tick::Map { port: index, into });
            }
            if port.pace != Pace::Free {
                ticks.push(Tick::Pace { port: index, into });
            }
            into += 1;
        }
    }
    let outputs_firsts = &firsts[place.output_firsts.clone()];
    let start = places.len();
    for (port, &first) in outputs_firsts.iter().enumerate() {
        let end = outputs_firsts.get(port + 1).copied().unwrap_or(place.outputs.len());
        for channel in 0..(end - first) / voices {
            places.push(place.outputs.start + first + channel * voices);
        }
    }
    if places.len() - start > TICK_OUTPUTS {
        return false;
    }
    ticks.push(Tick::Advance { slot, inputs: into, places: (start as u32, places.len() as u32) });
    for feed in &feeds[place.feeds.clone()] {
        let reaches = (0..feed.channels).filter(|&channel| feed.reaches(channel));
        match (feed.across, place.per_voice) {
            // From a voice into another's, or into the voices added: after the span, as ever.
            (across, true) if across != Across::Level => continue,
            (Across::Level | Across::Spread, _) => {
                for channel in reaches {
                    let (one, other) = feed.tap.bringing((channel, feed.channels), 0);
                    let ring = if place.per_voice { feed.ring + channel * voices } else { feed.ring + channel };
                    ticks.push(Tick::Feed { one, other, ring });
                }
            }
            _ => return false,
        }
    }
    true
}

/// A module's output buffers, and beside each the one value it holds through the span, where
/// it holds one (docs/engine/planning.md, section 5.4). A buffer said to stand still holds its
/// value in every sample of the chunk, so that it may be kept and read as any other.
#[derive(Clone, Copy)]
struct Made<'a> {
    buffers: &'a [Buffer],
    steady: &'a [Option<f32>],
    /// For each buffer, whether what it holds is not what it held through the span before; asked
    /// only of one that stands still.
    changed: &'a [bool],
}

impl Tap {
    /// The buffers of one voice of the port that bring to one channel of an input: one, or two
    /// to be halved together where a stereo output meets an input of one channel, as
    /// [`Tap::voice`] takes them. `channels` is the channel of the input and how many it has.
    #[inline]
    fn bringing(&self, channels: (usize, usize), voice: usize) -> (usize, Option<usize>) {
        let of = |channel: usize| self.first + channel * self.voices + voice;
        let (one, other) = self.reach(channels);
        (of(one), other.map(of))
    }

    /// The channels of the port that bring to one channel of an input, as [`Tap::bringing`]:
    /// the same channel where both have as many, its one where it has one, its two halved where
    /// the input has one; phase by phase within an oversampled flow, where both ends have the
    /// same factor.
    #[inline]
    fn reach(&self, (channel, count): (usize, usize)) -> (usize, Option<usize>) {
        let (base, to) =
            if self.phases == 1 { (self.channels, count) } else { (self.channels / self.phases, count / self.phases) };
        let (at, channel) = if self.phases == 1 { (0, channel) } else { (channel / to * base, channel % to) };
        match (base, to) {
            (1, _) => (at, None),
            (_, 2) => (at + channel, None),
            (from, to) if from == to => (at + channel, None),
            _ => (at, Some(at + 1)),
        }
    }

    /// What one voice of the port brings to one channel of an input, where it stands still
    /// through the span: worked out as each sample would be.
    fn steady(&self, made: Made<'_>, channels: (usize, usize), voice: usize) -> Option<f32> {
        match self.bringing(channels, voice) {
            (one, None) => made.steady[one],
            (left, Some(right)) => Some((made.steady[left]? + made.steady[right]?) * 0.5),
        }
    }

    /// Whether what one voice of the port brings to one channel of an input stands still through
    /// the span, as it stood through the span before.
    fn unchanged(&self, made: Made<'_>, channels: (usize, usize), voice: usize) -> bool {
        let still = |buffer: usize| made.steady[buffer].is_some() && !made.changed[buffer];
        match self.bringing(channels, voice) {
            (one, None) => still(one),
            (left, Some(right)) => still(left) && still(right),
        }
    }

    /// What the voices `voices` of a per-voice port bring together, where they stand still
    /// through the span, as [`Tap::sum_across`] adds them: none fading, as a fade moves.
    fn steady_across(
        &self,
        shards: &[Shard],
        channels: (usize, usize),
        playing: &Playing<'_>,
        voices: &[usize],
    ) -> Option<f32> {
        let count = shards.len();
        let group = &playing.groups[self.group];
        let mut sum = 0.0f32;
        for &voice in voices {
            if group.fades[voice].is_some() {
                return None;
            }
            sum += self.steady(shards[voice % count].made(), channels, voice / count)?;
        }
        Some(sum)
    }

    /// What one voice of the port brings to one channel of an input, the first of the three
    /// steps. `channels` is the channel of the input and how many it has.
    fn voice(&self, brought: &mut [f32], outputs: &[Buffer], channels: (usize, usize), voice: usize, from: usize) {
        let to = from + brought.len();
        let of = |channel: usize| &outputs[self.first + channel * self.voices + voice][from..to];
        match self.reach(channels) {
            (one, None) => brought.copy_from_slice(of(one)),
            (left, Some(right)) => {
                let both = of(left).iter().zip(of(right));
                for (brought, (&left, &right)) in brought.iter_mut().zip(both) {
                    *brought = (left + right) * 0.5;
                }
            }
        }
    }

    /// Takes what one voice of the port brings to one channel of an input straight up into it,
    /// as [`Tap::voice`] and then [`Source::take_up`] would, to the bit, but without the buffer
    /// between.
    /// As [`Tap::take_up_voice`] adding into a rest of `rest` filled in first, in one pass: the
    /// same arithmetic, rest + brought, in the same order.
    fn rest_and_voice(
        &self,
        rest: f32,
        heard: &mut [f32],
        outputs: &[Buffer],
        channels: (usize, usize),
        voice: usize,
        from: usize,
    ) {
        let to = from + heard.len();
        let of = |channel: usize| &outputs[self.first + channel * self.voices + voice][from..to];
        match self.reach(channels) {
            (one, None) => {
                for (heard, &brought) in heard.iter_mut().zip(of(one)) {
                    *heard = rest + brought;
                }
            }
            (left, Some(right)) => {
                let both = of(left).iter().zip(of(right));
                for (heard, (&left, &right)) in heard.iter_mut().zip(both) {
                    *heard = rest + (left + right) * 0.5;
                }
            }
        }
    }

    fn take_up_voice(
        &self,
        combines: Combines,
        heard: &mut [f32],
        outputs: &[Buffer],
        channels: (usize, usize),
        voice: usize,
        from: usize,
    ) {
        let to = from + heard.len();
        let of = |channel: usize| &outputs[self.first + channel * self.voices + voice][from..to];
        let take = |heard: &mut f32, brought: f32| match combines {
            Combines::Adds => *heard += brought,
            Combines::Multiplies => *heard *= brought,
        };
        match self.reach(channels) {
            // Channel for channel too, as Tap::voice: an oscillator's copies into copy FM.
            (one, None) => {
                for (heard, &brought) in heard.iter_mut().zip(of(one)) {
                    take(heard, brought);
                }
            }
            (left, Some(right)) => {
                let both = of(left).iter().zip(of(right));
                for (heard, (&left, &right)) in heard.iter_mut().zip(both) {
                    take(heard, (left + right) * 0.5);
                }
            }
        }
    }

    /// What the sounding voices of the port bring together, the second of the three steps,
    /// where the port's buffers are all in `outputs`.
    fn sum(
        &self,
        brought: &mut [f32],
        one: &mut [f32],
        outputs: &[Buffer],
        channels: (usize, usize),
        sounding: &[usize],
        from: usize,
    ) {
        brought.fill(0.0);
        for &voice in sounding {
            self.voice(one, outputs, channels, voice, from);
            for (brought, &one) in brought.iter_mut().zip(one.iter()) {
                *brought += one;
            }
        }
    }

    /// The same for a per-voice port, whose voices are the shards': `voices`, its group's
    /// sounding voices or the newest of them, added in the order of their numbers, each fading
    /// voice first brought down its line.
    #[allow(clippy::too_many_arguments)]
    fn sum_across(
        &self,
        brought: &mut [f32],
        one: &mut [f32],
        shards: &[Shard],
        channels: (usize, usize),
        playing: &Playing<'_>,
        voices: &[usize],
        from: usize,
    ) {
        let count = shards.len();
        let group = &playing.groups[self.group];
        brought.fill(0.0);
        for &voice in voices {
            let (shard, own) = (&shards[voice % count], voice / count);
            self.voice(one, &shard.outputs, channels, own, from);
            if let Some(done) = group.fades[voice] {
                for (at, one) in one.iter_mut().enumerate() {
                    *one *= fade_gain(done.wrapping_add((from + at) as u32), group.fade_length);
                }
            }
            for (brought, &one) in brought.iter_mut().zip(one.iter()) {
                *brought += one;
            }
        }
    }
}

impl Port {
    /// Whether the input hears its rest and nothing else, whatever is played: nothing is
    /// connected to it and it has no map. Its buffers are filled with its rest when the handover
    /// is built, and never touched again.
    fn is_constant(&self) -> bool {
        self.sources.is_empty() && self.map == Map::Nothing && self.pace == Pace::Free
    }

    /// Brings one channel of the input, for every sounding voice, to the host's tempo, once it
    /// has heard everything else.
    fn take_pace(&self, inputs: &mut [Buffer], first: usize, sounding: &[usize], span: Range<usize>, pace: f32) {
        if self.pace == Pace::Free {
            return;
        }
        let factor = self.pace.factor(pace);
        for &voice in sounding {
            for sample in &mut inputs[first + voice][span.clone()] {
                *sample *= factor;
            }
        }
    }

    /// Takes one channel of the input, for every sounding voice, through the input's map, once
    /// what adds has been added. Where nothing adds, the input is at rest for the whole span and
    /// the map is taken once for each voice.
    fn take_through_map(
        &self,
        inputs: &mut [Buffer],
        first: usize,
        sounding: &[usize],
        notes: &[Note],
        span: Range<usize>,
        rest: &Rest,
    ) {
        if self.map == Map::Nothing {
            return;
        }
        // Where nothing adds and the rest is still, the map is taken once.
        let at_rest = self.multiplying == self.sources.start && !rest.moving();
        for &voice in sounding {
            let heard = &mut inputs[first + voice][span.clone()];
            if at_rest {
                let mut rest = [rest.target()];
                self.map.apply(&mut rest, &notes[voice]);
                heard.fill(rest[0]);
            } else {
                self.map.apply(heard, &notes[voice]);
            }
        }
    }
}

impl Source {
    /// Takes what the connection brought up into the input.
    fn take_up(&self, heard: &mut [f32], brought: &[f32]) {
        match self.combines {
            Combines::Adds => {
                for (heard, &brought) in heard.iter_mut().zip(brought) {
                    *heard += brought;
                }
            }
            Combines::Multiplies => {
                for (heard, &brought) in heard.iter_mut().zip(brought) {
                    *heard *= brought;
                }
            }
        }
    }

    /// Takes up what the connection brought where it stands still through the span.
    fn take_up_steady(&self, heard: &mut [f32], brought: f32) {
        for heard in heard {
            *heard = self.combine(*heard, brought);
        }
    }

    /// One sample heard so far, and one the connection brought, taken together.
    #[inline]
    fn combine(&self, heard: f32, brought: f32) -> f32 {
        match self.combines {
            Combines::Adds => heard + brought,
            Combines::Multiplies => heard * brought,
        }
    }
}

/// Fills what an input hears, over the samples of the span from `from`, with its rest.
#[inline]
fn fill_rest(heard: &mut [f32], rest: &Rest, from: usize) {
    if rest.moving() {
        for (at, sample) in heard.iter_mut().enumerate() {
            *sample = rest.ahead(from + at);
        }
    } else {
        heard.fill(rest.target());
    }
}

fn ring_of(rings: &mut [Option<DelayRing>], ring: usize) -> &mut DelayRing {
    rings[ring].as_mut().expect("a handover is run only once it is installed")
}

/// Where a module's state is in the last plan built, and what shape it has.
#[derive(Clone, Copy)]
struct SlotBefore {
    slot: usize,
    per_voice: bool,
    /// The group whose voices it had, and how many shards they were split among, which, with
    /// several groups, the largest sets.
    group: (Option<ModuleId>, Option<ModuleId>),
    shards: usize,
    /// How many voices it had, in each shard if it was per voice, and how many the patch had.
    voices: usize,
    /// Which of its inputs heard note numbers.
    numbers: u64,
    patch_voices: usize,
    /// How many times the module's spec had been replaced.
    generation: u32,
    /// How many times the host's rate it was built at.
    factor: usize,
}

/// What a connection with rings is known by from plan to plan: the document's connection, or the
/// hidden link of a module of two halves.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum RingKey {
    Connection(ConnectionId),
    /// The connections of the body a sum has for sound that is already one signal
    /// (engine/src/modules/core/voice_sum.rs): out of it, beside the sum's own connection out;
    /// and into its amplitude or dB, beside the sum's own connection in.
    PastOut(ConnectionId),
    PastGain(ConnectionId),
    Link(ModuleId),
    /// A hidden connection of a module's minimixer: into the module, the dry, or out of it; or
    /// for static auto gain, the input's gain, into the body after and into a shaper, and the
    /// shaper's makeup.
    Mixer(ModuleId, u8),
}

/// Where a connection's rings are in the last plan built, and what they hold.
#[derive(Clone, Copy, PartialEq, Eq)]
struct RingsBefore {
    first: usize,
    count: usize,
    delay: usize,
    across: Across,
    /// Whether they are every shard's, for every voice, how many voices their group had, and
    /// how many shards.
    voiced: bool,
    patch_voices: usize,
    shards: usize,
}

/// Builds plans from a document, on the editing side.
///
/// A planner belongs to one [`Engine`](crate::Engine). Each handover says where its state is to
/// be found in the handover before it, so every handover a planner builds must be installed, and
/// in the order they were built.
/// The spec a module of the patch is built from: its own, or, where it builds by the patch's
/// rests, the one made for them (the instrument kit's evening, `ModuleSpec::at_rests`), or,
/// where the patch stacks it, the row of it (engine/src/stacked.rs). The
/// planner and the reference scheduler both build by it, so that what they build cannot differ.
pub enum SpecToBuild<'a> {
    Own(&'a (dyn crate::ModuleSpec + 'a)),
    AtRests(std::sync::Arc<dyn crate::ModuleSpec>),
}

impl<'a> std::ops::Deref for SpecToBuild<'a> {
    type Target = dyn crate::ModuleSpec + 'a;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Own(spec) => *spec,
            Self::AtRests(spec) => spec.as_ref(),
        }
    }
}

/// [`SpecToBuild`] for module `id` of `document`, whose spec is `spec`.
pub fn spec_to_build<'a>(document: &Document, id: ModuleId, spec: &'a (dyn crate::ModuleSpec + 'a)) -> SpecToBuild<'a> {
    let mut rested = spec.at_rests(&document.rests_of(id));
    // With a ratio and a linear pitch (engine/src/tuned.rs), built with them within everything
    // else it is built as.
    if crate::tuned::tunes(spec)
        && let Some(tuned) = rested.clone().or_else(|| document.spec(id)).and_then(crate::tuned::Tuned::new)
    {
        rested = Some(std::sync::Arc::new(tuned));
    }
    // Stacked (engine/src/stacked.rs), so many of it in a row are built in its place.
    let count = document.stacked(id);
    let stacked = (count > 1).then(|| rested.clone().or_else(|| document.spec(id))).flatten().map(|inner| {
        std::sync::Arc::new(crate::stacked::Stacked::new(inner, count)) as std::sync::Arc<dyn crate::ModuleSpec>
    });
    // Undersampled (engine/src/slowed.rs), it, or the row of it, is built at the lower rate.
    let mut wrapped = stacked;
    if let Some(shape) = crate::slowed::shape(document, id)
        && let Some(inner) = wrapped.clone().or_else(|| rested.clone()).or_else(|| document.spec(id))
    {
        wrapped = Some(std::sync::Arc::new(crate::slowed::Slowed::new(inner, shape)));
    }
    // Companded (engine/src/companded.rs), around whatever else it is.
    if let Some(shape) = crate::companded::shape(document, id)
        && let Some(inner) = wrapped.clone().or_else(|| rested.clone()).or_else(|| document.spec(id))
    {
        wrapped = Some(std::sync::Arc::new(crate::companded::Companded::new(inner, shape)));
    }
    // Its mid or its side alone worked on (engine/src/mid_sided.rs), around all of that.
    if let Some(shape) = crate::mid_sided::shape(document, id)
        && let Some(inner) = wrapped.clone().or_else(|| rested.clone()).or_else(|| document.spec(id))
    {
        wrapped = Some(std::sync::Arc::new(crate::mid_sided::MidSided::new(inner, shape)));
    }
    if let Some(wrapped) = wrapped {
        return SpecToBuild::AtRests(wrapped);
    }
    match rested {
        Some(rested) => SpecToBuild::AtRests(rested),
        None => SpecToBuild::Own(spec),
    }
}

pub struct Planner {
    config: EngineConfig,
    /// How many tasks the voices may be split among.
    tasks: usize,
    slots: HashMap<(ModuleId, Half), SlotBefore>,
    rings: HashMap<RingKey, RingsBefore>,
    /// The lineage of the patch last planned. A patch of another lineage is another patch,
    /// whose modules' numbers mean other modules, and takes nothing from the plan before.
    lineage: Option<u64>,
    /// Modules the next plan builds anew, with the rings at their ports, whatever they held:
    /// those found unsound ([`Engine::take_unsound`](crate::Engine::take_unsound)).
    renewing: HashSet<ModuleId>,
}

impl Planner {
    /// A planner whose plans run every voice on the one thread.
    pub fn new(config: EngineConfig) -> Self {
        Self::with_tasks(config, 1)
    }

    /// A planner whose plans split the voices among as many as `tasks` shards, to be run side
    /// by side; never more than the patch has voices.
    pub fn with_tasks(config: EngineConfig, tasks: usize) -> Self {
        Self {
            config,
            tasks: tasks.max(1),
            slots: HashMap::new(),
            rings: HashMap::new(),
            lineage: None,
            renewing: HashSet::new(),
        }
    }

    pub fn config(&self) -> EngineConfig {
        self.config
    }

    /// Has the next plan build the module anew, with every ring at its ports, whatever they
    /// held: the cure for a module whose state is not a number
    /// ([`Engine::take_unsound`](crate::Engine::take_unsound)), as nothing resets a module's
    /// state in place. The document is not changed. A ring left as it was would feed the new
    /// module what the old one gave out.
    pub fn renew(&mut self, module: ModuleId) {
        self.renewing.insert(module);
    }

    pub fn plan(&mut self, document: &Document) -> Box<Handover> {
        // Metamodules (docs/engine/metamodules.md): a warper played by connections to what it
        // governs.
        let warped = document.with_metas();
        let document = warped.as_ref().unwrap_or(document);
        // Autostacks (engine/src/grouped.rs): each module stacked so many modules.
        let stacked = document.with_stacks();
        let document = stacked.as_ref().unwrap_or(document);
        // Chains of partials (docs/engine/partials.md): each one hidden module.
        let chained = document.with_partials();
        let document = chained.as_ref().unwrap_or(document);
        let aliases = document.aliases();
        let copies = document.copies();
        // Oversampled flows (docs/engine/flows.md, section 9): a crossing between every two
        // modules at two rates, and every body within a flow so laid out at its rate.
        let zoned = document.with_zones();
        let document = zoned.as_ref().unwrap_or(document);
        // A patch that is not the one last planned, nor a copy of it edited, is built whole:
        // its modules are numbered from nothing as the last one's were, and a number in common
        // is no sign of a module in common. Carried by number, a patch loaded over another took
        // up the other's modules, of whatever kind, in its own modules' places.
        if self.lineage != Some(document.lineage()) {
            self.slots.clear();
            self.rings.clear();
            self.lineage = Some(document.lineage());
        }
        let ids: Vec<ModuleId> = document.modules().map(|(id, _)| id).collect();
        let specs: Vec<_> = document.modules().map(|(_, spec)| spec).collect();
        let settled = document.voice_groups();
        let per_voice: Vec<bool> = ids.iter().map(|id| settled.contains_key(id)).collect();
        // The groups of voices (docs/ideas.md, section 2.6), the patch's own first, and each
        // module's: per voice, the group it has the voices of; a module of two halves, its own;
        // and any other, the patch's.
        // The sources of notes come after, each a group of its channels.
        let group_keys = document.groups();
        let sources = document.note_sources();
        let group_place = |copies: Copies| match copies {
            Copies::Voices(key) => group_keys.iter().position(|&other| other == key).unwrap_or(0),
            Copies::Notes(source) => group_keys.len() + sources.iter().position(|&other| other == source).unwrap_or(0),
        };
        let module_group: Vec<usize> = ids
            .iter()
            .zip(&specs)
            .map(|(id, spec)| match settled.get(id) {
                Some(&copies) => group_place(copies),
                None if spec.link_channels() > 0 => group_place(Copies::Voices(document.group_of(*id))),
                None => 0,
            })
            .collect();
        let index_of: HashMap<ModuleId, usize> = ids.iter().enumerate().map(|(index, &id)| (id, index)).collect();

        // Bodies. A module of one half is one body, per voice or global as the document settled
        // it; a module of two halves is two, its voice body per voice and its whole body global,
        // the whole fed by the voice through a hidden connection, the link, summed over the
        // voices as any connection from a per-voice module to a global one is. From here on the
        // plan is of bodies: every slot is a body.
        // A module whose minimixer is in use (engine/src/minimixer.rs) has two bodies more, the
        // minimixer's input before it and the rest after, each per voice where the half of the
        // module it joins is, built from a spec of the minimixer's own.
        struct Body {
            module: usize,
            half: Half,
            per_voice: bool,
            group: usize,
            ports: HalfPorts,
            mixer: Option<Arc<dyn crate::ModuleSpec>>,
        }
        let mixers: Vec<Option<crate::minimixer::Shape>> =
            ids.iter().map(|&id| document.minimixer_in_use(id)).collect();
        // The sums that hear sound that is already one signal, each of which has a body more for
        // it, global: a gain it goes through once (engine/src/modules/core/voice_sum.rs).
        let played = document.connections_played();
        let as_one = document.played_as_one(&played);
        let mut hears_one = vec![false; ids.len()];
        for ((_, _, connection), _) in played.iter().zip(&as_one).filter(|&(_, &as_one)| as_one) {
            hears_one[index_of[&connection.to.module]] = true;
        }
        let factors: Vec<usize> = ids.iter().map(|&id| document.zone_factor(id)).collect();
        let mut bodies: Vec<Body> = Vec::new();
        let mut body_of: Vec<[Option<usize>; 4]> = vec![[None; 4]; ids.len()];
        for (module, spec) in specs.iter().enumerate() {
            let two = spec.link_channels() > 0;
            let halves: &[(Half, bool)] =
                if two { &[(Half::Voice, true), (Half::Whole, false)] } else { &[(Half::Voice, per_voice[module])] };
            let mixer = mixers[module].as_ref();
            // The half of the module an input or output of its own is in, and so whether it is per voice.
            let voiced_at = |half: Half| if two { half == Half::Voice } else { per_voice[module] };
            let mut add = |half: Half, voiced: bool, mixer_spec: Option<Arc<dyn crate::ModuleSpec>>| {
                body_of[module][half as usize] = Some(bodies.len());
                let mut ports = body_ports(*spec, half, mixer);
                crate::zones::widen(&mut ports, factors[module]);
                bodies.push(Body {
                    module,
                    half,
                    per_voice: voiced,
                    group: module_group[module],
                    ports,
                    mixer: mixer_spec,
                });
            };
            if let Some(mixer) = mixer.filter(|mixer| mixer.before()) {
                let (port, _) = mixer.input.expect("before only with an input for sound");
                let half = spec.inputs()[port].half;
                add(Half::MixerIn, voiced_at(half), Some(mixer.spec(Half::MixerIn)));
            }
            for &(half, voiced) in halves {
                add(half, voiced, None);
            }
            if let Some(mixer) = mixer.filter(|mixer| mixer.after()) {
                let (port, _) = mixer.output.expect("after only with an output for sound");
                let half = spec.outputs()[port].half;
                add(Half::MixerOut, voiced_at(half), Some(mixer.spec(Half::MixerOut)));
            }
            if hears_one[module] {
                body_of[module][Half::Whole as usize] = Some(bodies.len());
                let mut ports = crate::modules::SummedVoices::past_ports(*spec);
                crate::zones::widen(&mut ports, factors[module]);
                bodies.push(Body {
                    module,
                    half: Half::Whole,
                    per_voice: false,
                    group: module_group[module],
                    ports,
                    mixer: None,
                });
            }
        }
        // Whether a body is a sum's for sound that is already one signal: the whole body of a
        // module of one half.
        let past_body = |body: &Body| body.half == Half::Whole && specs[body.module].link_channels() == 0;
        // The spec a body is played by: the minimixer's for its bodies, the module's otherwise.
        let body_spec = |body: usize| -> &dyn crate::ModuleSpec {
            bodies[body].mixer.as_deref().unwrap_or(specs[bodies[body].module])
        };
        // Where each of a module's ports is: its body, and the port's place in it.
        let mut input_body: Vec<Vec<(usize, usize)>> = vec![Vec::new(); ids.len()];
        let mut output_body: Vec<Vec<(usize, usize)>> = vec![Vec::new(); ids.len()];
        for (body, placed) in bodies.iter().enumerate() {
            // A sum's amplitude and dB are its voice body's, which the other only hears too.
            if past_body(placed) {
                continue;
            }
            let place = |list: &mut Vec<(usize, usize)>, index: usize, port: usize| {
                if list.len() <= index {
                    list.resize(index + 1, (0, 0));
                }
                list[index] = (body, port);
            };
            for (port, &index) in placed.ports.input_index.iter().enumerate() {
                if let Some(index) = index {
                    place(&mut input_body[placed.module], index, port);
                }
            }
            for (port, &index) in placed.ports.output_index.iter().enumerate() {
                if let Some(index) = index {
                    place(&mut output_body[placed.module], index, port);
                }
            }
        }
        // Every connection as the bodies have it: the document's, and the hidden links.
        struct Joined {
            from: (usize, usize),
            to: (usize, usize),
            delayed: bool,
            combines: Combines,
            side: Side,
            key: RingKey,
        }
        let mut joined: Vec<Joined> = played
            .into_iter()
            .zip(&as_one)
            .map(|((id, _, connection), &as_one)| {
                let to = index_of[&connection.to.module];
                Joined {
                    from: output_body[index_of[&connection.from.module]][connection.from.port],
                    // Sound that is already one signal goes into the sum's body for it.
                    to: match body_of[to][Half::Whole as usize] {
                        Some(past) if as_one => (past, 0),
                        _ => input_body[to][connection.to.port],
                    },
                    delayed: connection.delayed,
                    combines: connection.combines,
                    side: connection.side,
                    key: RingKey::Connection(id),
                }
            })
            .collect();
        for (module, halves) in body_of.iter().enumerate() {
            if specs[module].link_channels() == 0 {
                continue;
            }
            if let [Some(voice), Some(whole), ..] = *halves {
                joined.push(Joined {
                    from: (voice, bodies[voice].ports.outputs.len() - 1),
                    to: (whole, bodies[whole].ports.inputs.len() - 1),
                    delayed: false,
                    combines: Combines::Adds,
                    side: Side::Both,
                    key: RingKey::Link(ids[module]),
                });
            }
        }
        // The minimixers' hidden connections: from the body before into the module's first input
        // for sound, and its dry into the body after, which the module's first output for sound
        // goes into; where the module's own port is in its body, as it would be laid out with no
        // minimixer.
        for (module, mixer) in mixers.iter().enumerate() {
            let Some(mixer) = mixer else { continue };
            let spec = specs[module];
            let own_place = |half: Half, port: usize, input: bool| {
                let body = body_of[module][half as usize].expect("the module's own half");
                let laid = half_ports(spec, half);
                let index = if input { &laid.input_index } else { &laid.output_index };
                (body, index.iter().position(|&index| index == Some(port)).expect("the module's own port"))
            };
            let hidden = |from, to, which| Joined {
                from,
                to,
                delayed: false,
                combines: Combines::Adds,
                side: Side::Both,
                key: RingKey::Mixer(ids[module], which),
            };
            let before = body_of[module][Half::MixerIn as usize];
            let after = body_of[module][Half::MixerOut as usize];
            if let (Some(before), Some((port, _))) = (before, mixer.input) {
                joined.push(hidden((before, 0), own_place(spec.inputs()[port].half, port, true), 0));
            }
            if let (Some(before), Some(after)) = (before, after) {
                joined.push(hidden((before, 1), (after, 1), 1));
            }
            if let (Some(after), Some((port, _))) = (after, mixer.output) {
                joined.push(hidden(own_place(spec.outputs()[port].half, port, false), (after, 0), 2));
            }
            // For static auto gain: the input's gain into the body after, and where the module
            // reckons its own makeup, into the module, its makeup out of it into the body after,
            // each the last of the module's ports.
            if let (Some(before), Some(after)) = (before, after) {
                joined.push(hidden((before, 2), (after, 2), 3));
                if mixer.reckons {
                    let body = body_of[module][Half::Voice as usize].expect("a module of one half");
                    let ports = &bodies[body].ports;
                    let (last_in, last_out) = (ports.inputs.len() - 1, ports.outputs.len() - 1);
                    joined.push(hidden((before, 2), (body, last_in), 4));
                    joined.push(hidden((body, last_out), (after, 3), 5));
                }
            }
        }
        // A sum's body for sound that is already one signal gives its sound wherever the sum's
        // own voice body gives its own, the output's part of its minimixer among them, and hears
        // at its amplitude and dB whatever the voice body hears at its.
        for module in 0..ids.len() {
            let (Some(voice), Some(past)) =
                (body_of[module][Half::Voice as usize], body_of[module][Half::Whole as usize])
            else {
                continue;
            };
            if specs[module].link_channels() > 0 {
                continue;
            }
            let laid = half_ports(specs[module], Half::Voice);
            let at = |port: usize| laid.input_index.iter().position(|&index| index == Some(port));
            let gains = [(at(crate::modules::SummedVoices::AMPLITUDE), 1), (at(crate::modules::SummedVoices::DB), 2)];
            let mut twins = Vec::new();
            for connection in &joined {
                let twin = |from, to, key| Joined {
                    from,
                    to,
                    delayed: connection.delayed,
                    combines: connection.combines,
                    side: connection.side,
                    key,
                };
                if connection.from == (voice, 0) {
                    let key = match connection.key {
                        RingKey::Connection(id) => RingKey::PastOut(id),
                        RingKey::Mixer(id, _) => RingKey::Mixer(id, 6),
                        _ => continue,
                    };
                    twins.push(twin((past, 0), connection.to, key));
                }
                for (own, mine) in gains {
                    if own.is_some_and(|own| connection.to == (voice, own)) {
                        if let RingKey::Connection(id) = connection.key {
                            twins.push(twin(connection.from, (past, mine), RingKey::PastGain(id)));
                        }
                    }
                }
            }
            joined.extend(twins);
        }
        // Voices are numbered within their group, and split and built for as many as the engine
        // runs, spares and all; each group's voice v to shard v mod n.
        let channels = |source: ModuleId| {
            document.module(source).and_then(|spec| spec.note_channels()).unwrap_or(1).min(crate::module::MOST_LANES)
        };
        let most_running = group_keys
            .iter()
            .map(|&key| document.group_settings(key).running())
            .chain(sources.iter().map(|&source| channels(source)))
            .max()
            .unwrap_or(1);
        let shards = self.tasks.min(most_running).max(1);
        let mut voice_groups: Vec<VoiceGroup> = group_keys
            .iter()
            .map(|&key| {
                let settings = document.group_settings(key);
                let running = settings.running();
                VoiceGroup {
                    key,
                    notes: None,
                    keys: false,
                    settings,
                    running,
                    in_a_shard: running.div_ceil(shards),
                    blocks: Vec::new(),
                }
            })
            .chain(sources.iter().map(|&source| {
                let running = channels(source);
                VoiceGroup {
                    key: None,
                    notes: Some(source),
                    keys: document.module(source).is_some_and(|spec| spec.plays_keys()),
                    settings: VoiceSettings::default(),
                    running,
                    in_a_shard: running.div_ceil(shards),
                    blocks: Vec::new(),
                }
            }))
            .collect();

        // The patch as a graph of bodies, with and without its delayed connections.
        let mut to_all = vec![Vec::new(); bodies.len()];
        let mut to_undelayed = vec![Vec::new(); bodies.len()];
        let mut from_undelayed = vec![Vec::new(); bodies.len()];
        let mut feeds_itself = vec![false; bodies.len()];
        for connection in &joined {
            let (from, to) = (connection.from.0, connection.to.0);
            to_all[from].push(to);
            if !connection.delayed {
                to_undelayed[from].push(to);
                from_undelayed[to].push(from);
            }
            feeds_itself[from] |= from == to;
        }

        // The groups that play the notes their cables bring (docs/ideas.md, section 2.4): a group
        // whose note has its gate in connected from something copied for a source's notes, and
        // its pitch, velocity, and pressure in, where connected, from the same; each the body and
        // output that brings it.
        let lanes_of = |body: usize| {
            (bodies[body].per_voice && bodies[body].group >= group_keys.len()).then_some(bodies[body].group)
        };
        let mut found: Vec<(usize, usize, [Option<(usize, usize)>; 4])> = Vec::new();
        for (place, &key) in group_keys.iter().enumerate() {
            let Some(note) = document.group_note(key) else { continue };
            let Some(Some(body)) = body_of.get(index_of[&note]).map(|halves| halves[0]) else { continue };
            if !bodies[body].per_voice || bodies[body].group != place {
                continue;
            }
            let ins = [
                crate::modules::NoteSignals::PITCH_IN,
                crate::modules::NoteSignals::GATE_IN,
                crate::modules::NoteSignals::VELOCITY_IN,
                crate::modules::NoteSignals::PRESSURE_IN,
            ];
            let from = |input: usize, lanes: Option<usize>| {
                let (to, port) = *input_body[index_of[&note]].get(input)?;
                joined
                    .iter()
                    .filter(|connection| connection.to == (to, port) && !connection.delayed)
                    .find(|connection| {
                        lanes_of(connection.from.0).is_some_and(|of| lanes.is_none_or(|lanes| lanes == of))
                    })
                    .map(|connection| connection.from)
            };
            let Some(gate) = from(ins[1], None) else { continue };
            let lanes = lanes_of(gate.0).expect("found among the copies for notes");
            let ports = ins.map(|input| from(input, Some(lanes)));
            found.push((place, lanes, ports));
        }
        // Each stack's sources, block by block (engine/src/modules/notes/stack.rs): the source whose
        // copies feed the block's gate, without a delay, itself not a stack.
        let is_stack = |group: usize| {
            voice_groups[group]
                .notes
                .and_then(|source| document.module(source))
                .is_some_and(|spec| spec.stacked_sources() > 0)
        };
        let stacks: Vec<(usize, Vec<Option<usize>>)> = (0..voice_groups.len())
            .filter(|&group| is_stack(group))
            .map(|group| {
                let source = voice_groups[group].notes.expect("a stack is a source");
                let count = document.module(source).map_or(0, |spec| spec.stacked_sources());
                let blocks = (0..count)
                    .map(|k| {
                        let &(to, port) = input_body[index_of[&source]].get(crate::modules::Stack::gate(k))?;
                        joined.iter().filter(|connection| connection.to == (to, port) && !connection.delayed).find_map(
                            |connection| lanes_of(connection.from.0).filter(|&of| of != group && !is_stack(of)),
                        )
                    })
                    .collect();
                (group, blocks)
            })
            .collect();
        for (group, blocks) in stacks {
            voice_groups[group].blocks = blocks;
        }
        // Each source's gate, the output that gives note numbers, for the channels it copies.
        let gate_ports: Vec<Option<(usize, usize)>> = voice_groups
            .iter()
            .map(|group| {
                let source = group.notes.filter(|_| !group.keys)?;
                let module = *index_of.get(&source)?;
                let port = specs[module].outputs().iter().position(|output| output.numbers)?;
                output_body.get(module)?.get(port).copied()
            })
            .collect();
        // What comes after a group that plays its cables' notes runs after its notes are found,
        // in pieces cut where they begin and end: its voices and everything they reach. A group
        // whose cables come from after itself, or another such, cannot have them, and hears the
        // keys.
        let after = loop {
            let mut after = vec![false; bodies.len()];
            for (body, placed) in bodies.iter().enumerate() {
                after[body] = placed.per_voice && found.iter().any(|&(group, ..)| group == placed.group);
            }
            loop {
                let mut moved = false;
                for connection in &joined {
                    if after[connection.from.0] && !after[connection.to.0] {
                        after[connection.to.0] = true;
                        moved = true;
                    }
                }
                if !moved {
                    break;
                }
            }
            let before = found.len();
            found.retain(|(_, _, ports)| ports.iter().flatten().all(|&(body, _)| !after[body]));
            if found.len() == before {
                break after;
            }
        };

        // The channels each group's voices play: its cables', or the keys'.
        let keys_group = voice_groups.iter().position(|group| group.keys);
        let plays_from: Vec<Option<usize>> = (0..voice_groups.len())
            .map(|group| found.iter().find(|&&(cabled, ..)| cabled == group).map(|&(_, lanes, _)| lanes).or(keys_group))
            .collect();

        // The run order. Modules that can each reach the other are on a cycle together and form
        // one group; the groups come out of the search last first. What comes after a group that
        // plays its cables' notes is put after everything else, which a cycle never crosses, as
        // nothing before reaches what is after.
        let mut order = Vec::with_capacity(ids.len());
        let mut groups = Vec::new();
        let components: Vec<Vec<usize>> = strongly_connected(&to_all).into_iter().rev().collect();
        let (first, last): (Vec<Vec<usize>>, Vec<Vec<usize>>) =
            components.into_iter().partition(|members| !members.iter().any(|&body| after[body]));
        let split_group = first.len();
        for mut members in first.into_iter().chain(last) {
            let one_sample_at_a_time = members.len() > 1 || feeds_itself[members[0]];
            order_within(&mut members, &to_undelayed);
            groups.push(Group {
                slots: order.len()..order.len() + members.len(),
                one_sample_at_a_time,
                within_voices: false,
                program: None,
            });
            order.extend(members);
        }

        // Latency. The run order puts every module after what reaches it undelayed, so one pass
        // finds the longest path to each.
        let mut arrival = vec![0; bodies.len()];
        let mut departure = vec![0; bodies.len()];
        for &body in &order {
            arrival[body] = from_undelayed[body].iter().map(|&from| departure[from]).max().unwrap_or(0);
            let placed = &bodies[body];
            let (late, _) = crate::stacked::latency(
                document,
                ids[placed.module],
                specs[placed.module],
                placed.half,
                &self.config,
                factors[placed.module],
            );
            departure[body] = arrival[body] + late;
        }

        let mut memory = 0;
        let mut mirrors: Vec<((ModuleId, usize), usize)> = Vec::new();
        let mut slot_of = vec![0; bodies.len()];
        let mut slots = Vec::with_capacity(ids.len());
        let mut reporters = Vec::new();
        let mut slots_now = HashMap::new();
        let mut ports = Vec::new();
        let mut taps: Vec<Vec<Tap>> = Vec::with_capacity(ids.len());
        let mut firsts = Vec::new();
        let mut main_modules = Vec::with_capacity(ids.len());
        let mut shard_modules: Vec<Vec<Option<Box<dyn Module>>>> =
            (0..shards).map(|_| Vec::with_capacity(ids.len())).collect();
        let mut carried_modules = Vec::with_capacity(ids.len());
        let mut told = Vec::with_capacity(ids.len());
        // Buffers are counted apart for the audio thread's side and a shard's.
        let (mut main_inputs, mut main_outputs) = (0, 0);
        let (mut voiced_inputs, mut voiced_outputs) = (0, 0);
        for (slot, &body) in order.iter().enumerate() {
            let placed = &bodies[body];
            let module = placed.module;
            let built = match &placed.mixer {
                Some(mixer) => SpecToBuild::Own(&**mixer),
                None => spec_to_build(document, ids[module], specs[module]),
            };
            let spec: &dyn crate::ModuleSpec = &*built;
            let voiced = placed.per_voice;
            let group = &voice_groups[placed.group];
            let (patch_voices, in_a_shard) = (group.running, group.in_a_shard);
            let voices = if voiced { in_a_shard } else { 1 };
            // A module whose number of voices has changed, or whose spec has been replaced, is a
            // new module.
            // So is one undersampled otherwise than it was (engine/src/slowed.rs).
            let generation = document
                .generation(ids[module])
                .expect("the document's own module")
                .wrapping_add(crate::slowed::shape(document, ids[module]).map_or(0, |shape| shape.stamp()))
                .wrapping_add(crate::companded::shape(document, ids[module]).map_or(0, |shape| shape.stamp()))
                .wrapping_add(crate::mid_sided::shape(document, ids[module]).map_or(0, |shape| shape.stamp()));
            // Within an oversampled flow, built at its rate: a module whose rate has changed is a
            // new module.
            let factor = factors[module];
            let before = self.slots.get(&(ids[module], placed.half));
            let numbers = document.numbered_inputs(ids[module], &settled);
            let carried_from = before.and_then(|before| {
                (before.voices == voices
                    && before.numbers == numbers
                    && before.patch_voices == patch_voices
                    && before.group == (group.key, group.notes)
                    && before.shards == shards
                    && (before.per_voice == voiced || shards == 1)
                    && before.generation == generation
                    && before.factor == factor
                    && !self.renewing.contains(&ids[module]))
                .then_some(before.slot)
            });
            told.push(before.map(|before| before.slot));
            slot_of[body] = slot;
            slots_now.insert(
                (ids[module], placed.half),
                SlotBefore {
                    slot,
                    per_voice: voiced,
                    group: (group.key, group.notes),
                    shards,
                    voices,
                    patch_voices,
                    generation,
                    numbers,
                    factor,
                },
            );
            let new = carried_from.is_none();
            let (config, half, laid) = (&self.config, placed.half, &placed.ports);
            if voiced {
                main_modules.push(None);
                for (number, modules) in shard_modules.iter_mut().enumerate() {
                    let numbering = Numbering {
                        count: voices,
                        first: number,
                        stride: shards,
                        patch: patch_voices,
                        numbers,
                        copy: ids[module].copy(),
                        module: ids[module].number(),
                    };
                    modules.push(new.then(|| crate::zones::build(spec, half, config, factor, numbering, laid)));
                }
                memory += shards * crate::zones::memory(spec, half, config, factor, voices, laid);
            } else {
                let numbering = Numbering { module: ids[module].number(), ..Numbering::all(1).hearing(numbers).copied(ids[module].copy()) };
                main_modules.push(new.then(|| crate::zones::build(spec, half, config, factor, numbering, laid)));
                for modules in &mut shard_modules {
                    modules.push(None);
                }
                memory += crate::zones::memory(spec, half, config, factor, 1, laid);
            }
            carried_modules.push(carried_from);

            let (input_count, output_count) =
                if voiced { (&mut voiced_inputs, &mut voiced_outputs) } else { (&mut main_inputs, &mut main_outputs) };
            let (inputs, outputs) = (&placed.ports.inputs, &placed.ports.outputs);
            let input_firsts = Layout::firsts(inputs.iter().map(|input| input.signal.channels()), voices);
            let output_firsts = Layout::firsts(outputs.iter().map(|output| output.signal.channels()), voices);
            let inputs_end = *input_count + inputs.iter().map(|input| input.signal.channels() * voices).sum::<usize>();
            let outputs_end =
                *output_count + outputs.iter().map(|output| output.signal.channels() * voices).sum::<usize>();
            taps.push(
                outputs
                    .iter()
                    .zip(&output_firsts)
                    .map(|(output, &first)| Tap {
                        first: *output_count + first,
                        channels: output.signal.channels(),
                        phases: output.signal.factor(),
                        voices,
                        group: placed.group,
                    })
                    .collect(),
            );
            if spec.reports() {
                reporters.push(slot);
            }
            slots.push(Slot {
                module: ids[module],
                per_voice: voiced,
                group: placed.group,
                // A sum's body for sound that is already one signal is not where the sum's
                // amplitude and dB are found, by a tap or a rest: it hears them by `mirrors`.
                document_ports: if past_body(placed) {
                    vec![None; placed.ports.input_index.len()]
                } else {
                    placed.ports.input_index.clone()
                },
                document_outputs: placed.ports.output_index.clone(),
                voices,
                ports: ports.len()..ports.len() + inputs.len(),
                live: 0..0,
                heard: 0..0,
                input_firsts: firsts.len()..firsts.len() + inputs.len(),
                output_firsts: firsts.len() + inputs.len()..firsts.len() + inputs.len() + outputs.len(),
                inputs: *input_count..inputs_end,
                outputs: *output_count..outputs_end,
                feeds: 0..0,
                phases: factor,
                pure: spec.pure() && placed.half != Half::Whole,
                settles: false,
                watched: false,
                // A module within an oversampled flow advances its zone's samples a whole sample
                // of the host's at a time, never on a cycle's program.
                ticks: spec.ticks() && placed.half != Half::Whole && factor == 1,
            });
            for (index, (input, &first)) in inputs.iter().zip(&input_firsts).enumerate() {
                if let (true, Some(own)) = (past_body(placed), placed.ports.input_index[index]) {
                    mirrors.push(((ids[module], own), ports.len()));
                }
                ports.push(Port {
                    first: *input_count + first,
                    channels: input.signal.channels(),
                    base: input.signal.base(),
                    rest: match placed.ports.input_index[index] {
                        Some(own) => document.rest_set(ids[module].port(own)).unwrap_or(input.rest),
                        None => 0.0,
                    },
                    steps: input.steps,
                    map: input.map,
                    pace: match placed.ports.input_index[index] {
                        Some(_) if input.pace() == Pace::Beats => Pace::Beats,
                        Some(_) if document.tempo_synced(ids[module]) == Some(true) => input.pace(),
                        _ => Pace::Free,
                    },
                    sources: 0..0,
                    multiplying: 0,
                    inside: false,
                });
            }
            firsts.extend(input_firsts);
            firsts.extend(output_firsts);
            *input_count = inputs_end;
            *output_count = outputs_end;
        }

        // Connections. One arriving early is padded to arrive with the latest; a delayed one
        // carries its one sample and no padding.
        let mut rings_now = HashMap::new();
        let mut voiced_rings = Vec::new();
        let mut main_rings: Vec<Option<DelayRing>> = Vec::new();
        let mut carried_rings = Vec::new();
        let mut shard_rings: Vec<Vec<Option<DelayRing>>> = (0..shards).map(|_| Vec::new()).collect();
        let mut carried_voiced = Vec::new();
        let mut arriving_at: Vec<Vec<Source>> = ports.iter().map(|_| Vec::new()).collect();
        let (mut by_notes, mut by_note_prepared, mut by_note_held) = (Vec::new(), 0, 0);
        let mut fed_by: Vec<Vec<Feed>> = slots.iter().map(|_| Vec::new()).collect();
        for connection in &joined {
            let ((from, from_port), (to, to_port)) = (connection.from, connection.to);
            let (source, destination) = (&slots[slot_of[from]], &slots[slot_of[to]]);
            let tap = taps[slot_of[from]][from_port];
            let port = destination.ports.start + to_port;
            let channels = ports[port].channels;
            // Where the voices are summed: a sum's own body, or where its minimixer is in use the
            // body after it, which is then where its sound leaves. Into that body the sum's own
            // sound goes voice for voice, as any hidden connection of a minimixer does: taken
            // there as already summed, every voice of the body after heard all of them, and the
            // body's own voices were then summed again, so that a chord of n notes was n times as
            // loud again (Rory, 10 December 2026, a sampler whose velocity went to the sum's
            // minimixer: "clicks and other nasties ... an extra sum somewhere").
            let sums = {
                let of = &bodies[from];
                specs[of.module].sums_voices()
                    && match of.half {
                        Half::MixerOut => true,
                        Half::MixerIn => false,
                        _ => !matches!(connection.key, RingKey::Mixer(..)),
                    }
            };
            let summed = source.per_voice && sums;
            // What a sum's body for sound that is already one signal hears at its amplitude and
            // dB from every voice is the newest voice's, whatever brings it, as it is that voice's
            // gain the sound is to go through; a sum of the voices' would be a gain for each note.
            // What a warper does to a module for all voices is, likewise, the newest voice's.
            let modulation = body_spec(from).is_modulation()
                || body_spec(from).governs().is_some()
                || matches!(connection.key, RingKey::PastGain(_));
            // From its own voices into a module that hears them as one, as from another group's.
            let apart = source.group != destination.group || body_spec(to).hears_its_voices_as_one();
            // By note only from the source the group's voices play: its cables', or the keys.
            let by_note =
                voice_groups[destination.group].notes.is_none() && Some(source.group) == plays_from[destination.group];
            let delay = if connection.delayed { 1 } else { arrival[to] - departure[from] };
            // Into a stack's block for the source it comes from, at once.
            let into_block = (delay == 0
                && voice_groups[destination.group].blocks.get(to_port / 4).copied().flatten() == Some(source.group))
            .then_some(to_port / 4);
            let across = match (source.per_voice && !summed, destination.per_voice) {
                (true, true) if source.group != destination.group && into_block.is_some() => Across::Block,
                // From a source's notes into a group's voices, each voice its note's channel.
                (true, true) if source.group != destination.group && by_note => Across::ByNote,
                // From one group's voices into another's, as from beyond the voices.
                (true, true) if apart && modulation => Across::NewestAndSpread,
                (true, true) if apart => Across::SummedAndSpread,
                (true, true) => Across::Level,
                (true, false) if modulation => Across::Newest,
                (true, false) => Across::Summed,
                (false, true) if summed => Across::SummedAndSpread,
                (false, true) => Across::Spread,
                (false, false) if summed => Across::Summed,
                (false, false) => Across::Level,
            };
            let block = into_block.filter(|_| across == Across::Block).map(|block| {
                let running = voice_groups[destination.group].running;
                let made =
                    StackBlock { block: block as u8, group: destination.group, running, prepared: by_note_prepared };
                by_note_prepared += channels * running;
                made
            });
            let by_note = (across == Across::ByNote).then(|| {
                let running = voice_groups[destination.group].running;
                let made = ByNote {
                    group: destination.group,
                    running,
                    prepared: by_note_prepared,
                    held: by_note_held,
                    early: !after[from] && after[to],
                };
                by_note_prepared += channels * running;
                by_note_held += channels * running;
                made
            });
            let ring = (delay > 0).then(|| {
                let voiced = across.is_voiced(source);
                // By note, a ring for each voice that hears it, on the audio thread.
                let voices = match by_note {
                    Some(by_note) => by_note.running,
                    None if voiced => source.voices,
                    None => 1,
                };
                let first = if voiced { shard_rings[0].len() } else { main_rings.len() };
                let now = RingsBefore {
                    first,
                    count: channels * voices,
                    delay,
                    across,
                    voiced,
                    patch_voices: by_note.map_or(voice_groups[source.group].running, |by_note| by_note.running),
                    shards,
                };
                let renewed = self.renewing.contains(&ids[bodies[from].module])
                    || self.renewing.contains(&ids[bodies[to].module]);
                let before = self.rings.get(&connection.key).filter(|before| {
                    (before.count, before.delay, before.voiced, before.patch_voices, before.shards)
                        == (now.count, now.delay, now.voiced, now.patch_voices, now.shards)
                        && before.across == now.across
                        && !renewed
                });
                let storage = DelayRing::storage_len(delay, CHUNK);
                let make = || DelayRing::new(vec![0.0; storage].into_boxed_slice(), delay);
                for ring in 0..now.count {
                    let carried = before.map(|before| before.first + ring);
                    if voiced {
                        for rings in &mut shard_rings {
                            rings.push(carried.is_none().then(make));
                        }
                        carried_voiced.push(carried);
                    } else {
                        main_rings.push(carried.is_none().then(make));
                        carried_rings.push(carried);
                    }
                }
                let copies = if voiced { shards } else { 1 };
                memory += copies * now.count * storage * size_of::<f32>();
                if voiced {
                    voiced_rings.push(VoicedRings { first, channels, voices, group: source.group });
                }
                rings_now.insert(connection.key, now);
                let base = ports[port].base;
                fed_by[slot_of[from]].push(Feed {
                    tap,
                    channels,
                    side: connection.side,
                    base,
                    ring: first,
                    across,
                    by_note,
                });
                first
            });
            if let Some(by_note) = by_note {
                by_notes.push((by_note, ring, channels));
            }
            arriving_at[port].push(Source {
                tap,
                from: slot_of[from],
                ring,
                across,
                combines: connection.combines,
                side: connection.side,
                base: ports[port].base,
                by_note,
                block,
            });
        }
        // The buffers made ready by note come after one for each source and channel.
        let sources_count: usize = arriving_at.iter().map(Vec::len).sum();
        for source in arriving_at.iter_mut().flatten() {
            if let Some(by_note) = &mut source.by_note {
                by_note.prepared += 2 * sources_count;
            }
            if let Some(block) = &mut source.block {
                block.prepared += 2 * sources_count;
            }
        }

        let mut sources = Vec::new();
        for (port, arriving) in ports.iter_mut().zip(arriving_at) {
            let (adding, multiplying): (Vec<_>, Vec<_>) =
                arriving.into_iter().partition(|source| source.combines == Combines::Adds);
            port.sources = sources.len()..sources.len() + adding.len() + multiplying.len();
            port.multiplying = sources.len() + adding.len();
            sources.extend(adding);
            sources.extend(multiplying);
        }
        for group in groups.iter().filter(|group| group.one_sample_at_a_time) {
            for slot in group.slots.clone() {
                for port in slots[slot].ports.clone() {
                    ports[port].inside =
                        sources[ports[port].sources.clone()].iter().any(|source| group.slots.contains(&source.from));
                }
            }
        }
        let mut connected = Vec::new();
        for slot in &mut slots {
            let count = slot.output_firsts.len();
            slot.heard = connected.len()..connected.len() + count;
            connected.resize(connected.len() + count, false);
        }
        for connection in &joined {
            let (from, from_port) = connection.from;
            connected[slots[slot_of[from]].heard.start + from_port] = true;
        }
        let listened = connected.clone();
        let mut live = Vec::new();
        for slot in &mut slots {
            let first = live.len();
            live.extend(slot.ports.clone().filter(|&port| !ports[port].is_constant()));
            slot.live = first..live.len();
        }
        // What a pure module may keep, and whose outputs it asks after (section 5.4).
        for slot in 0..slots.len() {
            if !slots[slot].pure {
                continue;
            }
            let ports_here = &ports[slots[slot].ports.clone()];
            slots[slot].settles =
                ports_here.iter().all(|port| !matches!(port.map, Map::Pitch { .. }) && port.pace == Pace::Free);
            for port in ports_here {
                for source in &sources[port.sources.clone()] {
                    slots[source.from].watched = true;
                }
            }
        }
        let mut feeds = Vec::new();
        for (slot, fed) in slots.iter_mut().zip(fed_by) {
            slot.feeds = feeds.len()..feeds.len() + fed.len();
            feeds.extend(fed);
        }

        // What may stand still (docs/engine/planning.md, section 9). A gate is an option of a
        // choice that plays for all voices, into a modulation of nothing else whose minimum and
        // maximum nothing moves, and which, with no delay, multiplies a level that silences a
        // sound in the same body, or adds to such a level where nothing else adds and nothing
        // maps it.
        let output_body = body_of[index_of[&document.output()]][0].expect("the output has a body");
        let late = |connection: &Joined| connection.delayed || arrival[connection.to.0] != departure[connection.from.0];
        let mut arriving: HashMap<(usize, usize), Vec<&Joined>> = HashMap::new();
        for connection in &joined {
            arriving.entry(connection.to).or_default().push(connection);
        }
        let mut gates: Vec<Gate> = Vec::new();
        let mut gate_of: HashMap<(usize, usize, usize, Option<usize>), usize> = HashMap::new();
        let mut silenced: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for connection in &joined {
            let ((modulation, out), (body, level)) = (connection.from, connection.to);
            if late(connection) || out != 0 {
                continue;
            }
            let placed = &bodies[body];
            let Some(own) = placed.ports.input_index[level] else { continue };
            // Adding, the level must have nothing else added to it and no map, so that the
            // modulation's 0 is the level's.
            let level_rest = match connection.combines {
                Combines::Multiplies => None,
                Combines::Adds => {
                    let others_add = arriving[&(body, level)]
                        .iter()
                        .any(|other| other.combines == Combines::Adds && other.from != connection.from);
                    let port = slots[slot_of[body]].ports.start + level;
                    if others_add || ports[port].map != Map::Nothing {
                        continue;
                    }
                    Some(port)
                }
            };
            let sound =
                specs[placed.module].silences().into_iter().find_map(|(level, sound)| (level == own).then_some(sound));
            let Some(&(sound_body, sound)) = sound.and_then(|sound| input_body[placed.module].get(sound)) else {
                continue;
            };
            let Some(made) = specs[bodies[modulation].module].as_modulation() else { continue };
            if sound_body != body {
                continue;
            }
            let into = |port: usize| arriving.get(&(modulation, port)).map_or(&[][..], Vec::as_slice);
            if !into(Modulation::MINIMUM).is_empty() || !into(Modulation::MAXIMUM).is_empty() {
                continue;
            }
            let [signal] = into(Modulation::SIGNAL) else { continue };
            let (choice, option) = signal.from;
            if signal.combines != Combines::Adds
                || late(signal)
                || option == 0
                || bodies[choice].per_voice
                || !specs[bodies[choice].module].chunked()
            {
                continue;
            }
            let start = slots[slot_of[modulation]].ports.start;
            let minimum = start + Modulation::MINIMUM;
            let key = (slot_of[choice], option, minimum, level_rest);
            let gate = *gate_of.entry(key).or_insert_with(|| {
                gates.push(Gate {
                    choice: key.0,
                    port: option,
                    minimum,
                    maximum: start + Modulation::MAXIMUM,
                    lowest: made.lowest,
                    scale: made.scale(),
                    level: level_rest,
                });
                gates.len() - 1
            });
            let list = silenced.entry((body, sound)).or_default();
            if !list.contains(&gate) {
                list.push(gate);
            }
        }
        // A slot may stand still where every connection from it goes into a sound a gate
        // silences or into a slot that may stand still; none on a cycle, nor the output.
        let mut leaving: Vec<Vec<(usize, Option<&Vec<usize>>)>> = vec![Vec::new(); slots.len()];
        for connection in &joined {
            leaving[slot_of[connection.from.0]].push((slot_of[connection.to.0], silenced.get(&connection.to)));
        }
        let mut may = vec![false; slots.len()];
        if !gates.is_empty() {
            for group in groups.iter().filter(|group| !group.one_sample_at_a_time) {
                for slot in group.slots.clone() {
                    may[slot] = slot != slot_of[output_body] && !leaving[slot].is_empty();
                }
            }
            loop {
                let cannot: Vec<usize> = (0..slots.len())
                    .filter(|&slot| may[slot] && leaving[slot].iter().any(|&(to, gated)| gated.is_none() && !may[to]))
                    .collect();
                if cannot.is_empty() {
                    break;
                }
                for slot in cannot {
                    may[slot] = false;
                }
            }
        }
        let (mut stills, mut onward, mut gated) = (Vec::new(), Vec::new(), Vec::new());
        for slot in (0..slots.len()).rev().filter(|&slot| may[slot]) {
            let first = onward.len();
            for &(to, gates_here) in &leaving[slot] {
                let start = gated.len();
                gated.extend(gates_here.into_iter().flatten().copied());
                onward.push(Onward { to, gates: start..gated.len() });
            }
            stills.push(Still { slot, onward: first..onward.len() });
        }
        let chunked: Vec<usize> = order
            .iter()
            .enumerate()
            .filter(|&(_, &body)| specs[bodies[body].module].chunked())
            .map(|(slot, _)| slot)
            .collect();

        // A group runs within the shards if its members are all per voice and none hears
        // another across voices; phases are runs of such groups, cut where a member hears across
        // voices from a module earlier in the same run, which has to be finished first.
        let crosses_from = |slot: usize| {
            ports[slots[slot].ports.clone()].iter().flat_map(|port| {
                sources[port.sources.clone()]
                    .iter()
                    .filter(|source| source.across != Across::Level)
                    .map(|source| source.from)
            })
        };
        for group in &mut groups {
            group.within_voices = group
                .slots
                .clone()
                .all(|slot| slots[slot].per_voice && crosses_from(slot).all(|from| !group.slots.contains(&from)));
        }
        // A program for each cycle whose members all tick, within voices or all for all voices
        // (docs/engine/planning.md, section 6.1).
        let (mut ticks, mut places) = (Vec::new(), Vec::new());
        for group in groups.iter_mut().filter(|group| group.one_sample_at_a_time) {
            let global = group.slots.clone().all(|slot| !slots[slot].per_voice);
            if !(group.within_voices || global) {
                continue;
            }
            let start = ticks.len();
            let made = group.slots.clone().all(|slot| {
                program_member(slot, &slots[slot], &ports, &sources, &feeds, &firsts, &mut ticks, &mut places)
            });
            if made {
                group.program = Some(start..ticks.len());
            } else {
                ticks.truncate(start);
            }
        }
        let mut phases: Vec<Phase> = Vec::new();
        let mut split_phase = None;
        for (index, group) in groups.iter().enumerate() {
            if index == split_group {
                split_phase = Some(phases.len());
            }
            let joins = index != split_group
                && phases.last().is_some_and(|phase| {
                    phase.side_by_side == group.within_voices
                        && (!group.within_voices || {
                            let begun = groups[phase.groups.start].slots.start;
                            group.slots.clone().all(|slot| crosses_from(slot).all(|from| from < begun))
                        })
                });
            match phases.last_mut() {
                Some(phase) if joins => phase.groups.end = index + 1,
                _ => phases.push(Phase { groups: index..index + 1, side_by_side: group.within_voices }),
            }
        }

        let split_phase = split_phase.unwrap_or(phases.len());
        let cabled: Vec<Cabled> = found
            .iter()
            .map(|&(group, lanes, ports)| Cabled {
                group,
                lanes,
                taps: ports.map(|port| port.map(|(body, output)| taps[slot_of[body]][output])),
            })
            .collect();
        let source_gates: Vec<Option<Tap>> =
            gate_ports.iter().map(|port| port.map(|(body, output)| taps[slot_of[body]][output])).collect();
        let prepared = 2 * sources.len() + by_note_prepared;
        memory += (main_inputs + main_outputs + 2 + prepared) * size_of::<Buffer>()
            + by_note_held * size_of::<f32>()
            + shards * (voiced_inputs + voiced_outputs + 1) * size_of::<Buffer>();

        self.slots = slots_now;
        self.rings = rings_now;
        self.renewing.clear();

        let mut main_scratch = vec![[0.0; CHUNK]; main_inputs];
        let mut voiced_scratch = vec![[0.0; CHUNK]; voiced_inputs];
        for slot in &slots {
            let scratch = if slot.per_voice { &mut voiced_scratch } else { &mut main_scratch };
            for port in ports[slot.ports.clone()].iter().filter(|port| port.is_constant()) {
                let buffers = port.first..port.first + port.channels * slot.voices;
                scratch[buffers].fill([port.rest; CHUNK]);
            }
        }

        let slot_count = slots.len();
        let shard_state: Vec<Shard> = shard_modules
            .into_iter()
            .zip(shard_rings)
            .enumerate()
            .map(|(number, (modules, rings))| Shard {
                number,
                modules,
                rings,
                inputs: voiced_scratch.clone(),
                outputs: vec![[0.0; CHUNK]; voiced_outputs],
                steady: vec![None; voiced_outputs],
                changed: vec![true; voiced_outputs],
                asking: vec![Asking::default(); slot_count],
                trying: vec![Asking::default(); slot_count],
                once: [0; MOST_LANES],
                whole: [0; MOST_LANES],
                brought: [0.0; CHUNK],
                sounding: vec![[0; MOST_LANES]; voice_groups.len()],
                counts: vec![0; voice_groups.len()],
                notes: vec![[Note::NONE; MOST_LANES]; voice_groups.len()],
                unsound: vec![false; slot_count],
            })
            .collect();

        let rests: Vec<Rest> = ports.iter().map(|port| Rest::at(port.rest)).collect();
        let output = &slots[slot_of[output_body]];
        let gate_count = gates.len();
        Box::new(Handover {
            plan: Plan {
                heard: output.inputs.start,
                output: output.module,
                voice_groups,
                cabled,
                source_gates,
                split_phase,
                bend_range: document.bend_range(),
                wheel_start: document.wheel_start(),
                note_seed: document.note_seed(),
                shards,
                sample_rate: self.config.sample_rate,
                aliases,
                copies,
                mirrors,
                latency: arrival[output_body],
                slots,
                live,
                connected,
                listened,
                tapped: vec![false; slot_count],
                groups,
                phases,
                ports,
                sources,
                feeds,
                ticks,
                places,
                firsts,
                voiced_rings,
                by_notes,
                reporters,
                chunked,
                gates,
                stills,
                onward,
                gated,
                memory,
            },
            main: Main {
                modules: main_modules,
                rings: main_rings,
                inputs: main_scratch,
                outputs: vec![[0.0; CHUNK]; main_outputs],
                steady: vec![None; main_outputs],
                changed: vec![true; main_outputs],
                asking: vec![Asking::default(); slot_count],
                trying: vec![Asking::default(); slot_count],
                brought: [0.0; CHUNK],
                one: [0.0; CHUNK],
                prepared: vec![[0.0; CHUNK]; prepared],
                prepared_steady: vec![None; prepared],
                prepared_changed: vec![true; prepared],
                held: vec![0.0; by_note_held],
                unsound: vec![false; slot_count],
                still: vec![false; slot_count],
                closed: vec![false; gate_count],
            },
            shards: shard_state,
            carried: Carried { modules: carried_modules, rings: carried_rings, voiced: carried_voiced, told },
            unsettled: vec![false; rests.len()],
            rests,
            settling: 0,
            unsound_at: vec![None; slot_count],
        })
    }
}

/// The strongly connected components of a graph, by Tarjan's algorithm: the sets of nodes that
/// can each reach every other in the set. They come out in reverse topological order, so that a
/// component comes before every component that reaches it.
///
/// The search keeps its own stack and does not recurse, so a long chain of modules cannot
/// overflow the thread's.
fn strongly_connected(to: &[Vec<usize>]) -> Vec<Vec<usize>> {
    const UNVISITED: usize = usize::MAX;
    let mut index = vec![UNVISITED; to.len()];
    let mut lowest = vec![0; to.len()];
    let mut open = Vec::new();
    let mut is_open = vec![false; to.len()];
    let mut visited = 0;
    let mut found = Vec::new();
    // Each entry is a node and how many of its successors have been looked at.
    let mut search: Vec<(usize, usize)> = Vec::new();

    for root in 0..to.len() {
        if index[root] != UNVISITED {
            continue;
        }
        search.push((root, 0));
        while let Some(&(node, looked_at)) = search.last() {
            if looked_at == 0 {
                index[node] = visited;
                lowest[node] = visited;
                visited += 1;
                open.push(node);
                is_open[node] = true;
            }
            if let Some(&next) = to[node].get(looked_at) {
                search.last_mut().expect("the search is not empty").1 += 1;
                if index[next] == UNVISITED {
                    search.push((next, 0));
                } else if is_open[next] {
                    lowest[node] = lowest[node].min(index[next]);
                }
                continue;
            }
            search.pop();
            if let Some(&(parent, _)) = search.last() {
                lowest[parent] = lowest[parent].min(lowest[node]);
            }
            if lowest[node] == index[node] {
                let mut component = Vec::new();
                loop {
                    let member = open.pop().expect("the node is still open");
                    is_open[member] = false;
                    component.push(member);
                    if member == node {
                        break;
                    }
                }
                found.push(component);
            }
        }
    }
    found
}

/// Puts the members of a group in an order where each comes after the members that reach it
/// undelayed. Of the members ready at once, the oldest goes first.
fn order_within(members: &mut Vec<usize>, to_undelayed: &[Vec<usize>]) {
    members.sort_unstable();
    let mut waiting_on: Vec<usize> = vec![0; members.len()];
    for &member in members.iter() {
        for next in &to_undelayed[member] {
            if let Ok(position) = members.binary_search(next) {
                waiting_on[position] += 1;
            }
        }
    }
    let mut ordered = Vec::with_capacity(members.len());
    let mut placed = vec![false; members.len()];
    for _ in 0..members.len() {
        let ready = (0..members.len())
            .find(|&position| !placed[position] && waiting_on[position] == 0)
            .expect("a document has no cycle among its undelayed connections");
        placed[ready] = true;
        ordered.push(members[ready]);
        for next in &to_undelayed[members[ready]] {
            if let Ok(position) = members.binary_search(next) {
                waiting_on[position] -= 1;
            }
        }
    }
    *members = ordered;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chain_is_so_many_components_of_one() {
        let found = strongly_connected(&[vec![1], vec![2], vec![]]);
        assert_eq!(found, [vec![2], vec![1], vec![0]]);
    }

    #[test]
    fn a_cycle_is_one_component() {
        let mut found = strongly_connected(&[vec![1], vec![2], vec![0, 3], vec![]]);
        found.iter_mut().for_each(|component| component.sort_unstable());
        assert_eq!(found, [vec![3], vec![0, 1, 2]]);
    }

    #[test]
    fn a_long_chain_does_not_overflow_the_stack() {
        let length = 200_000;
        let chain: Vec<Vec<usize>> =
            (0..length).map(|node| if node + 1 < length { vec![node + 1] } else { vec![] }).collect();
        assert_eq!(strongly_connected(&chain).len(), length);
    }

    #[test]
    fn within_a_group_the_oldest_ready_member_goes_first() {
        // 5 feeds 2 and 9; 2 and 9 feed 7; 7 feeds 5 by a delayed connection, which is left out.
        let mut to = vec![Vec::new(); 10];
        to[5] = vec![9, 2];
        to[2] = vec![7];
        to[9] = vec![7];
        let mut members = vec![7, 9, 5, 2];
        order_within(&mut members, &to);
        assert_eq!(members, [5, 2, 9, 7]);
    }
}

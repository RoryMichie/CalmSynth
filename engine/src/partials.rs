//! Partials (docs/engine/partials.md): lists of sines, worked on a frame at a time in memory
//! shared along a chain of modules, and never carried through the planner.
//!
//! A port of [`Signal::Partials`] is a cable to the player and to the document, which holds that
//! it joins only another; an input fed by two or more has them merged. Before a patch is planned, every chain of
//! modules joined by partials becomes one hidden module, a [`Chain`]
//! ([`Document::with_partials`](crate::Document::with_partials)), whose inputs and outputs are its
//! members' others. The chain keeps a [`List`] for each member, for each voice, and every
//! [`FRAME`] samples, counted from the note, runs its members in their order: a source fills its
//! list, a shaper reads the list before it and fills its own, and the render reads the last.
//! Between frames only what makes sound runs, a sample at a time. So the planner and the reference
//! play a chain as one module, and a partial costs its arithmetic and nothing to move.
//!
//! A member's inputs that are not partials are read once a frame, at the frame's first sample:
//! partials are worked at a frame's rate, 750 times a second at 48 kHz, which a render's straight
//! lines between frames make smooth (docs/principles.md, section 4, has the exception). The one
//! member that hears sound, a source that makes partials of what comes in
//! ([`ModuleSpec::partial_listens`]), is given that input every sample, both sides
//! ([`Unit::listen`]), and a chain is as late as the latest of its members.
//!
//! [`Signal::Partials`]: crate::Signal::Partials

use std::sync::Arc;

use crate::ModuleId;
use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Signal, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};

/// The most partials a list may hold: the most a render may be set to (docs/engine/partials.md,
/// section 10.1).
pub const MOST: usize = 8192;
/// How many a list holds where no render says otherwise.
pub const DEFAULT: usize = 1024;
/// Samples to a frame: how often a chain works its partials out.
pub const FRAME: usize = 64;

/// The most inputs of partials a module has: the auto morph's five.
pub const MOST_INPUTS: usize = 5;

/// The kind of the hidden module a chain is.
pub const CHAIN: &str = "partials chain";

/// Where a module that multiplies partials takes a copy for one that cannot sound, with `skip` on:
/// half the rate, at or above which the render hears nothing (docs/engine/partials.md, section
/// 10.1); with it off, nowhere.
pub fn unheard(config: &EngineConfig, skip: bool) -> f32 {
    if skip { (0.5 * config.sample_rate) as f32 } else { f32::INFINITY }
}

/// Whether a module hears or gives partials.
pub fn carries(spec: &dyn ModuleSpec) -> bool {
    spec.inputs().iter().any(|input| input.signal == Signal::Partials)
        || spec.outputs().iter().any(|output| output.signal == Signal::Partials)
}

/// Whether output `port` of a module gives partials.
pub fn gives(spec: &dyn ModuleSpec, port: usize) -> bool {
    spec.outputs().get(port).is_some_and(|output| output.signal == Signal::Partials)
}

/// One partial's fields.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Partial {
    /// In hertz.
    pub frequency: f32,
    /// The sine's peak: 1 is a sine from -1 to 1, below 0 a sine turned over, 0 nothing.
    pub amplitude: f32,
    /// From -1 to 1, a balance as the pan module's.
    pub pan: f32,
    /// In cycles, added to where the sine is.
    pub phase: f32,
    /// Which partial it is, 1 for the fundamental; 0 for an empty slot.
    pub number: f32,
}

impl Partial {
    /// Whether the slot holds nothing: number 0 at no amplitude.
    #[inline(always)]
    pub fn empty(&self) -> bool {
        self.amplitude == 0.0 && self.number == 0.0
    }

    /// This partial moved `weight` of the way to `to`: 0 is this one, 1 the other. The number is
    /// this one's.
    #[inline(always)]
    pub fn towards(self, to: Self, weight: f32) -> Self {
        if weight >= 1.0 {
            return Self { number: self.number, ..to };
        }
        if weight <= 0.0 {
            return self;
        }
        let between = |a: f32, b: f32| a + (b - a) * weight;
        Self {
            frequency: between(self.frequency, to.frequency),
            amplitude: between(self.amplitude, to.amplitude),
            pan: between(self.pan, to.pan),
            phase: between(self.phase, to.phase),
            number: self.number,
        }
    }
}

/// A list of partials, field by field: slot `at` of each array is one partial. Slots from `len`
/// on are empty, and are never read. Every list of a chain holds as many slots, its capacity.
#[derive(Clone, Debug)]
pub struct List {
    pub frequency: Box<[f32]>,
    pub amplitude: Box<[f32]>,
    pub pan: Box<[f32]>,
    pub phase: Box<[f32]>,
    pub number: Box<[f32]>,
    pub len: usize,
}

impl Default for List {
    fn default() -> Self {
        Self::new(DEFAULT)
    }
}

impl List {
    /// Bytes a list of `capacity` slots allocates.
    pub const fn memory(capacity: usize) -> usize {
        5 * capacity * std::mem::size_of::<f32>()
    }

    /// An empty list of `capacity` slots. It allocates, and is made only when a module is built.
    pub fn new(capacity: usize) -> Self {
        let slots = || vec![0.0; capacity].into_boxed_slice();
        Self { frequency: slots(), amplitude: slots(), pan: slots(), phase: slots(), number: slots(), len: 0 }
    }

    /// How many slots it holds.
    #[inline(always)]
    pub fn capacity(&self) -> usize {
        self.frequency.len()
    }

    #[inline(always)]
    pub fn get(&self, at: usize) -> Partial {
        if at >= self.len {
            return Partial::default();
        }
        Partial {
            frequency: self.frequency[at],
            amplitude: self.amplitude[at],
            pan: self.pan[at],
            phase: self.phase[at],
            number: self.number[at],
        }
    }

    #[inline(always)]
    pub fn set(&mut self, at: usize, p: Partial) {
        self.frequency[at] = p.frequency;
        self.amplitude[at] = p.amplitude;
        self.pan[at] = p.pan;
        self.phase[at] = p.phase;
        self.number[at] = p.number;
    }

    /// This list made of `count` lists, `list(k)` the k-th, taken in turn: slot 0 of each, then
    /// slot 1 of each, a list passed over once it has no more, until every slot is taken or the
    /// list is full. So every partial of each is kept where they fit, and where they do not, each
    /// list keeps its lowest slots alike. Every partial keeps its number.
    pub fn merge_from<'a>(&mut self, count: usize, list: impl Fn(usize) -> &'a List) {
        let longest = (0..count).map(|k| list(k).len).max().unwrap_or(0);
        let most = self.capacity();
        let mut at = 0;
        'rounds: for slot in 0..longest {
            for k in 0..count {
                let from = list(k);
                if slot < from.len {
                    if at == most {
                        break 'rounds;
                    }
                    self.set(at, from.get(slot));
                    at += 1;
                }
            }
        }
        self.len = at;
    }

    /// This list made the same as `other`, up to its length.
    pub fn copy_from(&mut self, other: &List) {
        let n = other.len;
        self.frequency[..n].copy_from_slice(&other.frequency[..n]);
        self.amplitude[..n].copy_from_slice(&other.amplitude[..n]);
        self.pan[..n].copy_from_slice(&other.pan[..n]);
        self.phase[..n].copy_from_slice(&other.phase[..n]);
        self.number[..n].copy_from_slice(&other.number[..n]);
        self.len = n;
    }
}

/// What a member is given for a frame.
pub struct Context<'a> {
    /// The note its voice plays.
    pub note: &'a Note,
    /// Its own inputs that are not partials, in their order, as they stand at the frame's first
    /// sample: the first channel of each.
    pub values: &'a [f32],
    /// The lists at its inputs of partials, in their order; an empty list where nothing comes.
    pub lists: &'a [&'a List],
    /// Seconds a frame lasts.
    pub seconds: f32,
    /// Samples since the voice's first note, or since it ended: the clock a render's sines begin
    /// from (calmsynth_dsp::additive), so a member may start a partial at a phase it chooses at a
    /// time it chooses.
    pub time: u64,
    /// Whether what comes in still belongs to the voice: its key is held, a module outside the
    /// chain holds the voice (`Note::held`), as an envelope moving the source's level, or a
    /// member before this one in the chain holds it, as envelopes releasing. A member that holds the
    /// voice by what it hears, as the delays do, hears nothing once this is false, so a source
    /// that gives on after its key does not hold the voice for ever.
    pub live: bool,
    /// Whether the chain plays for all voices: then there is no voice to let go, and what comes
    /// in is always to be heard.
    pub global: bool,
}

impl Context<'_> {
    /// The list at its first input of partials.
    pub fn list(&self) -> &List {
        self.lists[0]
    }
}

/// One voice of a member of a chain: what it does to partials, once a frame, and the sound it
/// makes, once a sample.
pub trait Unit: Send {
    /// A frame: it fills `out`, its list, where it gives partials; a member that does not is
    /// handed a list it may use as it likes.
    fn frame(&mut self, context: &Context<'_>, out: &mut List);

    /// A sample of its outputs that are not partials, channel after channel, port after port,
    /// given its own inputs at that sample.
    fn sample(&mut self, values: &[f32], out: &mut [f32]) {
        let _ = values;
        out.fill(0.0);
    }

    /// A sample of the input it hears as sound ([`ModuleSpec::partial_listens`]), each side's,
    /// before the frame that begins at that sample: for a member that makes partials of what
    /// comes in, and no other.
    fn listen(&mut self, left: f32, right: f32) {
        let _ = (left, right);
    }

    /// A key is pressed for this voice, `first` where none was held.
    fn note_on(&mut self, first: bool) {
        let _ = first;
    }

    /// The voice has ended.
    fn ended(&mut self) {}

    /// Whether the voice has more to say after its key is up.
    fn holds(&self) -> bool {
        false
    }
}

/// A member of a chain: a module of the document, and where it is joined.
#[derive(Clone, Debug)]
pub struct Member {
    pub id: ModuleId,
    pub spec: Arc<dyn ModuleSpec>,
    /// For each of its inputs of partials, in their order, the members that feed it, by their
    /// places in the chain, in the chain's order; none where nothing does. Two or more are merged
    /// ([`List::merge_from`]).
    pub fed_by: Vec<Vec<usize>>,
    /// Its inputs that are not partials, by its port numbers, in order.
    pub own_inputs: Vec<usize>,
    /// Its outputs that are not partials, by its port numbers, in order.
    pub own_outputs: Vec<usize>,
    /// Bypassed: it passes its first list on as it came.
    pub bypassed: bool,
}

impl Member {
    fn gives(&self) -> bool {
        self.spec.outputs().iter().any(|output| output.signal == Signal::Partials)
    }
}

/// A chain of modules joined by partials, played as one: its members in an order in which every
/// member comes after what feeds it. Its inputs are its members' inputs that are not partials,
/// member by member, and its outputs likewise.
#[derive(Clone, Debug)]
pub struct Chain {
    pub members: Vec<Member>,
    pub voicing: Voicing,
    /// How many slots each of its lists holds: the most any render among its members is set to,
    /// and [`DEFAULT`] where none says.
    pub capacity: usize,
    /// Where each member's ports are among the chain's, worked out once with it.
    shape: Arc<Shape>,
}

impl Chain {
    pub fn new(members: Vec<Member>, voicing: Voicing) -> Self {
        let shape = Arc::new(Shape::of(&members));
        let capacity =
            members.iter().filter_map(|member| member.spec.partials_capacity()).max().unwrap_or(DEFAULT).clamp(1, MOST);
        Self { members, voicing, capacity, shape }
    }

    /// The chain's port of member `member`'s input `port`, where it is one of the chain's.
    pub fn input_of(&self, member: usize, port: usize) -> Option<usize> {
        let before: usize = self.members[..member].iter().map(|m| m.own_inputs.len()).sum();
        self.members[member].own_inputs.iter().position(|&own| own == port).map(|at| before + at)
    }

    /// The chain's port of member `member`'s output `port`.
    pub fn output_of(&self, member: usize, port: usize) -> Option<usize> {
        let before: usize = self.members[..member].iter().map(|m| m.own_outputs.len()).sum();
        self.members[member].own_outputs.iter().position(|&own| own == port).map(|at| before + at)
    }
}

impl ModuleSpec for Chain {
    fn name(&self) -> &'static str {
        CHAIN
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = Vec::new();
        for member in &self.members {
            let theirs = member.spec.inputs();
            inputs.extend(member.own_inputs.iter().map(|&port| theirs[port]));
        }
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        let mut outputs = Vec::new();
        for member in &self.members {
            let theirs = member.spec.outputs();
            outputs.extend(member.own_outputs.iter().map(|&port| theirs[port]));
        }
        outputs
    }

    fn voicing(&self) -> Voicing {
        self.voicing
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    /// As late as the latest of what reaches any member: a member is late by its own and by the
    /// latest of what feeds it. Lists are not held back for one another, so partials that meet
    /// from members late by different amounts meet as they come.
    fn latency(&self, config: &EngineConfig) -> usize {
        let mut late = vec![0; self.members.len()];
        for (at, member) in self.members.iter().enumerate() {
            let fed = member.fed_by.iter().flatten().filter(|&&from| from < at).map(|&from| late[from]).max();
            late[at] = fed.unwrap_or(0) + member.spec.latency(config);
        }
        late.into_iter().max().unwrap_or(0)
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let capacity = self.capacity;
        let units: usize = self.members.iter().map(|member| member.spec.partial_unit_memory(config, capacity)).sum();
        let lists = (self.members.len() + 2 + self.shape.merges) * List::memory(capacity);
        let scratch = (self.shape.inputs + self.shape.most_out) * std::mem::size_of::<f32>();
        let boxes = self.members.len() * (std::mem::size_of::<Box<dyn Unit>>() + std::mem::size_of::<List>());
        Each::<ChainVoice>::memory(voices) + voices * (units + lists + scratch + boxes)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let shape = &self.shape;
        let seconds = (FRAME as f64 / config.sample_rate) as f32;
        let capacity = self.capacity;
        Each::build(numbering.count, || ChainVoice {
            units: self
                .members
                .iter()
                .map(|member| member.spec.partial_unit(config, capacity).unwrap_or_else(|| Box::new(Silent)))
                .collect(),
            lists: self.members.iter().map(|_| List::new(capacity)).collect(),
            spare: List::new(capacity),
            empty: List::new(capacity),
            merged: (0..shape.merges).map(|_| List::new(capacity)).collect(),
            values: vec![0.0; shape.inputs].into_boxed_slice(),
            made: vec![0.0; shape.most_out].into_boxed_slice(),
            shape: Arc::clone(shape),
            since: 0,
            clock: 0,
            seconds,
            global: self.voicing != Voicing::PerVoice,
        })
    }
}

/// Where each member's ports are among the chain's, worked out once.
#[derive(Debug)]
struct Shape {
    members: Vec<Placing>,
    inputs: usize,
    most_out: usize,
    /// The most inputs of partials of one member fed by two or more: the lists set aside to
    /// merge them in.
    merges: usize,
    /// The members that hear an input as sound: each its place, that input among the chain's,
    /// and whether it has two sides.
    listeners: Vec<(usize, usize, bool)>,
    /// The members with a ratio and a linear pitch (engine/src/tuned.rs): where each's hertz,
    /// ratio, and linear pitch are among the chain's inputs.
    tuned: Vec<crate::tuned::Ports>,
    /// The members that make sound as well as partials, which are worked every sample; the
    /// chain's inputs that are theirs; and those of `tuned` that are theirs. Every other input
    /// is read only at a frame's first sample, so only these are taken between: a long chain of
    /// envelopes reads nine inputs a member a frame, not a sample.
    sampling: Vec<usize>,
    sampled: Vec<usize>,
    tuned_sampled: Vec<usize>,
}

#[derive(Debug)]
struct Placing {
    first_in: usize,
    ins: usize,
    first_out: usize,
    out_channels: Vec<usize>,
    fed_by: Vec<Vec<usize>>,
    gives: bool,
    bypassed: bool,
}

impl Shape {
    fn of(members: &[Member]) -> Self {
        let (mut first_in, mut first_out, mut most_out, mut merges) = (0, 0, 0, 0);
        let mut listeners = Vec::new();
        let mut tuned = Vec::new();
        let members = members
            .iter()
            .enumerate()
            .map(|(place, member)| {
                if let Some(port) = member.spec.partial_listens() {
                    if let Some(at) = member.own_inputs.iter().position(|&own| own == port) {
                        let stereo = member.spec.inputs()[port].signal.channels() > 1;
                        listeners.push((place, first_in + at, stereo));
                    }
                }
                tuned.extend(crate::tuned::chain_ports(&member.spec.inputs(), &member.own_inputs, first_in));
                merges = merges.max(member.fed_by.iter().take(MOST_INPUTS).filter(|fed| fed.len() > 1).count());
                let outputs = member.spec.outputs();
                let out_channels: Vec<usize> =
                    member.own_outputs.iter().map(|&port| outputs[port].signal.channels()).collect();
                most_out = most_out.max(out_channels.iter().sum());
                let placing = Placing {
                    first_in,
                    ins: member.own_inputs.len(),
                    first_out,
                    out_channels,
                    fed_by: member.fed_by.clone(),
                    gives: member.gives(),
                    bypassed: member.bypassed,
                };
                first_in += member.own_inputs.len();
                first_out += member.own_outputs.len();
                placing
            })
            .collect();
        let members: Vec<Placing> = members;
        let sampling: Vec<usize> = (0..members.len()).filter(|&m| !members[m].out_channels.is_empty()).collect();
        let sampled: Vec<usize> =
            sampling.iter().flat_map(|&m| members[m].first_in..members[m].first_in + members[m].ins).collect();
        let tuned_sampled = (0..tuned.len()).filter(|&t| sampled.contains(&tuned[t].hertz)).collect();
        Self { members, inputs: first_in, most_out, merges, listeners, tuned, sampling, sampled, tuned_sampled }
    }
}

struct ChainVoice {
    units: Vec<Box<dyn Unit>>,
    lists: Vec<List>,
    spare: List,
    empty: List,
    /// Where an input of partials fed by two or more has them merged, one for each such input of
    /// the member being worked.
    merged: Vec<List>,
    /// Every input of the chain at the sample being worked, and a member's outputs at it.
    values: Box<[f32]>,
    made: Box<[f32]>,
    shape: Arc<Shape>,
    /// Samples since the voice's note, from which frames are counted; and since its first note
    /// or its end, the render's clock.
    since: usize,
    clock: u64,
    seconds: f32,
    global: bool,
}

impl Voice for ChainVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let span = outputs.span();
        let shape = Arc::clone(&self.shape);
        for k in 0..span {
            let framing = self.since.is_multiple_of(FRAME);
            if framing {
                for (port, value) in self.values.iter_mut().enumerate() {
                    *value = inputs.channel(port, 0)[k];
                }
                // hertz played = hertz * ratio + linear pitch, for each member that has them.
                for ports in &shape.tuned {
                    let linear = ports.linear.map_or(0.0, |linear| self.values[linear]);
                    self.values[ports.hertz] = self.values[ports.hertz] * self.values[ports.ratio] + linear;
                }
            } else {
                // Between frames only what the members that make sound read.
                for &port in &shape.sampled {
                    self.values[port] = inputs.channel(port, 0)[k];
                }
                for &t in &shape.tuned_sampled {
                    let ports = &shape.tuned[t];
                    let linear = ports.linear.map_or(0.0, |linear| self.values[linear]);
                    self.values[ports.hertz] = self.values[ports.hertz] * self.values[ports.ratio] + linear;
                }
            }
            for &(member, port, stereo) in &shape.listeners {
                let left = inputs.channel(port, 0)[k];
                let right = if stereo { inputs.channel(port, 1)[k] } else { left };
                self.units[member].listen(left, right);
            }
            if framing {
                self.frame(note, &shape);
            }
            for &member in &shape.sampling {
                let placing = &shape.members[member];
                let channels: usize = placing.out_channels.iter().sum();
                let values = &self.values[placing.first_in..placing.first_in + placing.ins];
                self.units[member].sample(values, &mut self.made[..channels]);
                let mut at = 0;
                for (place, &count) in placing.out_channels.iter().enumerate() {
                    for channel in 0..count {
                        outputs.channel(placing.first_out + place, channel)[k] = self.made[at];
                        at += 1;
                    }
                }
            }
            self.since += 1;
            self.clock += 1;
        }
    }

    fn note_on(&mut self, first: bool) {
        self.since = 0;
        if first {
            self.clock = 0;
        }
        for unit in &mut self.units {
            unit.note_on(first);
        }
    }

    fn ended(&mut self) {
        self.clock = 0;
        for unit in &mut self.units {
            unit.ended();
        }
    }

    fn holds(&self) -> bool {
        self.units.iter().any(|unit| unit.holds())
    }

    /// Never: what a chain's members hold by, its own key and what holds it outside, it is told
    /// (`Note::held`), and counting them back would hold the voice for ever.
    fn holds_of_itself(&self) -> bool {
        false
    }
}

impl ChainVoice {
    /// Every member's frame, in the chain's order.
    fn frame(&mut self, note: &Note, shape: &Shape) {
        let mut live = note.gate || note.held;
        for (member, placing) in shape.members.iter().enumerate() {
            // The member's own list is set aside while it is filled, so the lists before it may
            // be read meanwhile; the spare takes its place, and they change back after.
            std::mem::swap(&mut self.lists[member], &mut self.spare);
            {
                // An input fed by two or more has them merged first, into a list of its own.
                let mut merging = 0;
                for from in placing.fed_by.iter().take(MOST_INPUTS) {
                    if from.len() > 1 {
                        let lists = &self.lists;
                        self.merged[merging].merge_from(from.len(), |k| &lists[from[k]]);
                        merging += 1;
                    }
                }
                let mut fed: [&List; MOST_INPUTS] = [&self.empty; MOST_INPUTS];
                let mut merged = self.merged.iter();
                for (place, from) in placing.fed_by.iter().enumerate().take(MOST_INPUTS) {
                    match from.as_slice() {
                        [] => {}
                        [from] => fed[place] = &self.lists[*from],
                        _ => fed[place] = merged.next().expect("a list for each merge"),
                    }
                }
                let lists = &fed[..placing.fed_by.len().clamp(1, MOST_INPUTS)];
                if placing.bypassed && placing.gives {
                    self.spare.copy_from(lists[0]);
                } else {
                    let context = Context {
                        note,
                        values: &self.values[placing.first_in..placing.first_in + placing.ins],
                        lists,
                        seconds: self.seconds,
                        time: self.clock,
                        live,
                        global: self.global,
                    };
                    self.units[member].frame(&context, &mut self.spare);
                    live |= self.units[member].holds();
                }
            }
            std::mem::swap(&mut self.lists[member], &mut self.spare);
        }
    }
}

/// The unit of a module of partials that has none: it gives nothing.
pub struct Silent;

impl Unit for Silent {
    fn frame(&mut self, _: &Context<'_>, out: &mut List) {
        out.len = 0;
    }
}

/// Bytes [`alone`] allocates.
pub fn alone_memory(voices: usize) -> usize {
    Each::<SilentVoice>::memory(voices)
}

/// What a module of partials built on its own is: silence, as every one is played within a chain
/// and is never built alone.
pub fn alone(numbering: Numbering) -> Box<dyn Module> {
    Each::build(numbering.count, || SilentVoice)
}

struct SilentVoice;

impl Voice for SilentVoice {
    fn process(&mut self, _: &Note, _: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        for port in 0..outputs.ports() {
            outputs.channel(port, 0).fill(0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT, List, Partial};

    /// A list of `len` partials, each numbered from `first`.
    fn numbered(first: usize, len: usize) -> List {
        let mut list = List::new(DEFAULT);
        for at in 0..len {
            list.set(at, Partial { frequency: 1.0, amplitude: 1.0, number: (first + at) as f32, ..Partial::default() });
        }
        list.len = len;
        list
    }

    #[test]
    fn a_merge_takes_each_list_in_turn_and_passes_over_one_with_no_more() {
        let (a, b, c) = (numbered(100, 3), numbered(200, 1), numbered(300, 2));
        let lists = [&a, &b, &c];
        let mut merged = List::new(DEFAULT);
        merged.merge_from(3, |k| lists[k]);
        let numbers: Vec<f32> = (0..merged.len).map(|at| merged.get(at).number).collect();
        assert_eq!(numbers, [100.0, 200.0, 300.0, 101.0, 301.0, 102.0]);
    }

    #[test]
    fn a_merge_too_long_keeps_each_list_s_lowest_alike() {
        let (a, b) = (numbered(1, DEFAULT), numbered(5000, 600));
        let lists = [&a, &b];
        let mut merged = List::new(DEFAULT);
        merged.merge_from(2, |k| lists[k]);
        assert_eq!(merged.len, DEFAULT);
        let from_b = (0..DEFAULT).filter(|&at| merged.get(at).number >= 5000.0).count();
        assert_eq!(from_b, DEFAULT / 2);
        assert_eq!(merged.get(DEFAULT - 1).number, 5000.0 + (DEFAULT / 2 - 1) as f32);
    }

    #[test]
    fn a_merge_of_nothing_is_empty() {
        let mut merged = numbered(1, 4);
        merged.merge_from(0, |_| unreachable!());
        assert_eq!(merged.len, 0);
    }
}

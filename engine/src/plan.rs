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
//!    sum of its two where the input has one.
//! 2. Voices. Where the connection starts from a signal for every voice and arrives at a module
//!    with one, the sounding voices are added in the order of their numbers, starting from
//!    nothing. Where it goes the other way, every voice hears the same.
//! 3. Delay, where the connection has one.
//!
//! The input then takes it up as [`Combines`](crate::Combines) sets out, the connections that add
//! first, then the input's [`Map`], then those that multiply.

use std::collections::HashMap;
use std::ops::Range;

use calmsynth_dsp::delay::DelayRing;

use crate::document::{ConnectionId, Document, ModuleId};
use crate::module::{
    Buffer, CHUNK, Combines, EngineConfig, Inputs, Layout, MACROS, Map, Module, Note, Numbering,
    Outputs, Voices,
};
use crate::polyphony::{Glide, Polyphony};

/// A module's place in the run order.
struct Slot {
    per_voice: bool,
    /// How many voices the module has.
    voices: usize,
    /// Its input ports among `ports`.
    ports: Range<usize>,
    /// The places of the first buffer of each of its ports, among `firsts`.
    input_firsts: Range<usize>,
    output_firsts: Range<usize>,
    /// Its buffers.
    inputs: Range<usize>,
    outputs: Range<usize>,
    feeds: Range<usize>,
}

/// An input port.
struct Port {
    /// The first of its buffers, among all the input buffers.
    first: usize,
    channels: usize,
    rest: f32,
    map: Map,
    /// Its connections among `sources`: those that add, in the order they were made, and then
    /// those that multiply likewise.
    sources: Range<usize>,
    /// The first of its connections that multiply, among `sources`.
    multiplying: usize,
}

/// A run of slots that are scheduled together.
struct Group {
    slots: Range<usize>,
    /// True for the modules on a cycle, which advance together one sample at a time. Everything
    /// else advances a span at a time.
    one_sample_at_a_time: bool,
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
    /// From where the voices are summed to a per-voice module: the sum, heard by every voice.
    SummedAndSpread,
}

impl Across {
    /// Whether the connection carries a signal for every voice along its length, and so has a
    /// ring for each where it has any.
    fn is_voiced(self, from: &Slot) -> bool {
        self == Self::Level && from.per_voice
    }
}

/// The output port a connection starts from.
#[derive(Clone, Copy)]
struct Tap {
    /// The first of the port's buffers, among all the output buffers.
    first: usize,
    channels: usize,
    /// How many voices the module has.
    voices: usize,
}

/// A connection, seen from the input port it arrives at.
struct Source {
    tap: Tap,
    /// The first of the connection's rings, where it has a delay: for each channel of the input
    /// in turn, one, or one for each voice.
    ring: Option<usize>,
    across: Across,
    combines: Combines,
}

/// A connection with a delay on it, seen from the module it starts from.
struct Feed {
    tap: Tap,
    /// How many channels the input it arrives at has.
    channels: usize,
    ring: usize,
    across: Across,
}

/// The rings of a connection that has one for every voice.
struct VoicedRings {
    first: usize,
    channels: usize,
    voices: usize,
}

/// The schedule. It holds no state.
pub struct Plan {
    slots: Vec<Slot>,
    groups: Vec<Group>,
    ports: Vec<Port>,
    sources: Vec<Source>,
    feeds: Vec<Feed>,
    firsts: Vec<usize>,
    voiced_rings: Vec<VoicedRings>,
    /// The first input buffer of the output module: its left channel, and its right is next.
    heard: usize,
    voices: usize,
    polyphony: Polyphony,
    glide: Glide,
    sample_rate: f64,
    latency: usize,
    memory: usize,
}

impl Plan {
    /// The most notes the patch can sound at once.
    pub fn voices(&self) -> usize {
        self.voices
    }

    /// Poly or mono, and how; and how a mono patch with glide glides.
    pub fn polyphony(&self) -> (Polyphony, Glide) {
        (self.polyphony, self.glide)
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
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

/// The state a plan runs on: a module for each of the plan's slots, and the rings of each of
/// its connections that has a delay.
///
/// A place is filled when the handover is built if what it belongs to is new to the patch, and
/// when the handover is installed if it is carried over.
pub(crate) struct State {
    pub(crate) modules: Vec<Option<Box<dyn Module>>>,
    pub(crate) rings: Vec<Option<DelayRing>>,
}

/// For each place in a state, where what belongs there is to be found in the state before.
pub(crate) struct Carried {
    pub(crate) modules: Vec<Option<usize>>,
    pub(crate) rings: Vec<Option<usize>>,
}

struct Scratch {
    inputs: Vec<Buffer>,
    outputs: Vec<Buffer>,
    /// What a connection brings, while it is being made.
    brought: Buffer,
    /// One voice of it, while the voices are being added.
    one: Buffer,
}

/// What is being played, as the engine tells it to a handover.
pub(crate) struct Playing<'a> {
    /// The numbers of the voices that are sounding, rising.
    pub(crate) sounding: &'a [usize],
    /// The note of every voice, sounding or not.
    pub(crate) notes: &'a [Note],
    /// The note of a global module's one voice.
    pub(crate) global: &'a [Note; 1],
    pub(crate) macros: &'a [f32; MACROS],
}

/// What the editing side gives the audio side after an edit.
pub struct Handover {
    plan: Plan,
    scratch: Scratch,
    pub(crate) state: State,
    pub(crate) carried: Carried,
}

impl Handover {
    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// The samples most lately given to the output, left and right.
    pub(crate) fn heard(&self, span: usize) -> [&[f32]; 2] {
        [0, 1].map(|channel| &self.scratch.inputs[self.plan.heard + channel][..span])
    }

    /// A key has been pressed, and the voice is to play it.
    pub(crate) fn note_on(&mut self, voice: usize, first: bool) {
        for (place, module) in self.plan.slots.iter().zip(&mut self.state.modules) {
            module
                .as_mut()
                .expect("a handover is run only once it is installed")
                .note_on(if place.per_voice { voice } else { 0 }, first);
        }
        for rings in &self.plan.voiced_rings {
            for channel in 0..rings.channels {
                let ring = rings.first + channel * rings.voices + voice;
                ring_of(&mut self.state.rings, ring).restart();
            }
        }
    }

    /// Whether any module has more to say for the voice.
    pub(crate) fn holds(&self, voice: usize) -> bool {
        let modules = self.plan.slots.iter().zip(&self.state.modules);
        modules.into_iter().any(|(place, module)| {
            place.per_voice
                && module
                    .as_ref()
                    .expect("a handover is run only once it is installed")
                    .holds(voice)
        })
    }

    /// Advances every module by one span of between 1 and [`CHUNK`] samples.
    pub(crate) fn run(&mut self, span: usize, playing: &Playing<'_>) {
        for group in 0..self.plan.groups.len() {
            let slots = self.plan.groups[group].slots.clone();
            if self.plan.groups[group].one_sample_at_a_time {
                for sample in 0..span {
                    for slot in slots.clone() {
                        self.step(slot, sample, sample + 1, playing);
                    }
                }
            } else {
                for slot in slots {
                    self.step(slot, 0, span, playing);
                }
            }
        }
    }

    /// Advances one module over the samples `from..to` of the span.
    fn step(&mut self, slot: usize, from: usize, to: usize, playing: &Playing<'_>) {
        let Self {
            plan,
            scratch,
            state,
            ..
        } = self;
        let Scratch {
            inputs,
            outputs,
            brought,
            one,
        } = scratch;
        let (brought, one) = (&mut brought[from..to], &mut one[from..to]);
        let place = &plan.slots[slot];
        let (sounding, notes): (&[usize], &[Note]) = if place.per_voice {
            (playing.sounding, playing.notes)
        } else {
            (&[0], playing.global)
        };

        for port in &plan.ports[place.ports.clone()] {
            if port.is_constant() {
                continue;
            }
            for channel in 0..port.channels {
                let first = port.first + channel * place.voices;
                for &voice in sounding {
                    inputs[first + voice][from..to].fill(port.rest);
                }
                let mut mapped = false;
                for (index, source) in plan.sources[port.sources.clone()].iter().enumerate() {
                    if !mapped && port.sources.start + index == port.multiplying {
                        port.take_through_map(inputs, first, sounding, notes, from..to);
                        mapped = true;
                    }
                    let ring = source
                        .ring
                        .map(|ring| ring + channel * rings_to_a_channel(source.across, place));
                    if source.across == Across::Level {
                        for &voice in sounding {
                            let heard = &mut inputs[first + voice][from..to];
                            match ring {
                                Some(ring) => {
                                    ring_of(&mut state.rings, ring + voice).read(brought);
                                    source.take_up(heard, brought);
                                }
                                // Straight from where it was made into where it is heard.
                                None => source.tap.take_up_voice(
                                    source.combines,
                                    heard,
                                    outputs,
                                    (channel, port.channels),
                                    voice,
                                    from,
                                ),
                            }
                        }
                        continue;
                    }
                    // The ring is read whether or not there is a voice to hear it, or it would
                    // fall out of step with the module that writes to it.
                    match (ring, source.across) {
                        (Some(ring), _) => ring_of(&mut state.rings, ring).read(brought),
                        (None, Across::Spread) => {
                            source
                                .tap
                                .voice(brought, outputs, (channel, port.channels), 0, from);
                        }
                        (None, _) => source.tap.sum(
                            brought,
                            one,
                            outputs,
                            (channel, port.channels),
                            playing.sounding,
                            from,
                        ),
                    }
                    for &voice in sounding {
                        source.take_up(&mut inputs[first + voice][from..to], brought);
                    }
                }
                if !mapped {
                    port.take_through_map(inputs, first, sounding, notes, from..to);
                }
            }
        }

        state.modules[slot]
            .as_mut()
            .expect("a handover is run only once it is installed")
            .process(
                &Voices::new(sounding, notes, playing.macros),
                Inputs::new(
                    &inputs[place.inputs.clone()],
                    Layout::new(&plan.firsts[place.input_firsts.clone()], place.voices),
                    from,
                    to,
                ),
                Outputs::new(
                    &mut outputs[place.outputs.clone()],
                    Layout::new(&plan.firsts[place.output_firsts.clone()], place.voices),
                    from,
                    to,
                ),
            );

        for feed in &plan.feeds[place.feeds.clone()] {
            for channel in 0..feed.channels {
                let channels = (channel, feed.channels);
                if feed.across == Across::Level {
                    for &voice in sounding {
                        feed.tap.voice(brought, outputs, channels, voice, from);
                        let ring = feed.ring + channel * place.voices + voice;
                        ring_of(&mut state.rings, ring).write(brought);
                    }
                    continue;
                }
                match feed.across {
                    Across::Spread => feed.tap.voice(brought, outputs, channels, 0, from),
                    _ => feed
                        .tap
                        .sum(brought, one, outputs, channels, sounding, from),
                }
                ring_of(&mut state.rings, feed.ring + channel).write(brought);
            }
        }
    }
}

/// How many rings a connection has for each channel of the input it arrives at.
fn rings_to_a_channel(across: Across, to: &Slot) -> usize {
    match across {
        Across::Level => to.voices,
        _ => 1,
    }
}

impl Tap {
    /// What one voice of the port brings to one channel of an input, the first of the three
    /// steps. `channels` is the channel of the input and how many it has.
    fn voice(
        &self,
        brought: &mut [f32],
        outputs: &[Buffer],
        channels: (usize, usize),
        voice: usize,
        from: usize,
    ) {
        let to = from + brought.len();
        let of = |channel: usize| &outputs[self.first + channel * self.voices + voice][from..to];
        match (self.channels, channels) {
            (1, _) => brought.copy_from_slice(of(0)),
            (_, (channel, 2)) => brought.copy_from_slice(of(channel)),
            _ => {
                let both = of(0).iter().zip(of(1));
                for (brought, (&left, &right)) in brought.iter_mut().zip(both) {
                    *brought = (left + right) * 0.5;
                }
            }
        }
    }

    /// Takes what one voice of the port brings to one channel of an input straight up into it,
    /// as [`Tap::voice`] and then [`Source::take_up`] would, to the bit, but without the buffer
    /// between.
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
        match (self.channels, channels) {
            (1, _) | (_, (_, 2)) => {
                let channel = if self.channels == 1 { 0 } else { channels.0 };
                for (heard, &brought) in heard.iter_mut().zip(of(channel)) {
                    take(heard, brought);
                }
            }
            _ => {
                let both = of(0).iter().zip(of(1));
                for (heard, (&left, &right)) in heard.iter_mut().zip(both) {
                    take(heard, (left + right) * 0.5);
                }
            }
        }
    }

    /// What the sounding voices of the port bring together, the second of the three steps.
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
}

impl Port {
    /// Whether the input hears its rest and nothing else, whatever is played: nothing is
    /// connected to it and it has no map. Its buffers are filled with its rest when the handover
    /// is built, and never touched again.
    fn is_constant(&self) -> bool {
        self.sources.is_empty() && self.map == Map::Nothing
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
    ) {
        if self.map == Map::Nothing {
            return;
        }
        let at_rest = self.multiplying == self.sources.start;
        for &voice in sounding {
            let heard = &mut inputs[first + voice][span.clone()];
            if at_rest {
                let mut rest = [self.rest];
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
}

fn ring_of(rings: &mut [Option<DelayRing>], ring: usize) -> &mut DelayRing {
    rings[ring]
        .as_mut()
        .expect("a handover is run only once it is installed")
}

/// Where a module's state is in the last plan built, and what shape it has.
#[derive(Clone, Copy)]
struct SlotBefore {
    slot: usize,
    voices: usize,
    /// How many times the module's spec had been replaced.
    generation: u32,
}

/// Where a connection's rings are in the last plan built, and what they hold.
#[derive(Clone, Copy, PartialEq, Eq)]
struct RingsBefore {
    first: usize,
    count: usize,
    delay: usize,
    across: Across,
}

/// Builds plans from a document, on the editing side.
///
/// A planner belongs to one [`Engine`](crate::Engine). Each handover says where its state is to
/// be found in the handover before it, so every handover a planner builds must be installed, and
/// in the order they were built.
pub struct Planner {
    config: EngineConfig,
    slots: HashMap<ModuleId, SlotBefore>,
    rings: HashMap<ConnectionId, RingsBefore>,
}

impl Planner {
    pub fn new(config: EngineConfig) -> Self {
        Self {
            config,
            slots: HashMap::new(),
            rings: HashMap::new(),
        }
    }

    pub fn config(&self) -> EngineConfig {
        self.config
    }

    pub fn plan(&mut self, document: &Document) -> Box<Handover> {
        let ids: Vec<ModuleId> = document.modules().map(|(id, _)| id).collect();
        let specs: Vec<_> = document.modules().map(|(_, spec)| spec).collect();
        let settled = document.per_voice();
        let per_voice: Vec<bool> = ids.iter().map(|id| settled.contains(id)).collect();
        let index_of: HashMap<ModuleId, usize> = ids
            .iter()
            .enumerate()
            .map(|(index, &id)| (id, index))
            .collect();

        // The patch as a graph of modules, with and without its delayed connections.
        let mut to_all = vec![Vec::new(); ids.len()];
        let mut to_undelayed = vec![Vec::new(); ids.len()];
        let mut from_undelayed = vec![Vec::new(); ids.len()];
        let mut feeds_itself = vec![false; ids.len()];
        for (_, connection) in document.connections() {
            let from = index_of[&connection.from.module];
            let to = index_of[&connection.to.module];
            to_all[from].push(to);
            if !connection.delayed {
                to_undelayed[from].push(to);
                from_undelayed[to].push(from);
            }
            feeds_itself[from] |= from == to;
        }

        // The run order. Modules that can each reach the other are on a cycle together and form
        // one group; the groups come out of the search last first.
        let mut order = Vec::with_capacity(ids.len());
        let mut groups = Vec::new();
        for mut members in strongly_connected(&to_all).into_iter().rev() {
            let one_sample_at_a_time = members.len() > 1 || feeds_itself[members[0]];
            order_within(&mut members, &to_undelayed);
            groups.push(Group {
                slots: order.len()..order.len() + members.len(),
                one_sample_at_a_time,
            });
            order.extend(members);
        }

        // Latency. The run order puts every module after what reaches it undelayed, so one pass
        // finds the longest path to each.
        let mut arrival = vec![0; ids.len()];
        let mut departure = vec![0; ids.len()];
        for &module in &order {
            arrival[module] = from_undelayed[module]
                .iter()
                .map(|&from| departure[from])
                .max()
                .unwrap_or(0);
            departure[module] = arrival[module] + specs[module].latency(&self.config);
        }

        let mut memory = 0;
        let mut slot_of = vec![0; ids.len()];
        let mut slots = Vec::with_capacity(ids.len());
        let mut slots_now = HashMap::new();
        let mut ports = Vec::new();
        let mut taps: Vec<Vec<Tap>> = Vec::with_capacity(ids.len());
        let mut firsts = Vec::new();
        let mut state = State {
            modules: Vec::with_capacity(ids.len()),
            rings: Vec::new(),
        };
        let mut carried = Carried {
            modules: Vec::with_capacity(ids.len()),
            rings: Vec::new(),
        };
        let mut input_count = 0;
        let mut output_count = 0;
        for (slot, &module) in order.iter().enumerate() {
            let spec = specs[module];
            let voices = if per_voice[module] {
                document.voices()
            } else {
                1
            };
            // A module whose number of voices has changed, or whose spec has been replaced, is a
            // new module.
            let generation = document
                .generation(ids[module])
                .expect("the document's own module");
            let carried_from = self.slots.get(&ids[module]).and_then(|before| {
                (before.voices == voices && before.generation == generation).then_some(before.slot)
            });
            slot_of[module] = slot;
            slots_now.insert(
                ids[module],
                SlotBefore {
                    slot,
                    voices,
                    generation,
                },
            );
            state.modules.push(
                carried_from
                    .is_none()
                    .then(|| spec.build(&self.config, Numbering::all(voices))),
            );
            carried.modules.push(carried_from);

            let (inputs, outputs) = (spec.inputs(), spec.outputs());
            let input_firsts =
                Layout::firsts(inputs.iter().map(|input| input.signal.channels()), voices);
            let output_firsts = Layout::firsts(
                outputs.iter().map(|output| output.signal.channels()),
                voices,
            );
            let inputs_end = input_count
                + inputs
                    .iter()
                    .map(|input| input.signal.channels() * voices)
                    .sum::<usize>();
            let outputs_end = output_count
                + outputs
                    .iter()
                    .map(|output| output.signal.channels() * voices)
                    .sum::<usize>();
            taps.push(
                outputs
                    .iter()
                    .zip(&output_firsts)
                    .map(|(output, &first)| Tap {
                        first: output_count + first,
                        channels: output.signal.channels(),
                        voices,
                    })
                    .collect(),
            );
            slots.push(Slot {
                per_voice: per_voice[module],
                voices,
                ports: ports.len()..ports.len() + inputs.len(),
                input_firsts: firsts.len()..firsts.len() + inputs.len(),
                output_firsts: firsts.len() + inputs.len()
                    ..firsts.len() + inputs.len() + outputs.len(),
                inputs: input_count..inputs_end,
                outputs: output_count..outputs_end,
                feeds: 0..0,
            });
            for (index, (input, &first)) in inputs.iter().zip(&input_firsts).enumerate() {
                ports.push(Port {
                    first: input_count + first,
                    channels: input.signal.channels(),
                    rest: document
                        .rest(ids[module].port(index))
                        .expect("the document's own input"),
                    map: input.map,
                    sources: 0..0,
                    multiplying: 0,
                });
            }
            firsts.extend(input_firsts);
            firsts.extend(output_firsts);
            input_count = inputs_end;
            output_count = outputs_end;
            memory += spec.memory(&self.config, voices);
        }

        // Connections. One arriving early is padded to arrive with the latest; a delayed one
        // carries its one sample and no padding.
        let mut rings_now = HashMap::new();
        let mut voiced_rings = Vec::new();
        let mut arriving_at: Vec<Vec<Source>> = ports.iter().map(|_| Vec::new()).collect();
        let mut fed_by: Vec<Vec<Feed>> = slots.iter().map(|_| Vec::new()).collect();
        for (id, connection) in document.connections() {
            let from = index_of[&connection.from.module];
            let to = index_of[&connection.to.module];
            let (source, destination) = (&slots[slot_of[from]], &slots[slot_of[to]]);
            let tap = taps[slot_of[from]][connection.from.port];
            let port = destination.ports.start + connection.to.port;
            let channels = ports[port].channels;
            let summed = source.per_voice && specs[from].sums_voices();
            let across = match (source.per_voice && !summed, destination.per_voice) {
                (true, true) => Across::Level,
                (true, false) => Across::Summed,
                (false, true) if summed => Across::SummedAndSpread,
                (false, true) => Across::Spread,
                (false, false) if summed => Across::Summed,
                (false, false) => Across::Level,
            };
            let delay = if connection.delayed {
                1
            } else {
                arrival[to] - departure[from]
            };
            let ring = (delay > 0).then(|| {
                let voices = if across.is_voiced(source) {
                    source.voices
                } else {
                    1
                };
                let now = RingsBefore {
                    first: state.rings.len(),
                    count: channels * voices,
                    delay,
                    across,
                };
                let before = self.rings.get(&id).filter(|before| {
                    (before.count, before.delay) == (now.count, now.delay)
                        && before.across == now.across
                });
                let storage = DelayRing::storage_len(delay, CHUNK);
                for ring in 0..now.count {
                    state.rings.push(
                        before
                            .is_none()
                            .then(|| DelayRing::new(vec![0.0; storage].into_boxed_slice(), delay)),
                    );
                    carried.rings.push(before.map(|before| before.first + ring));
                }
                memory += now.count * storage * size_of::<f32>();
                if across.is_voiced(source) {
                    voiced_rings.push(VoicedRings {
                        first: now.first,
                        channels,
                        voices,
                    });
                }
                rings_now.insert(id, now);
                fed_by[slot_of[from]].push(Feed {
                    tap,
                    channels,
                    ring: now.first,
                    across,
                });
                now.first
            });
            arriving_at[port].push(Source {
                tap,
                ring,
                across,
                combines: connection.combines,
            });
        }

        let mut sources = Vec::new();
        for (port, arriving) in ports.iter_mut().zip(arriving_at) {
            let (adding, multiplying): (Vec<_>, Vec<_>) = arriving
                .into_iter()
                .partition(|source| source.combines == Combines::Adds);
            port.sources = sources.len()..sources.len() + adding.len() + multiplying.len();
            port.multiplying = sources.len() + adding.len();
            sources.extend(adding);
            sources.extend(multiplying);
        }
        let mut feeds = Vec::new();
        for (slot, fed) in slots.iter_mut().zip(fed_by) {
            slot.feeds = feeds.len()..feeds.len() + fed.len();
            feeds.extend(fed);
        }
        memory += (input_count + output_count + 2) * size_of::<Buffer>();

        self.slots = slots_now;
        self.rings = rings_now;

        let mut inputs = vec![[0.0; CHUNK]; input_count];
        for slot in &slots {
            for port in ports[slot.ports.clone()]
                .iter()
                .filter(|port| port.is_constant())
            {
                let buffers = port.first..port.first + port.channels * slot.voices;
                inputs[buffers].fill([port.rest; CHUNK]);
            }
        }

        let output = &slots[slot_of[index_of[&document.output()]]];
        Box::new(Handover {
            plan: Plan {
                heard: output.inputs.start,
                voices: document.voices(),
                polyphony: document.polyphony(),
                glide: document.glide(),
                sample_rate: self.config.sample_rate,
                latency: arrival[index_of[&document.output()]],
                slots,
                groups,
                ports,
                sources,
                feeds,
                firsts,
                voiced_rings,
                memory,
            },
            scratch: Scratch {
                inputs,
                outputs: vec![[0.0; CHUNK]; output_count],
                brought: [0.0; CHUNK],
                one: [0.0; CHUNK],
            },
            state,
            carried,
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
        found
            .iter_mut()
            .for_each(|component| component.sort_unstable());
        assert_eq!(found, [vec![3], vec![0, 1, 2]]);
    }

    #[test]
    fn a_long_chain_does_not_overflow_the_stack() {
        let length = 200_000;
        let chain: Vec<Vec<usize>> = (0..length)
            .map(|node| {
                if node + 1 < length {
                    vec![node + 1]
                } else {
                    vec![]
                }
            })
            .collect();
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

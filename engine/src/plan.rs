//! The plan: a patch arranged for running, and what is handed over with it.
//!
//! A plan is the schedule and nothing else: the order the modules run in, which buffers they read
//! and write, and what delay sits on each connection. It holds no state, and it does not change
//! once it is built.
//!
//! State is kept apart from it, place for place with the plan's slots and rings. It is of two
//! kinds, the modules themselves and the delay rings on connections. It is built once, when what
//! it belongs to is added to the patch, from whatever the module's spec suggests it start as, and
//! from then on it passes from each handover to the next for as long as the patch still contains
//! what it belongs to. An edit therefore builds state only for what it added.
//!
//! Buffers are scratch: nothing is read from one that was not written earlier in the same span.
//!
//! A [`Handover`] is what the editing side gives the audio side after an edit: the plan, scratch
//! for it, the state of what the edit added, and where the state of everything else is to be
//! found in the handover before.
//!
//! A module has as many voices as the patch if it is per voice, and one if it is global. Each of
//! its ports has a buffer for every voice it has.

use std::collections::HashMap;
use std::ops::Range;

use calmsynth_dsp::delay::DelayRing;

use crate::document::{ConnectionId, Document, ModuleId};
use crate::module::{Buffer, CHUNK, EngineConfig, Inputs, Module, Note, Outputs, Voices, Voicing};

/// A module's place in the run order.
struct Slot {
    per_voice: bool,
    /// How many voices the module has.
    voices: usize,
    /// The first of its input ports among `arriving`, and how many there are.
    first_port: usize,
    ports: usize,
    /// Its buffers: for each port in turn, one for each voice.
    inputs: Range<usize>,
    outputs: Range<usize>,
    feeds: Range<usize>,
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
    /// From a global module to a per-voice one: every voice hears the same.
    Spread,
    /// From a per-voice module to a global one: the sum of the voices that are sounding.
    Summed,
}

/// A connection, seen from the input port it arrives at.
struct Source {
    /// The output buffer the connection starts from, or the first voice's where there are
    /// several. It is read directly where the connection has no delay.
    buffer: usize,
    /// The connection's ring, or the first voice's where it has one for each.
    ring: Option<usize>,
    across: Across,
}

/// A connection with a delay on it, seen from the module it starts from.
struct Feed {
    buffer: usize,
    ring: usize,
    across: Across,
}

/// The schedule. It holds no state.
pub struct Plan {
    slots: Vec<Slot>,
    groups: Vec<Group>,
    /// For each input port, its connections among `sources`, in the order they were made.
    arriving: Vec<Range<usize>>,
    sources: Vec<Source>,
    feeds: Vec<Feed>,
    /// The first ring of every connection that has a ring for each voice.
    voiced_rings: Vec<usize>,
    /// The input buffer of the output module.
    heard: usize,
    voices: usize,
    latency: usize,
    memory: usize,
}

impl Plan {
    /// The most notes the patch can sound at once.
    pub fn voices(&self) -> usize {
        self.voices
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

/// The state a plan runs on: a module for each of the plan's slots, and a ring for each of its
/// connections that has a delay, or one for each voice of it.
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
    /// For the sum of the voices, and for what a ring gives to be spread among them.
    gathered: Buffer,
}

/// What is being played, as the engine tells it to a handover.
pub(crate) struct Playing<'a> {
    /// The numbers of the voices that are sounding, rising.
    pub(crate) sounding: &'a [usize],
    /// The note of every voice, sounding or not.
    pub(crate) notes: &'a [Note],
    /// The note of a global module's one voice.
    pub(crate) global: &'a [Note; 1],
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

    /// The samples most lately given to the output.
    pub(crate) fn heard(&self, span: usize) -> &[f32] {
        &self.scratch.inputs[self.plan.heard][..span]
    }

    /// A key has been pressed, and the voice is to play it.
    pub(crate) fn note_on(&mut self, voice: usize, first: bool) {
        for (place, module) in self.plan.slots.iter().zip(&mut self.state.modules) {
            module
                .as_mut()
                .expect("a handover is run only once it is installed")
                .note_on(if place.per_voice { voice } else { 0 }, first);
        }
        for &ring in &self.plan.voiced_rings {
            ring_of(&mut self.state.rings, ring + voice).restart();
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
            gathered,
        } = scratch;
        let gathered = &mut gathered[from..to];
        let place = &plan.slots[slot];
        let (sounding, notes): (&[usize], &[Note]) = if place.per_voice {
            (playing.sounding, playing.notes)
        } else {
            (&[0], playing.global)
        };

        for port in 0..place.ports {
            let first = place.inputs.start + port * place.voices;
            for &voice in sounding {
                inputs[first + voice][from..to].fill(0.0);
            }
            for source in &plan.sources[plan.arriving[place.first_port + port].clone()] {
                match (source.across, source.ring) {
                    (Across::Level, None) => {
                        for &voice in sounding {
                            add(
                                &mut inputs[first + voice][from..to],
                                &outputs[source.buffer + voice][from..to],
                            );
                        }
                    }
                    (Across::Level, Some(ring)) => {
                        for &voice in sounding {
                            ring_of(&mut state.rings, ring + voice)
                                .read_add(&mut inputs[first + voice][from..to]);
                        }
                    }
                    (Across::Spread, None) => {
                        for &voice in sounding {
                            add(
                                &mut inputs[first + voice][from..to],
                                &outputs[source.buffer][from..to],
                            );
                        }
                    }
                    (Across::Spread, Some(ring)) => {
                        // The ring is read whether or not there is a voice to hear it, or it
                        // would fall out of step with the module that writes to it.
                        gathered.fill(0.0);
                        ring_of(&mut state.rings, ring).read_add(gathered);
                        for &voice in sounding {
                            add(&mut inputs[first + voice][from..to], gathered);
                        }
                    }
                    (Across::Summed, None) => {
                        gathered.fill(0.0);
                        for &voice in playing.sounding {
                            add(gathered, &outputs[source.buffer + voice][from..to]);
                        }
                        add(&mut inputs[first][from..to], gathered);
                    }
                    (Across::Summed, Some(ring)) => {
                        ring_of(&mut state.rings, ring).read_add(&mut inputs[first][from..to]);
                    }
                }
            }
        }

        state.modules[slot]
            .as_mut()
            .expect("a handover is run only once it is installed")
            .process(
                &Voices::new(sounding, notes),
                Inputs::new(&inputs[place.inputs.clone()], place.voices, from, to),
                Outputs::new(&mut outputs[place.outputs.clone()], place.voices, from, to),
            );

        for feed in &plan.feeds[place.feeds.clone()] {
            match feed.across {
                Across::Level => {
                    for &voice in sounding {
                        ring_of(&mut state.rings, feed.ring + voice)
                            .write(&outputs[feed.buffer + voice][from..to]);
                    }
                }
                Across::Spread => {
                    ring_of(&mut state.rings, feed.ring).write(&outputs[feed.buffer][from..to]);
                }
                Across::Summed => {
                    gathered.fill(0.0);
                    for &voice in sounding {
                        add(gathered, &outputs[feed.buffer + voice][from..to]);
                    }
                    ring_of(&mut state.rings, feed.ring).write(gathered);
                }
            }
        }
    }
}

fn add(sum: &mut [f32], arriving: &[f32]) {
    for (sum, &sample) in sum.iter_mut().zip(arriving) {
        *sum += sample;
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
}

/// Where a connection's rings are in the last plan built, and what shape they have.
#[derive(Clone, Copy)]
struct RingsBefore {
    first: usize,
    count: usize,
    delay: usize,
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
        let per_voice: Vec<bool> = ids
            .iter()
            .map(|&id| document.voicing(id) == Some(Voicing::PerVoice))
            .collect();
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
        let mut state = State {
            modules: Vec::with_capacity(ids.len()),
            rings: Vec::new(),
        };
        let mut carried = Carried {
            modules: Vec::with_capacity(ids.len()),
            rings: Vec::new(),
        };
        let mut port_count = 0;
        let mut input_count = 0;
        let mut output_count = 0;
        for (slot, &module) in order.iter().enumerate() {
            let spec = specs[module];
            let voices = if per_voice[module] {
                document.voices()
            } else {
                1
            };
            // A module whose number of voices has changed is a new module.
            let carried_from = self
                .slots
                .get(&ids[module])
                .and_then(|before| (before.voices == voices).then_some(before.slot));
            slot_of[module] = slot;
            slots_now.insert(ids[module], SlotBefore { slot, voices });
            state.modules.push(
                carried_from
                    .is_none()
                    .then(|| spec.build(&self.config, voices)),
            );
            carried.modules.push(carried_from);
            slots.push(Slot {
                per_voice: per_voice[module],
                voices,
                first_port: port_count,
                ports: spec.inputs(),
                inputs: input_count..input_count + spec.inputs() * voices,
                outputs: output_count..output_count + spec.outputs() * voices,
                feeds: 0..0,
            });
            port_count += spec.inputs();
            input_count += spec.inputs() * voices;
            output_count += spec.outputs() * voices;
            memory += spec.memory(&self.config, voices);
        }

        // Connections. One arriving early is padded to arrive with the latest; a delayed one
        // carries its one sample and no padding.
        let mut rings_now = HashMap::new();
        let mut voiced_rings = Vec::new();
        let mut arriving_at: Vec<Vec<Source>> = (0..port_count).map(|_| Vec::new()).collect();
        let mut fed_by: Vec<Vec<Feed>> = slots.iter().map(|_| Vec::new()).collect();
        for (id, connection) in document.connections() {
            let from = index_of[&connection.from.module];
            let to = index_of[&connection.to.module];
            let source = &slots[slot_of[from]];
            let buffer = source.outputs.start + connection.from.port * source.voices;
            let port = slots[slot_of[to]].first_port + connection.to.port;
            let across = match (per_voice[from], per_voice[to]) {
                (false, true) => Across::Spread,
                (true, false) => Across::Summed,
                _ => Across::Level,
            };
            let delay = if connection.delayed {
                1
            } else {
                arrival[to] - departure[from]
            };
            let ring = (delay > 0).then(|| {
                let count = match across {
                    Across::Level => source.voices,
                    Across::Spread | Across::Summed => 1,
                };
                let before = self
                    .rings
                    .get(&id)
                    .filter(|before| before.delay == delay && before.count == count);
                let storage = DelayRing::storage_len(delay, CHUNK);
                let first = state.rings.len();
                for voice in 0..count {
                    state.rings.push(
                        before
                            .is_none()
                            .then(|| DelayRing::new(vec![0.0; storage].into_boxed_slice(), delay)),
                    );
                    carried
                        .rings
                        .push(before.map(|before| before.first + voice));
                }
                memory += count * storage * size_of::<f32>();
                if across == Across::Level && per_voice[from] {
                    voiced_rings.push(first);
                }
                rings_now.insert(
                    id,
                    RingsBefore {
                        first,
                        count,
                        delay,
                    },
                );
                fed_by[slot_of[from]].push(Feed {
                    buffer,
                    ring: first,
                    across,
                });
                first
            });
            arriving_at[port].push(Source {
                buffer,
                ring,
                across,
            });
        }

        let mut arriving = Vec::with_capacity(port_count);
        let mut sources = Vec::new();
        for port in arriving_at {
            arriving.push(sources.len()..sources.len() + port.len());
            sources.extend(port);
        }
        let mut feeds = Vec::new();
        for (slot, fed) in slots.iter_mut().zip(fed_by) {
            slot.feeds = feeds.len()..feeds.len() + fed.len();
            feeds.extend(fed);
        }
        memory += (input_count + output_count + 1) * size_of::<Buffer>();

        self.slots = slots_now;
        self.rings = rings_now;

        let output = index_of[&document.output()];
        Box::new(Handover {
            plan: Plan {
                heard: slots[slot_of[output]].inputs.start,
                voices: document.voices(),
                latency: arrival[output],
                slots,
                groups,
                arriving,
                sources,
                feeds,
                voiced_rings,
                memory,
            },
            scratch: Scratch {
                inputs: vec![[0.0; CHUNK]; input_count],
                outputs: vec![[0.0; CHUNK]; output_count],
                gathered: [0.0; CHUNK],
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

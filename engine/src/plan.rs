//! The plan: a patch arranged for running.
//!
//! A plan is the schedule - the order the modules run in, which buffers they read and write, and
//! what delay sits on each connection - together with places to keep the state the schedule
//! refers to. State is of two kinds, the modules themselves and the delay rings on connections.
//! Both are boxed, so neither ever moves, and both pass from each plan to the next for as long as
//! the patch still contains what they belong to. An edit therefore builds state only for what it
//! added.
//!
//! The buffers, by contrast, are scratch: nothing is read from one that was not written earlier
//! in the same span. Each plan has its own.

use std::collections::HashMap;
use std::ops::Range;

use calmsynth_dsp::delay::DelayRing;

use crate::document::{ConnectionId, Document, ModuleId};
use crate::module::{Buffer, CHUNK, EngineConfig, Inputs, Module, Outputs};

/// A module's place in the run order.
pub(crate) struct Slot {
    /// Filled when the plan is built if the module is new, and when the plan is installed if the
    /// module is carried over.
    pub(crate) module: Option<Box<dyn Module>>,
    /// Where the module sits in the plan before this one.
    pub(crate) carried_from: Option<usize>,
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

/// A connection, seen from the input port it arrives at.
struct Source {
    /// The output buffer the connection starts from, read directly where there is no delay.
    buffer: usize,
    ring: Option<usize>,
}

/// A connection with a delay on it, seen from the module it starts from.
struct Feed {
    buffer: usize,
    ring: usize,
}

pub(crate) struct RingSlot {
    /// Filled as a slot's module is.
    pub(crate) ring: Option<DelayRing>,
    pub(crate) carried_from: Option<usize>,
}

pub struct Plan {
    pub(crate) slots: Vec<Slot>,
    groups: Vec<Group>,
    /// For each input buffer, its connections among `sources`, in the order they were made.
    arriving: Vec<Range<usize>>,
    sources: Vec<Source>,
    feeds: Vec<Feed>,
    pub(crate) rings: Vec<RingSlot>,
    inputs: Vec<Buffer>,
    outputs: Vec<Buffer>,
    /// The input buffer of the output module.
    heard: usize,
    latency: usize,
    memory: usize,
}

impl Plan {
    /// How many samples late the patch's output is: the longest path to the output, counting
    /// each module's latency.
    pub fn latency(&self) -> usize {
        self.latency
    }

    /// How many bytes the patch's state and this plan's buffers take, as declared by the
    /// modules.
    pub fn memory(&self) -> usize {
        self.memory
    }

    /// The samples most lately given to the output.
    pub(crate) fn heard(&self, span: usize) -> &[f32] {
        &self.inputs[self.heard][..span]
    }

    /// Advances every module by one span of between 1 and [`CHUNK`] samples.
    pub(crate) fn run(&mut self, span: usize) {
        for group in 0..self.groups.len() {
            let slots = self.groups[group].slots.clone();
            if self.groups[group].one_sample_at_a_time {
                for sample in 0..span {
                    for slot in slots.clone() {
                        self.step(slot, sample, sample + 1);
                    }
                }
            } else {
                for slot in slots {
                    self.step(slot, 0, span);
                }
            }
        }
    }

    /// Advances one module over the samples `from..to` of the span.
    fn step(&mut self, slot: usize, from: usize, to: usize) {
        let slot = &mut self.slots[slot];
        for port in slot.inputs.clone() {
            let sum = &mut self.inputs[port][from..to];
            sum.fill(0.0);
            for source in &self.sources[self.arriving[port].clone()] {
                match source.ring {
                    None => {
                        let arriving = &self.outputs[source.buffer][from..to];
                        for (sum, &sample) in sum.iter_mut().zip(arriving) {
                            *sum += sample;
                        }
                    }
                    Some(ring) => ring_of(&mut self.rings, ring).read_add(sum),
                }
            }
        }
        slot.module
            .as_mut()
            .expect("a plan is run only once it is installed")
            .process(
                Inputs::new(&self.inputs[slot.inputs.clone()], from, to),
                Outputs::new(&mut self.outputs[slot.outputs.clone()], from, to),
            );
        for feed in &self.feeds[slot.feeds.clone()] {
            ring_of(&mut self.rings, feed.ring).write(&self.outputs[feed.buffer][from..to]);
        }
    }
}

fn ring_of(rings: &mut [RingSlot], ring: usize) -> &mut DelayRing {
    rings[ring]
        .ring
        .as_mut()
        .expect("a plan is run only once it is installed")
}

/// Builds plans from a document, on the editing side.
///
/// A planner belongs to one [`Engine`](crate::Engine). Each plan says what it carries over from
/// the plan before it, so every plan a planner builds must be installed, and in the order they
/// were built.
pub struct Planner {
    config: EngineConfig,
    /// Where each module sits in the last plan built.
    slots: HashMap<ModuleId, usize>,
    /// Where each delayed connection's ring sits in the last plan built, and its delay.
    rings: HashMap<ConnectionId, (usize, usize)>,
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

    pub fn plan(&mut self, document: &Document) -> Box<Plan> {
        let ids: Vec<ModuleId> = document.modules().map(|(id, _)| id).collect();
        let specs: Vec<_> = document.modules().map(|(_, spec)| spec).collect();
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
        let mut input_count = 0;
        let mut output_count = 0;
        for (slot, &module) in order.iter().enumerate() {
            let spec = specs[module];
            let carried_from = self.slots.get(&ids[module]).copied();
            slot_of[module] = slot;
            slots.push(Slot {
                module: carried_from.is_none().then(|| spec.build(&self.config)),
                carried_from,
                inputs: input_count..input_count + spec.inputs(),
                outputs: output_count..output_count + spec.outputs(),
                feeds: 0..0,
            });
            input_count += spec.inputs();
            output_count += spec.outputs();
            memory += spec.memory(&self.config);
        }

        // Connections. One arriving early is padded to arrive with the latest; a delayed one
        // carries its one sample and no padding.
        let mut rings = Vec::new();
        let mut ring_places = HashMap::new();
        let mut arriving_at: Vec<Vec<Source>> = (0..input_count).map(|_| Vec::new()).collect();
        let mut fed_by: Vec<Vec<Feed>> = slots.iter().map(|_| Vec::new()).collect();
        for (id, connection) in document.connections() {
            let from = index_of[&connection.from.module];
            let to = index_of[&connection.to.module];
            let buffer = slots[slot_of[from]].outputs.start + connection.from.port;
            let port = slots[slot_of[to]].inputs.start + connection.to.port;
            let delay = if connection.delayed {
                1
            } else {
                arrival[to] - departure[from]
            };
            let ring = (delay > 0).then(|| {
                let carried_from = self
                    .rings
                    .get(&id)
                    .and_then(|&(ring, carried)| (carried == delay).then_some(ring));
                let storage = DelayRing::storage_len(delay, CHUNK);
                memory += storage * size_of::<f32>();
                rings.push(RingSlot {
                    ring: carried_from
                        .is_none()
                        .then(|| DelayRing::new(vec![0.0; storage].into_boxed_slice(), delay)),
                    carried_from,
                });
                ring_places.insert(id, (rings.len() - 1, delay));
                fed_by[slot_of[from]].push(Feed {
                    buffer,
                    ring: rings.len() - 1,
                });
                rings.len() - 1
            });
            arriving_at[port].push(Source { buffer, ring });
        }

        let mut arriving = Vec::with_capacity(input_count);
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
        memory += (input_count + output_count) * size_of::<Buffer>();

        self.slots = order
            .iter()
            .enumerate()
            .map(|(slot, &module)| (ids[module], slot))
            .collect();
        self.rings = ring_places;

        let output = index_of[&document.output()];
        Box::new(Plan {
            heard: slots[slot_of[output]].inputs.start,
            latency: arrival[output],
            slots,
            groups,
            arriving,
            sources,
            feeds,
            rings,
            inputs: vec![[0.0; CHUNK]; input_count],
            outputs: vec![[0.0; CHUNK]; output_count],
            memory,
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

//! Which modules the autostacks stack, and how their copies are joined: what the patch as
//! played ([`Document::with_stacks`]) is made by, and what is said of a stack
//! ([`Document::stack_chain`]), so that the two cannot differ.

use std::collections::{BTreeMap, BTreeSet};

use super::{Connection, ConnectionId, Document, ModuleId};
use crate::grouped::{Mode, main_ports, may_stack};

/// The autostacks' decisions about a patch.
pub(super) struct Stacking {
    /// For each module stacked, modulations copied with a stack among them, its autostack.
    pub owner: BTreeMap<ModuleId, ModuleId>,
    /// The connections as they are played.
    pub played: Vec<(ConnectionId, Option<ConnectionId>, Connection)>,
    /// Each governed module's first input and first output for sound.
    pub ports: BTreeMap<ModuleId, (Option<usize>, Option<usize>)>,
    /// Each module's place in its run, which a function's `m` is.
    pub place: BTreeMap<ModuleId, usize>,
    /// The row a module in one is in, by the row's first and last modules.
    pub row: BTreeMap<ModuleId, (ModuleId, ModuleId)>,
    /// The runs, each in the order of the sound.
    pub runs: Vec<Vec<ModuleId>>,
}

impl Stacking {
    /// Whether the autostack `stack` stacks the module, other than as a modulation copied
    /// with it.
    pub fn is_member(&self, id: ModuleId, stack: ModuleId) -> bool {
        self.ports.contains_key(&id) && self.owner.get(&id) == Some(&stack)
    }

    /// Whether an input is a row's first for sound, which its first copy alone hears from
    /// outside the row.
    pub fn is_entry(&self, id: ModuleId, port: usize) -> bool {
        self.row.contains_key(&id) && self.ports[&id].0 == Some(port)
    }
}

impl Document {
    /// How the autostacks stack the patch; nothing where they stack nothing.
    pub(super) fn stacking(&self) -> Option<Stacking> {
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
        // A mid side processor working on both parts says the part at its output: a modulation
        // copied with its stack that hears it hears the copy's own.
        for (_, _, c) in &played {
            if owner.get(&c.to.module) == Some(&c.from.module)
                && self.modules[&c.from.module].spec.governs() == Some(crate::module::Governs::Parts)
            {
                hearing.insert(c.to.module);
            }
        }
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
        let mut runs: Vec<Vec<ModuleId>> = Vec::new();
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
            if owner.contains_key(&start) {
                runs.push(run);
            }
        }

        Some(Stacking { owner, played, ports, place, row, runs })
    }
}

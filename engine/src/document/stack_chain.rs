//! What an autostack's stack comes to, in words (Rory, 6 December 2026: "the metamodule could
//! show after its mode what the effective chain is right now ... sent over by the plugin, so
//! edge cases don't deviate it"): worked out from the same [`Stacking`] the patch is played by.
//!
//! ```text
//! filter1 x3 into drive1 into gain1 x3
//! (filter1, gain1) x3
//! filter1 x3 side by side, added into drive1 into gain1 x3 side by side, added
//! ```
//!
//! A module said "x3" is its copies one after another, in a bracket the modules in turn; "side
//! by side" is copies that do not hear one another, and what follows says how they are heard.
//! A module with no count is between two of the stack's and played once, or by another stack's
//! account. Chains that part are said one after another.

use std::collections::{BTreeMap, BTreeSet};

use super::stacking::Stacking;
use super::{Document, ModuleId};
use crate::grouped::{Mode, Outward};

/// A module or run of modules said as one.
struct Unit {
    said: String,
    /// Stacked with copies that do not hear one another.
    side_by_side: bool,
}

impl Document {
    /// The chain an autostack's stack is played as; nothing for any other module.
    pub fn stack_chain(&self, stack: ModuleId) -> Option<String> {
        let stacker = self.module(stack)?.as_stacker()?;
        let name = |id: ModuleId| self.name(id).unwrap_or_default().to_string();
        let governed: Vec<ModuleId> = self.governings().filter(|(_, g)| g.from == stack).map(|(_, g)| g.to).collect();
        let stacking = self.stacking();
        let mine = |id: ModuleId| stacking.as_ref().is_some_and(|s| s.is_member(id, stack));
        let mut left: Vec<String> = governed
            .iter()
            .filter(|&&id| stacker.count > 1 && !mine(id))
            .map(|&id| {
                let why = if self.bypassed(id) { "bypassed" } else { "not stacked here" };
                format!("{} {why}", name(id))
            })
            .collect();
        let chain = stacking.as_ref().filter(|_| governed.iter().any(|&id| mine(id))).map(|s| self.said(s, stack));
        let mut all = vec![chain.unwrap_or_else(|| "nothing stacked".to_string())];
        all.append(&mut left);
        Some(all.join("; "))
    }

    fn said(&self, stacking: &Stacking, stack: ModuleId) -> String {
        let stacker = self.module(stack).and_then(|spec| spec.as_stacker()).expect("asked of an autostack");
        let (count, mode) = (stacker.count, stacker.mode);
        let name = |id: ModuleId| self.name(id).unwrap_or_default().to_string();
        let sound: Vec<(ModuleId, usize, ModuleId, usize)> = stacking
            .played
            .iter()
            .map(|(_, _, c)| c)
            .filter(|c| {
                !c.delayed
                    && c.from.module != c.to.module
                    && self
                        .module(c.from.module)
                        .is_some_and(|s| !s.is_modulation() && s.outputs().get(c.from.port).is_some_and(|o| o.audio))
                    && self
                        .module(c.to.module)
                        .is_some_and(|s| !s.is_modulation() && s.inputs().get(c.to.port).is_some_and(|i| i.audio))
            })
            .map(|c| (c.from.module, c.from.port, c.to.module, c.to.port))
            .collect();

        // The stack's own modules as units, a run whose copies go through it together as one.
        let mut units: Vec<Unit> = Vec::new();
        let mut unit_of: BTreeMap<ModuleId, usize> = BTreeMap::new();
        for run in stacking.runs.iter().filter(|run| stacking.is_member(run[0], stack)) {
            let in_turn = mode == Mode::Alternating && stacking.row.contains_key(&run[0]);
            let together = in_turn || matches!(mode, Mode::Parallel | Mode::ParallelMean);
            let parts: Vec<&[ModuleId]> = if together { vec![&run[..]] } else { run.chunks(1).collect() };
            for part in parts {
                let names: Vec<String> = part.iter().map(|&id| name(id)).collect();
                let names = if names.len() > 1 { format!("({})", names.join(", ")) } else { names[0].clone() };
                let side_by_side = !stacking.row.contains_key(&part[0]);
                let beside = if side_by_side { " side by side" } else { "" };
                for &id in part {
                    unit_of.insert(id, units.len());
                }
                units.push(Unit { said: format!("{names} x{count}{beside}"), side_by_side });
            }
        }
        // Those between two of them, by their sound.
        let reached = |forward: bool| {
            let mut seen: BTreeSet<ModuleId> = unit_of.keys().copied().collect();
            loop {
                let before = seen.len();
                for &(from, _, to, _) in &sound {
                    let (near, far) = if forward { (from, to) } else { (to, from) };
                    if seen.contains(&near) {
                        seen.insert(far);
                    }
                }
                if seen.len() == before {
                    return seen;
                }
            }
        };
        let (after, before) = (reached(true), reached(false));
        for &id in after.intersection(&before) {
            if !unit_of.contains_key(&id) {
                unit_of.insert(id, units.len());
                units.push(Unit { said: name(id), side_by_side: false });
            }
        }

        // Each unit's way on to each it feeds, in words.
        let heard = |outward: Outward| match outward {
            Outward::First => ", first copy",
            Outward::Total => ", added",
            Outward::Mean => ", averaged",
        };
        let outward = match mode {
            Mode::Parallel => Outward::Total,
            Mode::ParallelMean => Outward::Mean,
            Mode::Serial | Mode::Alternating => stacker.outward,
        };
        let mut next: Vec<BTreeMap<usize, String>> = units.iter().map(|_| BTreeMap::new()).collect();
        let mut leaves = vec![false; units.len()];
        for &(from, _, to, port) in &sound {
            let Some(&a) = unit_of.get(&from) else { continue };
            let Some(&b) = unit_of.get(&to) else {
                leaves[a] = true;
                continue;
            };
            if a == b {
                continue;
            }
            let paired =
                stacking.is_member(from, stack) && stacking.is_member(to, stack) && !stacking.is_entry(to, port);
            let way = if paired {
                " copy to copy into".to_string()
            } else if units[a].side_by_side {
                format!("{} into", heard(outward))
            } else {
                " into".to_string()
            };
            next[a].insert(b, way);
        }
        let mut feeding = vec![0usize; units.len()];
        for ways in &next {
            for &b in ways.keys() {
                feeding[b] += 1;
            }
        }
        // A unit carries on the chain of the one that feeds it where neither parts there.
        let carries: BTreeSet<usize> = next
            .iter()
            .filter(|ways| ways.len() == 1)
            .flat_map(|ways| ways.keys().copied())
            .filter(|&b| feeding[b] == 1)
            .collect();
        // In the order of the sound.
        let mut order = Vec::new();
        let mut waiting = feeding.clone();
        let mut ready: Vec<usize> = (0..units.len()).filter(|&u| waiting[u] == 0).rev().collect();
        while let Some(u) = ready.pop() {
            order.push(u);
            for &b in next[u].keys() {
                waiting[b] -= 1;
                if waiting[b] == 0 {
                    ready.push(b);
                }
            }
        }
        order.extend((0..units.len()).filter(|&u| waiting[u] > 0));
        let mut chains = Vec::new();
        for &start in order.iter().filter(|u| !carries.contains(u)) {
            let (mut at, mut said) = (start, units[start].said.clone());
            while next[at].len() == 1
                && let Some((&b, way)) = next[at].iter().next()
                && carries.contains(&b)
            {
                said = format!("{said}{way} {}", units[b].said);
                at = b;
            }
            if next[at].is_empty() {
                if units[at].side_by_side && leaves[at] {
                    said += heard(outward);
                }
            } else {
                let mut ways: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
                for (&b, way) in &next[at] {
                    ways.entry(way).or_default().push(&units[b].said);
                }
                let ways: Vec<String> = ways.iter().map(|(way, to)| format!("{way} {}", to.join(" and "))).collect();
                said += &ways.join(", and");
            }
            chains.push(said);
        }
        chains.join("; ")
    }
}

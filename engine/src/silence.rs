//! What the player's mutes and solos silence (Rory, 5 October 2026): which connections are not
//! played, and which modules are heard nowhere because of them.
//!
//! A muted module's connections are not played, as if they were not there, so an input it fed
//! rests as it would with nothing connected; it still runs, so unmuted it is where it would have
//! been. A modulation is muted with its modulator, as it is shown as part of the connection
//! through it, and a modulation left without its modulator would hold the input at its minimum.
//!
//! A solo silences what would be heard beside the module soloed, its sisters in the graph. For
//! a module that gives sound, they are the sound connections into everything downstream of it,
//! as far as the output, that come from neither it nor anything downstream of it: soloing one
//! of two oscillators into a filter takes the other's connection away, and one fed into the voice
//! sum beside the filter too. They are connections and not modules, so a module that feeds both
//! the soloed one and, directly, something after it is cut only where it goes around it. For a
//! modulator, one whose connections are all modulations, they are the other modulations into
//! the modules it modulates: soloing one of two LFOs on a filter turns the other off (Rory's
//! word). Modulations into the path of a soloed sound are left alone, so an LFO on its filter
//! still sweeps it. Two solos keep what either keeps. A module both muted and soloed is muted.

use std::collections::BTreeSet;

use crate::document::{Connection, ConnectionId, Document, ModuleId};
use crate::modules::Modulation;

/// What is silenced.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Silenced {
    /// The connections not played.
    pub connections: BTreeSet<ConnectionId>,
    /// Modules not muted themselves, and not modulations, that give something and have all of
    /// it silenced: what a player hears nothing of, by another's mute or a solo.
    pub modules: BTreeSet<ModuleId>,
}

/// What the mutes and solos of `document` silence.
pub fn silenced(document: &Document) -> Silenced {
    let connections: Vec<(ConnectionId, Connection)> = document.connections().collect();
    let is_modulation =
        |module: ModuleId| document.module(module).is_some_and(|spec| spec.is_modulation());
    let into_sound = |connection: &Connection| {
        !is_modulation(connection.to.module)
            && document
                .module(connection.to.module)
                .and_then(|spec| spec.inputs().get(connection.to.port).map(|input| input.audio))
                .unwrap_or(false)
    };
    let modulators_of = |modulation: ModuleId| -> Vec<ModuleId> {
        connections
            .iter()
            .filter(|(_, c)| c.to.module == modulation && c.to.port == Modulation::SIGNAL)
            .map(|(_, c)| c.from.module)
            .collect()
    };
    let mut silent = BTreeSet::new();

    // Mutes, a flow's reaching everything within it, and every modulation whose modulators are
    // all muted.
    let muted = |id: ModuleId| document.muted(id) || document.flows_around(id).iter().any(|&flow| document.muted(flow));
    let mut quiet: BTreeSet<ModuleId> =
        document.modules().map(|(id, _)| id).filter(|&id| muted(id)).collect();
    loop {
        let more: Vec<ModuleId> = document
            .modules()
            .map(|(id, _)| id)
            .filter(|&id| is_modulation(id) && !quiet.contains(&id))
            .filter(|&id| {
                let modulators = modulators_of(id);
                !modulators.is_empty() && modulators.iter().all(|m| quiet.contains(m))
            })
            .collect();
        if more.is_empty() {
            break;
        }
        quiet.extend(more);
    }
    for (id, connection) in &connections {
        if quiet.contains(&connection.from.module) {
            silent.insert(*id);
        }
    }

    // Solos. A flow soloed is everything within it that gives sound outside it, soloed.
    let mut soloed: BTreeSet<ModuleId> =
        document.modules().map(|(id, _)| id).filter(|&id| document.soloed(id)).collect();
    for flow in soloed.clone().into_iter().filter(|&id| document.is_flow(id)) {
        let within = document.within(flow);
        soloed.extend(within.iter().copied().filter(|&member| {
            connections
                .iter()
                .any(|(_, c)| c.from.module == member && into_sound(c) && !within.contains(&c.to.module))
        }));
    }
    let (sounding, modulating): (Vec<ModuleId>, Vec<ModuleId>) =
        soloed.iter().partition(|&&module| {
            connections
                .iter()
                .any(|(_, c)| c.from.module == module && into_sound(c))
        });
    // Everything downstream of a soloed sound, by sound, and what is kept: those and the soloed.
    let mut downstream = BTreeSet::new();
    let mut waiting: Vec<ModuleId> = sounding.clone();
    while let Some(module) = waiting.pop() {
        for (_, c) in &connections {
            if c.from.module == module && into_sound(c) && downstream.insert(c.to.module) {
                waiting.push(c.to.module);
            }
        }
    }
    let kept: BTreeSet<ModuleId> = downstream.iter().copied().chain(sounding.iter().copied()).collect();
    for (id, c) in &connections {
        if into_sound(c) && downstream.contains(&c.to.module) && !kept.contains(&c.from.module) {
            silent.insert(*id);
        }
    }
    // A soloed modulator's sisters: the other modulations into what it modulates.
    let fed_by = |modulation: ModuleId| -> Vec<ModuleId> {
        connections
            .iter()
            .filter(|(_, c)| c.from.module == modulation)
            .map(|(_, c)| c.to.module)
            .collect()
    };
    let mut modulated = BTreeSet::new();
    for &modulator in &modulating {
        for (_, c) in connections.iter().filter(|(_, c)| c.from.module == modulator) {
            if is_modulation(c.to.module) {
                modulated.extend(fed_by(c.to.module));
            } else {
                modulated.insert(c.to.module);
            }
        }
    }
    for (id, c) in &connections {
        if modulated.contains(&c.to.module)
            && is_modulation(c.from.module)
            && !modulators_of(c.from.module).iter().any(|m| soloed.contains(m))
        {
            silent.insert(*id);
        }
    }

    // The modules heard nowhere: each connection out of them silent, or into a modulation whose
    // every connection out is.
    let gone = |c: &(ConnectionId, Connection)| {
        silent.contains(&c.0)
            || (is_modulation(c.1.to.module)
                && connections
                    .iter()
                    .filter(|(_, onward)| onward.from.module == c.1.to.module)
                    .all(|(id, _)| silent.contains(id)))
    };
    let modules = document
        .modules()
        .map(|(id, _)| id)
        .filter(|&id| !muted(id) && !is_modulation(id))
        .filter(|&id| {
            let out: Vec<&(ConnectionId, Connection)> =
                connections.iter().filter(|(_, c)| c.from.module == id).collect();
            !out.is_empty() && out.into_iter().all(gone)
        })
        .collect();
    Silenced {
        connections: silent,
        modules,
    }
}

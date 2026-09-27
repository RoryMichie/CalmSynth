//! The document keeps its rule: with its delayed connections taken out, a patch has no cycle.

use calmsynth_engine::modules::{Gain, Sine};
use calmsynth_engine::{Document, EditError};
use calmsynth_testing::patches;
use proptest::prelude::*;

/// Whether the patch has a cycle among its undelayed connections, found by taking away, over and
/// over, every module that nothing undelayed arrives at. What cannot be taken away is on a cycle
/// or downstream of one.
fn has_an_undelayed_cycle(document: &Document) -> bool {
    let mut modules: Vec<_> = document.modules().map(|(id, _)| id).collect();
    let mut connections: Vec<_> = document
        .connections()
        .map(|(_, connection)| connection)
        .filter(|connection| !connection.delayed)
        .collect();
    loop {
        let before = modules.len();
        modules.retain(|&module| {
            connections
                .iter()
                .any(|connection| connection.to.module == module)
        });
        connections.retain(|connection| modules.contains(&connection.from.module));
        if modules.is_empty() {
            return false;
        }
        if modules.len() == before {
            return true;
        }
    }
}

#[test]
fn a_connection_that_closes_a_cycle_is_made_delayed() {
    let mut patch = Document::new();
    let first = patch.add(Gain { amount: 0.5 });
    let second = patch.add(Gain { amount: 0.5 });
    let third = patch.add(Gain { amount: 0.5 });
    assert!(
        !patch
            .connect(first.port(0), second.port(0))
            .unwrap()
            .delayed
    );
    assert!(
        !patch
            .connect(second.port(0), third.port(0))
            .unwrap()
            .delayed
    );
    assert!(patch.connect(third.port(0), first.port(0)).unwrap().delayed);
}

#[test]
fn a_module_connected_to_itself_is_a_cycle() {
    let mut patch = Document::new();
    let oscillator = patch.add(Sine { frequency: 440.0 });
    assert!(
        patch
            .connect(oscillator.port(0), oscillator.port(0))
            .unwrap()
            .delayed
    );
}

#[test]
fn the_delay_cannot_be_taken_off_the_only_delayed_connection_of_a_cycle() {
    let mut patch = Document::new();
    let first = patch.add(Gain { amount: 0.5 });
    let second = patch.add(Gain { amount: 0.5 });
    let forward = patch.connect(first.port(0), second.port(0)).unwrap();
    let back = patch.connect(second.port(0), first.port(0)).unwrap();
    assert_eq!(
        patch.set_delayed(back.id, false),
        Err(EditError::WouldCloseCycle)
    );

    // With a delay on the other connection as well, either may lose its own, but not both.
    patch.set_delayed(forward.id, true).unwrap();
    patch.set_delayed(back.id, false).unwrap();
    assert_eq!(
        patch.set_delayed(forward.id, false),
        Err(EditError::WouldCloseCycle)
    );
}

#[test]
fn a_delayed_connection_stays_delayed_when_its_cycle_is_broken_elsewhere() {
    let mut patch = Document::new();
    let first = patch.add(Gain { amount: 0.5 });
    let second = patch.add(Gain { amount: 0.5 });
    let forward = patch.connect(first.port(0), second.port(0)).unwrap();
    let back = patch.connect(second.port(0), first.port(0)).unwrap();
    patch.disconnect(forward.id).unwrap();
    assert!(patch.connection(back.id).unwrap().delayed);
}

#[test]
fn the_same_two_ports_are_connected_once() {
    let mut patch = Document::new();
    let oscillator = patch.add(Sine { frequency: 440.0 });
    let output = patch.output();
    patch.connect(oscillator.port(0), output.port(0)).unwrap();
    assert_eq!(
        patch.connect(oscillator.port(0), output.port(0)),
        Err(EditError::AlreadyConnected)
    );
}

#[test]
fn removing_a_module_removes_its_connections() {
    let mut patch = Document::new();
    let oscillator = patch.add(Sine { frequency: 440.0 });
    let output = patch.output();
    patch.connect(oscillator.port(0), output.port(0)).unwrap();
    patch.remove(oscillator).unwrap();
    assert_eq!(patch.connections().count(), 0);
    assert_eq!(patch.remove(output), Err(EditError::OutputCannotBeRemoved));
}

proptest! {
    #[test]
    fn no_run_of_edits_breaks_the_rule(edits in patches::edits()) {
        let mut patch = Document::new();
        for edit in &edits {
            edit.apply(&mut patch);
            prop_assert!(!has_an_undelayed_cycle(&patch), "after {edit:?}");
        }
    }
}

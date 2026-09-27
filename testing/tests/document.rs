//! The document: its rule that a patch without its delayed connections has no cycle, what a new
//! connection starts as, and which modules are per voice.

use calmsynth_engine::modules::{Envelope, Gain, Retrigger, Sine, SummedVoices};
use calmsynth_engine::{Combines, Document, EditError, Voicing};
use calmsynth_testing::patches;
use proptest::prelude::*;

const GAIN: Gain = Gain { gain: 0.5 };

fn envelope() -> Envelope {
    Envelope {
        attack: 0.01,
        decay: 0.1,
        sustain: 0.5,
        release: 0.1,
        retrigger: Retrigger::EveryNote,
    }
}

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
    let first = patch.add(GAIN);
    let second = patch.add(GAIN);
    let third = patch.add(GAIN);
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
    let oscillator = patch.add(Sine::hertz(440.0));
    let closing = patch.connect(oscillator.port(0), oscillator.port(Sine::PHASE));
    assert!(closing.unwrap().delayed);
}

#[test]
fn the_delay_cannot_be_taken_off_the_only_delayed_connection_of_a_cycle() {
    let mut patch = Document::new();
    let first = patch.add(GAIN);
    let second = patch.add(GAIN);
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
    let first = patch.add(GAIN);
    let second = patch.add(GAIN);
    let forward = patch.connect(first.port(0), second.port(0)).unwrap();
    let back = patch.connect(second.port(0), first.port(0)).unwrap();
    patch.disconnect(forward.id).unwrap();
    assert!(patch.connection(back.id).unwrap().delayed);
}

#[test]
fn the_same_two_ports_are_connected_once() {
    let mut patch = Document::new();
    let oscillator = patch.add(Sine::hertz(440.0));
    let output = patch.output();
    patch.connect(oscillator.port(0), output.port(0)).unwrap();
    assert_eq!(
        patch.connect(oscillator.port(0), output.port(0)),
        Err(EditError::AlreadyConnected)
    );
}

#[test]
fn a_module_has_the_ports_its_kind_has() {
    let mut patch = Document::new();
    let oscillator = patch.add(Sine::hertz(440.0));
    let gain = patch.add(GAIN);
    let envelope = patch.add(envelope());
    patch
        .connect(oscillator.port(0), gain.port(Gain::GAIN))
        .unwrap();
    assert_eq!(
        patch.connect(oscillator.port(0), gain.port(2)),
        Err(EditError::NoSuchPort)
    );
    assert_eq!(
        patch.connect(oscillator.port(1), gain.port(0)),
        Err(EditError::NoSuchPort)
    );
    assert_eq!(
        patch.connect(oscillator.port(0), envelope.port(0)),
        Err(EditError::NoSuchPort)
    );
}

#[test]
fn removing_a_module_removes_its_connections() {
    let mut patch = Document::new();
    let oscillator = patch.add(Sine::hertz(440.0));
    let output = patch.output();
    patch.connect(oscillator.port(0), output.port(0)).unwrap();
    patch.remove(oscillator).unwrap();
    assert_eq!(patch.connections().count(), 0);
    assert_eq!(patch.remove(output), Err(EditError::OutputCannotBeRemoved));
}

#[test]
fn a_new_connection_brings_all_of_its_signal_and_does_what_the_input_usually_has_done() {
    let mut patch = Document::new();
    let envelope = patch.add(envelope());
    let oscillator = patch.add(Sine::ratio(1.0));
    let gain = patch.add(GAIN);
    let to_phase = patch.connect(envelope.port(0), oscillator.port(Sine::PHASE));
    let to_gain = patch.connect(envelope.port(0), gain.port(Gain::GAIN));
    let to_audio = patch.connect(oscillator.port(0), gain.port(Gain::AUDIO));
    let of = |connected: Result<_, _>| {
        let connected: calmsynth_engine::Connected = connected.unwrap();
        let connection = patch.connection(connected.id).unwrap();
        (connection.amount, connection.combines)
    };
    assert_eq!(of(to_phase), (1.0, Combines::Adds));
    assert_eq!(of(to_gain), (1.0, Combines::Multiplies));
    assert_eq!(of(to_audio), (1.0, Combines::Adds));
}

#[test]
fn modules_start_as_their_kind_usually_is_and_the_patch_may_say_otherwise() {
    let mut patch = Document::new();
    let played = patch.add(Sine::ratio(1.0));
    let fixed = patch.add(Sine::hertz(5.0));
    let gain = patch.add(GAIN);
    assert_eq!(patch.voicing(played), Some(Voicing::PerVoice));
    assert_eq!(patch.voicing(fixed), Some(Voicing::Global));
    assert_eq!(patch.voicing(gain), Some(Voicing::Follow));
    patch.set_voicing(fixed, Voicing::PerVoice).unwrap();
    assert_eq!(patch.voicing(fixed), Some(Voicing::PerVoice));
}

#[test]
fn the_output_and_the_summed_voices_are_what_they_are() {
    let mut patch = Document::new();
    let summed = patch.add(SummedVoices { gain: 1.0 });
    let output = patch.output();
    for voicing in [Voicing::PerVoice, Voicing::Global, Voicing::Follow] {
        assert_eq!(
            patch.set_voicing(output, voicing),
            Err(EditError::VoicingIsFixed)
        );
        assert_eq!(
            patch.set_voicing(summed, voicing),
            Err(EditError::VoicingIsFixed)
        );
    }
    assert!(patch.per_voice().contains(&summed));
    assert!(!patch.per_voice().contains(&output));
}

#[test]
fn a_patch_has_from_1_to_64_voices() {
    let mut patch = Document::new();
    assert_eq!(patch.voices(), 16);
    assert_eq!(patch.set_voices(0), Err(EditError::NoSuchNumberOfVoices));
    assert_eq!(patch.set_voices(65), Err(EditError::NoSuchNumberOfVoices));
    patch.set_voices(64).unwrap();
    patch.set_voices(1).unwrap();
}

#[test]
fn a_module_that_follows_is_per_voice_if_anything_per_voice_feeds_it() {
    let mut patch = Document::new();
    let played = patch.add(Sine::ratio(1.0));
    let fixed = patch.add(Sine::hertz(5.0));
    let after_played = patch.add(GAIN);
    let after_that = patch.add(GAIN);
    let after_fixed = patch.add(GAIN);
    let alone = patch.add(GAIN);
    patch.connect(played.port(0), after_played.port(0)).unwrap();
    patch
        .connect(after_played.port(0), after_that.port(0))
        .unwrap();
    patch.connect(fixed.port(0), after_fixed.port(0)).unwrap();

    let per_voice = patch.per_voice();
    assert!(per_voice.contains(&played));
    assert!(per_voice.contains(&after_played));
    assert!(per_voice.contains(&after_that));
    assert!(!per_voice.contains(&fixed));
    assert!(!per_voice.contains(&after_fixed));
    assert!(!per_voice.contains(&alone));

    // One connection from anything per voice is enough, to a parameter as much as to the sound.
    let envelope = patch.add(envelope());
    patch
        .connect(envelope.port(0), after_fixed.port(Gain::GAIN))
        .unwrap();
    assert!(patch.per_voice().contains(&after_fixed));
}

#[test]
fn what_comes_after_the_summed_voices_is_global() {
    let mut patch = Document::new();
    let played = patch.add(Sine::ratio(1.0));
    let summed = patch.add(SummedVoices { gain: 1.0 });
    let after = patch.add(GAIN);
    patch.connect(played.port(0), summed.port(0)).unwrap();
    patch.connect(summed.port(0), after.port(0)).unwrap();
    assert!(!patch.per_voice().contains(&after));
}

#[test]
fn followers_that_feed_only_one_another_are_global() {
    let mut patch = Document::new();
    let first = patch.add(GAIN);
    let second = patch.add(GAIN);
    patch.connect(first.port(0), second.port(0)).unwrap();
    patch.connect(second.port(0), first.port(0)).unwrap();
    assert!(patch.per_voice().is_empty());

    // And a delayed connection from something per voice is a connection like any other.
    let played = patch.add(Sine::ratio(1.0));
    let joining = patch.connect(played.port(0), first.port(0)).unwrap();
    patch.set_delayed(joining.id, true).unwrap();
    assert!(patch.per_voice().contains(&first));
    assert!(patch.per_voice().contains(&second));
}

#[test]
fn a_module_told_to_be_global_is_global_whatever_feeds_it() {
    let mut patch = Document::new();
    let played = patch.add(Sine::ratio(1.0));
    let gain = patch.add(GAIN);
    let after = patch.add(GAIN);
    patch.connect(played.port(0), gain.port(0)).unwrap();
    patch.connect(gain.port(0), after.port(0)).unwrap();
    patch.set_voicing(gain, Voicing::Global).unwrap();
    assert!(!patch.per_voice().contains(&gain));
    assert!(!patch.per_voice().contains(&after));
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

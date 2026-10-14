//! Notes as signals (docs/ideas.md, section 2): MIDI notes gives a channel for each key held, its
//! pitch, its gate carrying the note's number, its velocity, and its pressure; what follows it is
//! copied once for each key held; the same in any blocks, as the reference has it, and split.

use calmsynth_engine::modules::{Gain, MidiNotes, Oscillator, Shape};
use calmsynth_engine::{Copies, Document, EngineConfig, Event, Played, Serial, Voicing};
use calmsynth_render::{render, render_split};
use calmsynth_testing::{Threads, assert_same_bits};

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

fn pressed(at: usize, key: u8, velocity: f32) -> Event {
    Event {
        at,
        played: Played::Pressed { key, velocity },
    }
}

fn released(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Released { key },
    }
}

/// C pressed, E after it, C let go, C again: notes 1, 2, and 3.
fn played() -> Vec<Event> {
    vec![pressed(10, 60, 0.5), pressed(100, 64, 0.25), released(200, 60), pressed(300, 60, 1.0), released(400, 64)]
}

/// One of MIDI notes' outputs straight into the output, every key's added.
fn heard(port: usize) -> Vec<f32> {
    let mut patch = Document::new();
    let notes = patch.add(MidiNotes);
    let output = patch.output();
    patch.connect(notes.port(port), output.port(0)).unwrap();
    render(&patch, CONFIG, &[500], &played()).left
}

#[test]
fn each_key_held_is_a_channel_and_its_gate_its_note_s_number() {
    let gate = heard(MidiNotes::GATE);
    assert_eq!(gate[5], 0.0);
    assert_eq!(gate[50], 1.0);
    assert_eq!(gate[150], 1.0 + 2.0);
    assert_eq!(gate[250], 2.0);
    // C again is a new note: number 3.
    assert_eq!(gate[350], 2.0 + 3.0);
    assert_eq!(gate[450], 3.0);
    let pitch = heard(MidiNotes::PITCH);
    assert_eq!(pitch[150], (60.0 - 69.0) + (64.0 - 69.0));
    let velocity = heard(MidiNotes::VELOCITY);
    assert_eq!(velocity[150], 0.75);
    assert_eq!(velocity[450], 1.0);
}

#[test]
fn what_follows_midi_notes_is_copied_for_its_notes() {
    let mut patch = Document::new();
    let notes = patch.add(MidiNotes);
    let gain = patch.add(Gain { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(notes.port(MidiNotes::PITCH), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), output.port(0)).unwrap();
    let copies = patch.voice_groups();
    assert_eq!(copies.get(&notes), Some(&Copies::Notes(notes)));
    assert_eq!(copies.get(&gain), Some(&Copies::Notes(notes)));
    assert_eq!(patch.note_sources(), [notes]);
}

#[test]
fn copies_for_notes_are_the_same_in_any_blocks_as_the_reference_and_split() {
    // A sine for each key, by MIDI notes' pitch, at a frequency of its own, with its velocity
    // as its level; and the patch's own voices playing beside.
    let mut patch = Document::new();
    let notes = patch.add(MidiNotes);
    let sine = patch.add(Oscillator { tracking: 0.0, ..Oscillator::hertz(220.0).shaped(Shape::Sine) });
    patch.set_voicing(sine, Voicing::Follow).unwrap();
    let level = patch.add(Gain { amplitude: 0.0 });
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = patch.output();
    patch.modulate(notes.port(MidiNotes::PITCH), sine.port(Oscillator::FREQUENCY), -100.0, 100.0).unwrap();
    patch.connect(sine.port(0), level.port(Gain::AUDIO)).unwrap();
    patch.connect(notes.port(MidiNotes::VELOCITY), level.port(Gain::AMPLITUDE)).unwrap();
    patch.connect(level.port(0), output.port(0)).unwrap();
    patch.connect(saw.port(0), output.port(0)).unwrap();
    assert_eq!(patch.voice_groups().get(&sine), Some(&Copies::Notes(notes)));
    let played = played();
    let whole = render(&patch, CONFIG, &[500], &played).both();
    assert!(whole.iter().any(|s| s.abs() > 0.1));
    let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 103, 300], &played).both();
    assert_same_bits(&whole, &cut);
    let reference = calmsynth_testing::reference::render_one_sample_at_a_time(&patch, CONFIG, 500, &played).concat();
    assert_same_bits(&whole, &reference);
    for tasks in [2, 5] {
        assert_same_bits(&render_split(&patch, CONFIG, &[500], &played, tasks, &Threads).both(), &whole);
        assert_same_bits(&render_split(&patch, CONFIG, &[500], &played, tasks, &Serial).both(), &whole);
    }
}

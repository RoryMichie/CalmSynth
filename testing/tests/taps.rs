//! Taps: a port listened to as the patch plays gives what the patch has there, to the bit, note
//! by note for a module per voice.

use calmsynth_engine::modules::{Gain, NoteSignals, Oscillator, Shape, Supertap};
use calmsynth_engine::{
    Combines, Document, Engine, EngineConfig, Event, Planner, Played, TapVoice, Tapped,
};
use calmsynth_testing::{TestOnlyHalves, assert_same_bits};

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

fn pressed(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Pressed { key, velocity: 1.0 },
    }
}

/// What a tap heard: which tap, the note, where it began, and its two sides.
struct Heard {
    tap: usize,
    voice: Option<TapVoice>,
    start: u64,
    left: Vec<f32>,
    right: Vec<f32>,
}

/// Plays `played` over `samples` in blocks of `block`, listening to `taps`: the sound's left,
/// and what each tap heard, a trace for each tap and note.
fn listened(
    patch: &Document,
    taps: &[Tapped],
    samples: usize,
    block: usize,
    played: &[Event],
) -> (Vec<f32>, Vec<Heard>) {
    let mut engine = Engine::new();
    engine.install(Planner::new(CONFIG).plan(patch));
    let (mut sound, mut heard): (Vec<f32>, Vec<Heard>) = (Vec::new(), Vec::new());
    let mut done = 0;
    while done < samples {
        let length = block.min(samples - done);
        let events: Vec<Event> = played
            .iter()
            .filter(|e| (done..done + length).contains(&e.at))
            .map(|e| Event { at: e.at - done, played: e.played })
            .collect();
        let (mut left, mut right) = (vec![0.0; length], vec![0.0; length]);
        engine.process_tapped(&events, &mut left, &mut right, taps, &mut |tapped| {
            let press = tapped.voice.map(|voice| voice.press);
            let found = heard
                .iter()
                .position(|h| h.tap == tapped.tap && h.voice.map(|v| v.press) == press);
            let index = found.unwrap_or_else(|| {
                heard.push(Heard {
                    tap: tapped.tap,
                    voice: tapped.voice,
                    start: tapped.at,
                    left: Vec::new(),
                    right: Vec::new(),
                });
                heard.len() - 1
            });
            heard[index].left.extend_from_slice(tapped.left);
            heard[index].right.extend_from_slice(tapped.right);
        });
        sound.extend_from_slice(&left);
        done += length;
    }
    (sound, heard)
}

#[test]
fn the_outputs_input_is_what_is_heard() {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(100.0).shaped(Shape::Sine));
    let output = patch.output();
    patch.connect(sine.port(0), output.port(0)).unwrap();
    let taps = [Tapped::Input(output.port(0)), Tapped::Output(sine.port(0))];
    let (sound, heard) = listened(&patch, &taps, 4000, 333, &[pressed(0, 60)]);
    assert_eq!(heard.len(), 2);
    for trace in &heard {
        assert_eq!((trace.voice, trace.start), (None, 0));
        assert_same_bits(&trace.left, &sound);
    }
}

#[test]
fn each_note_is_a_trace_of_its_own() {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let output = patch.output();
    patch.connect(note.port(NoteSignals::KEY), output.port(0)).unwrap();
    let taps = [Tapped::Output(note.port(NoteSignals::KEY))];
    let (_, heard) = listened(&patch, &taps, 3000, 512, &[pressed(0, 60), pressed(1000, 64)]);
    assert_eq!(heard.len(), 2);
    let (first, second) = (&heard[0], &heard[1]);
    assert_eq!(first.voice.map(|v| (v.key, v.press)), Some((60, 0)));
    assert_eq!(second.voice.map(|v| (v.key, v.press)), Some((64, 1)));
    assert_eq!((first.start, second.start), (0, 1000));
    assert_eq!((first.left.len(), second.left.len()), (3000, 2000));
    // Each is its own key, throughout.
    let steady = |samples: &[f32]| samples.iter().all(|&s| s == samples[0]);
    assert!(steady(&first.left) && steady(&second.left));
    assert_eq!(second.left[0] - first.left[0], 4.0);
}

#[test]
fn an_input_is_heard_after_its_connections_and_rest() {
    // A gain on a sound of 1, the gate, gives out its amplitude as it hears it: its rest of 0.5,
    // multiplied by a sine's modulation from 1 to 3.
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let gain = patch.add(Gain { amplitude: 0.5 });
    let sine = patch.add(Oscillator::hertz(3.0).shaped(Shape::Sine));
    let output = patch.output();
    patch.connect(note.port(NoteSignals::GATE), gain.port(Gain::AUDIO)).unwrap();
    let modulated = patch.modulate(sine.port(0), gain.port(Gain::AMPLITUDE), 1.0, 3.0).unwrap();
    patch.set_combines(modulated.to.id, Combines::Multiplies).unwrap();
    patch.connect(gain.port(0), output.port(0)).unwrap();
    let taps = [Tapped::Input(gain.port(Gain::AMPLITUDE)), Tapped::Output(gain.port(0))];
    let (_, heard) = listened(&patch, &taps, 24_000, 100, &[pressed(0, 60)]);
    let (amplitude, out) = (&heard[0], &heard[1]);
    assert_eq!(amplitude.voice.map(|v| v.key), Some(60));
    assert_same_bits(&amplitude.left, &out.left);
    let lowest = amplitude.left.iter().copied().fold(f32::INFINITY, f32::min);
    let highest = amplitude.left.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    assert!((lowest - 0.5).abs() < 1e-3 && (highest - 1.5).abs() < 1e-3, "{lowest} to {highest}");
}

#[test]
fn a_module_of_two_halves_is_tapped_by_its_own_numbering() {
    // Its whole half's output is the module's second and that body's first; its own output, the
    // voice half's, is per voice.
    let mut patch = Document::new();
    let saw = patch.add(Oscillator {
        shape: Shape::Saw,
        ..Oscillator::ratio(1.0)
    });
    let halves = patch.add(TestOnlyHalves);
    let output = patch.output();
    patch.connect(saw.port(0), halves.port(TestOnlyHalves::AUDIO)).unwrap();
    patch.connect(halves.port(TestOnlyHalves::AUDIO_OUT), output.port(0)).unwrap();
    let taps = [
        Tapped::Output(halves.port(TestOnlyHalves::AUDIO_OUT)),
        Tapped::Output(halves.port(TestOnlyHalves::OWN)),
        Tapped::Input(halves.port(TestOnlyHalves::OFFSET)),
    ];
    let (sound, heard) = listened(&patch, &taps, 2000, 256, &[pressed(0, 60), pressed(500, 67)]);
    let of = |tap: usize| heard.iter().filter(|h| h.tap == tap).collect::<Vec<_>>();
    assert_eq!(of(0).len(), 1);
    assert_eq!(of(0)[0].voice, None);
    assert_same_bits(&of(0)[0].left, &sound);
    let own = of(1);
    assert_eq!(own.iter().map(|h| h.voice.map(|v| v.key)).collect::<Vec<_>>(), [Some(60), Some(67)]);
    assert_eq!(of(2).len(), 1);
    assert!(of(2)[0].left.iter().all(|&s| s == 0.0));
}

#[test]
fn a_tap_on_nothing_is_passed_over() {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(100.0).shaped(Shape::Sine));
    let output = patch.output();
    patch.connect(sine.port(0), output.port(0)).unwrap();
    let taps = [Tapped::Output(sine.port(7)), Tapped::Input(sine.port(9))];
    let (_, heard) = listened(&patch, &taps, 1000, 512, &[pressed(0, 60)]);
    assert!(heard.is_empty());
}

/// An output nothing is connected to, which a module may leave unwritten, is written while a tap
/// listens at it: a supertap's second tap heard alone at its own output is what it adds to the
/// sum, as when it is connected.
#[test]
fn a_tap_hears_an_output_nothing_is_connected_to() {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::hertz(100.0).shaped(Shape::Saw));
    let taps = patch.add(Supertap { dry: -120.0, ..Supertap::default() });
    let output = patch.output();
    patch.connect(saw.port(0), taps.port(Supertap::AUDIO)).unwrap();
    patch.connect(taps.port(0), output.port(0)).unwrap();
    let played = [pressed(0, 60)];
    let (_, unconnected) = listened(&patch, &[Tapped::Output(taps.port(Supertap::output(1)))], 24_000, 256, &played);
    let nowhere = patch.add(Gain { amplitude: 1.0 });
    patch.connect(taps.port(Supertap::output(1)), nowhere.port(Gain::AUDIO)).unwrap();
    let (_, connected) = listened(&patch, &[Tapped::Output(taps.port(Supertap::output(1)))], 24_000, 256, &played);
    assert_same_bits(&unconnected[0].left, &connected[0].left);
    assert!(connected[0].left.iter().any(|&s| s != 0.0));
}

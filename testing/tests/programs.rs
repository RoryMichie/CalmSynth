//! Cycles whose members all tick run as programs, a voice and a sample at a time, without the
//! general step (docs/engine/planning.md, section 6.1): the same bits as the reference, in any
//! blocks, and among shards.

use calmsynth_engine::modules::{Delay, DryWet, Gain, NoteSignals, Oscillator, Shape};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played, Serial, Voicing};
use calmsynth_render::{render, render_split};
use calmsynth_testing::reference::render_one_sample_at_a_time;
use calmsynth_testing::{Threads, assert_same_bits};

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

const SAMPLES: usize = 3000;

fn pressed(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Pressed { key, velocity: 0.8 },
    }
}

fn released(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Released { key },
    }
}

/// A plucked string in every voice, as RMPx CL builds it: a saw into a gain, two delays of
/// slightly different times, mixed by a dry wet, and back through a gain into the first, the
/// delays' times moved by the key; then, for all voices, two gains each fed back into itself
/// through a third, a filter of SynthEdit's kind. Returns the patch and the string's feedback.
fn patch() -> (Document, ModuleId) {
    let mut patch = Document::new();
    let output = patch.output();
    let note = patch.add(NoteSignals::default());
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let into = patch.add(Gain { amplitude: 0.5 });
    let a = patch.add(Delay { time: 0.002, longest: 0.05 });
    let b = patch.add(Delay { time: 0.0023, longest: 0.05 });
    let mix = patch.add(DryWet { dry: 0.5, wet: 0.5 });
    let feedback = patch.add(Gain { amplitude: 0.9 });
    patch.connect(saw.port(0), into.port(Gain::AUDIO)).unwrap();
    patch.connect(into.port(0), a.port(Delay::AUDIO)).unwrap();
    patch.connect(into.port(0), b.port(Delay::AUDIO)).unwrap();
    patch.connect(a.port(0), mix.port(DryWet::DRY)).unwrap();
    patch.connect(b.port(0), mix.port(DryWet::WET)).unwrap();
    patch.connect(mix.port(0), feedback.port(Gain::AUDIO)).unwrap();
    let back = patch.connect(feedback.port(0), into.port(Gain::AUDIO)).unwrap();
    assert!(back.delayed);
    patch.modulate(note.port(NoteSignals::KEY), a.port(Delay::TIME), 0.0, 0.0005).unwrap();
    // For all voices: two integrators of gains, each fed back into itself.
    let low = patch.add(Gain { amplitude: 0.3 });
    let band = patch.add(Gain { amplitude: 0.3 });
    let damp = patch.add(Gain { amplitude: -0.2 });
    for module in [low, band, damp] {
        patch.set_voicing(module, Voicing::Global).unwrap();
    }
    patch.connect(mix.port(0), band.port(Gain::AUDIO)).unwrap();
    patch.connect(band.port(0), low.port(Gain::AUDIO)).unwrap();
    patch.connect(low.port(0), low.port(Gain::AUDIO)).unwrap();
    patch.connect(band.port(0), damp.port(Gain::AUDIO)).unwrap();
    patch.connect(damp.port(0), band.port(Gain::AUDIO)).unwrap();
    patch.connect(low.port(0), output.port(0)).unwrap();
    (patch, feedback)
}

#[test]
fn a_cycle_of_modules_that_tick_sounds_as_the_reference() {
    let (patch, feedback) = patch();
    let played = [
        pressed(0, 48),
        pressed(100, 55),
        Event {
            at: 900,
            played: Played::Rest {
                input: feedback.port(Gain::AMPLITUDE),
                value: 0.5,
            },
        },
        released(1500, 48),
        pressed(2000, 67),
    ];
    let whole = render(&patch, CONFIG, &[SAMPLES], &played).both();
    assert!(whole.iter().any(|&sample| sample.abs() > 0.01));
    let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 64, 700, 1, 2138], &played).both();
    assert_same_bits(&cut, &whole);
    let [left, right] = render_one_sample_at_a_time(&patch, CONFIG, SAMPLES, &played);
    assert_same_bits(&[left, right].concat(), &whole);
    for tasks in [2, 3] {
        assert_same_bits(&render_split(&patch, CONFIG, &[SAMPLES], &played, tasks, &Threads).both(), &whole);
        assert_same_bits(&render_split(&patch, CONFIG, &[SAMPLES], &played, tasks, &Serial).both(), &whole);
    }
}

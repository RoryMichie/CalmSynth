//! Pure modules run for a span's first sample where every input stands still, and kept from the
//! span before where nothing they hear has changed (docs/engine/planning.md, section 5.4): the
//! same bits as every sample worked out, through notes begun again, rests set while playing,
//! in any blocks, among shards, and as the reference hears it.

use calmsynth_engine::modules::{Constant, Function, Gain, NoteSignals, Oscillator, Shape};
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

fn rest(at: usize, module: ModuleId, port: usize, value: f32) -> Event {
    Event {
        at,
        played: Played::Rest {
            input: module.port(port),
            value,
        },
    }
}

/// A saw through a gain, its amplitude moved through a function for every voice by the key and
/// by a constant played for all voices, its dB by a slow sine, its pitch by the velocity: chains
/// that stand still for a note's life, one fed from beyond the voices, and one that moves.
fn patch() -> (Document, ModuleId, ModuleId) {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let gain = patch.add(Gain { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(saw.port(0), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), output.port(0)).unwrap();
    let function = patch.add(Function::identity());
    patch.set_voicing(function, Voicing::PerVoice).unwrap();
    let key = patch.modulate(note.port(NoteSignals::KEY), function.port(Function::X), 0.0, 0.02).unwrap();
    patch.modulate(function.port(0), gain.port(Gain::AMPLITUDE), 0.2, 1.0).unwrap();
    let constant = patch.add(Constant { value: 0.5, ..Constant::default() });
    patch.set_voicing(constant, Voicing::Global).unwrap();
    patch.connect(constant.port(0), function.port(Function::X)).unwrap();
    let sine = patch.add(Oscillator::hertz(3.0));
    patch.modulate(sine.port(0), gain.port(Gain::DB), -3.0, 0.0).unwrap();
    patch.modulate(note.port(NoteSignals::VELOCITY), saw.port(Oscillator::PITCH), 0.0, 2.0).unwrap();
    (patch, constant, key.modulation)
}

#[test]
fn a_pure_module_kept_from_span_to_span_sounds_as_one_worked_out_every_sample() {
    let (patch, constant, key) = patch();
    // The constant moved while the first key's voice is silent, and the key played again into
    // the same voice once it has settled, which must not keep what the voice held for the last
    // note; the key's modulation's maximum, which nothing is connected to, moved while playing.
    let played = [
        pressed(0, 60),
        pressed(40, 67),
        released(300, 60),
        rest(400, constant, Constant::VALUE, -0.25),
        pressed(1000, 60),
        rest(1700, key, 2, 0.05),
        released(2200, 67),
        pressed(2500, 72),
    ];
    let whole = render(&patch, CONFIG, &[SAMPLES], &played).both();
    let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 64, 700, 1, 2138], &played).both();
    assert_same_bits(&cut, &whole);
    let [left, right] = render_one_sample_at_a_time(&patch, CONFIG, SAMPLES, &played);
    assert_same_bits(&[left, right].concat(), &whole);
    for tasks in [2, 3] {
        assert_same_bits(&render_split(&patch, CONFIG, &[SAMPLES], &played, tasks, &Threads).both(), &whole);
        assert_same_bits(&render_split(&patch, CONFIG, &[SAMPLES], &played, tasks, &Serial).both(), &whole);
    }
    // And something is heard, which moves with the keys.
    assert!(whole.iter().any(|&sample| sample.abs() > 0.01));
}

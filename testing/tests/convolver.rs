//! The convolver: an impulse through it is its response, at its rate or brought to the engine's;
//! the mix and gain; the same samples whatever the host's blocks; and a saved patch carries its
//! response.

use std::sync::Arc;

use calmsynth_engine::modules::{Convolver, Delay, Math, MathOperator, NoteSignals, Oscillator, Shape};
use calmsynth_engine::samples::{SampleAudio, SampleReference};
use calmsynth_engine::settings::SettingChange;
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played, Voicing};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

fn pressed(at: usize) -> Event {
    Event {
        at,
        played: Played::Pressed {
            key: 60,
            velocity: 1.0,
        },
    }
}

/// A decaying noise, as a room's response is, `frames` long.
fn response(frames: usize, seed: u64) -> Vec<f32> {
    let mut x = seed | 1;
    (0..frames)
        .map(|n| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let noise = (x >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0;
            noise * (-3.0 * n as f32 / frames as f32).exp()
        })
        .collect()
}

fn convolver(channels: Vec<Vec<f32>>, rate: f64) -> Convolver {
    let audio = Arc::new(SampleAudio::new(channels, rate, None, None));
    let reference = SampleReference {
        name: "room.wav".into(),
        ..SampleReference::default()
    };
    Convolver::with(audio, reference)
}

fn set(patch: &mut Document, module: ModuleId, name: &str, change: SettingChange) {
    let changed = patch.module(module).unwrap().with_setting(name, &change).unwrap();
    patch.replace(module, changed).unwrap();
}

/// A patch of an impulse, 1 at the sample a key is pressed, into the convolver, and it.
fn impulse_through(module: Convolver) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let later = patch.add(Delay {
        time: 0.0,
        longest: 0.01,
    });
    let difference = patch.add(Math {
        operator: MathOperator::Difference,
    });
    patch.set_voicing(note, Voicing::Global).unwrap();
    patch.connect(note.port(NoteSignals::GATE), difference.port(0)).unwrap();
    patch.connect(note.port(NoteSignals::GATE), later.port(Delay::AUDIO)).unwrap();
    patch.connect(later.port(0), difference.port(1)).unwrap();
    let effect = patch.add(module);
    let output = patch.output();
    patch.connect(difference.port(0), effect.port(Convolver::AUDIO)).unwrap();
    patch.connect(effect.port(0), output.port(0)).unwrap();
    (patch, effect)
}

#[test]
fn an_impulse_through_it_is_its_response_on_each_side_with_nothing_late() {
    // Long enough to reach every part of the convolution.
    let (l, r) = (response(9000, 3), response(9000, 5));
    let (mut patch, module) = impulse_through(convolver(vec![l.clone(), r.clone()], 48_000.0));
    set(&mut patch, module, "normalize", SettingChange::Switch(false));
    let heard = render(&patch, CONFIG, &[12_000], &[pressed(100)]);
    assert!(heard.left[..100].iter().all(|&s| s == 0.0));
    for n in 0..9000 {
        assert!((heard.left[100 + n] - l[n]).abs() < 1e-5, "left {n}");
        assert!((heard.right[100 + n] - r[n]).abs() < 1e-5, "right {n}");
    }
    assert!(heard.left[9100..].iter().all(|s| s.abs() < 1e-5));
}

#[test]
fn normalized_its_response_has_an_energy_of_one_and_gain_and_mix_are_as_said() {
    let (patch, module) = impulse_through(convolver(vec![response(5000, 7)], 44_100.0));
    let heard = render(&patch, CONFIG, &[8000], &[pressed(0)]);
    let energy = |s: &[f32]| s.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>();
    // Brought from 44.1 kHz and normalized: what the resampling's cutoff takes off is a little.
    assert!((energy(&heard.left) - 1.0).abs() < 0.02, "{}", energy(&heard.left));
    let mut louder = patch.clone();
    louder.set_rest(module.port(Convolver::GAIN), 6.0206).unwrap();
    let heard_louder = render(&louder, CONFIG, &[8000], &[pressed(0)]);
    assert!((energy(&heard_louder.left) / energy(&heard.left) - 4.0).abs() < 1e-3);
    // A mix of nothing is the impulse alone, to the bit.
    let mut dry = patch.clone();
    dry.set_rest(module.port(Convolver::MIX), 0.0).unwrap();
    let heard_dry = render(&dry, CONFIG, &[8000], &[pressed(0)]).left;
    assert_eq!(heard_dry[0], 1.0);
    assert!(heard_dry[1..].iter().all(|&s| s == 0.0));
}

#[test]
fn with_no_response_it_is_silent_and_the_same_whatever_the_blocks() {
    let (patch, _) = impulse_through(Convolver::empty());
    assert!(render(&patch, CONFIG, &[4000], &[pressed(0)]).left.iter().all(|&s| s == 0.0));
    // A saw through a long response, in blocks of every length.
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let effect = patch.add(convolver(vec![response(30_000, 9), response(30_000, 13)], 48_000.0));
    let output = patch.output();
    patch.connect(saw.port(0), effect.port(Convolver::AUDIO)).unwrap();
    patch.connect(effect.port(0), output.port(0)).unwrap();
    let played = [pressed(0)];
    let whole = render(&patch, CONFIG, &[48_000], &played);
    let cut = render(&patch, CONFIG, &[1, 7, 31, 32, 100, 1023, 1025, 45_781], &played);
    assert_eq!(whole.left, cut.left);
    assert_eq!(whole.right, cut.right);
}

#[test]
fn an_embedded_response_is_saved_and_loaded_whole() {
    let (mut patch, module) = impulse_through(convolver(vec![response(3000, 21)], 48_000.0));
    set(&mut patch, module, "embedded", SettingChange::Switch(true));
    let text = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&patch, None));
    let loaded = calmsynth_patchfile::load_finding(
        &calmsynth_patchfile::from_text(&text).unwrap(),
        calmsynth_patchfile::blank,
        &|_| None,
    )
    .unwrap();
    let played = [pressed(0)];
    assert_eq!(
        render(&patch, CONFIG, &[5000], &played).left,
        render(&loaded, CONFIG, &[5000], &played).left
    );
}

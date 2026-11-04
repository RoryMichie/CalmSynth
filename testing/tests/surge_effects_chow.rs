//! Surge XT's two effects by Jatin Chowdhury, Tape and CHOW (calmsynth_dsp::surge::effects::tape
//! and chow): each fed a saw at 440 Hz held from the start, as a patch plays it, the same whatever
//! the host's blocks with its inputs moved as it plays, finite, and heard.

#![allow(dead_code)]

use calmsynth_engine::modules::{Oscillator, SurgeChow, SurgeTape};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, ModuleSpec, Played, Voicing};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

fn pressed(at: usize) -> Event {
    Event { at, played: Played::Pressed { key: 69, velocity: 1.0 } }
}

fn moved(at: usize, module: ModuleId, input: usize, value: f32) -> Event {
    Event { at, played: Played::Rest { input: module.port(input), value } }
}

/// A global saw at 440 Hz into `effect`'s first input, into the output; the effect's id.
fn through(effect: impl ModuleSpec + 'static) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::hertz(440.0));
    patch.set_voicing(saw, Voicing::Global).unwrap();
    let module = patch.add(effect);
    let output = patch.output();
    patch.connect(saw.port(0), module.port(0)).unwrap();
    patch.connect(module.port(0), output.port(0)).unwrap();
    (patch, module)
}

fn rms(samples: &[f32]) -> f64 {
    (samples.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
}

/// The patch rendered whole and in odd blocks is the same to the bit, finite, and heard; its
/// left and right.
fn plays_alike(patch: &Document, played: &[Event]) -> (Vec<f32>, Vec<f32>) {
    let whole = render(patch, CONFIG, &[48_000], played);
    let cut = render(patch, CONFIG, &[1, 31, 32, 33, 500, 47_403], played);
    assert_eq!(whole.left, cut.left);
    assert_eq!(whole.right, cut.right);
    assert!(whole.left.iter().chain(&whole.right).all(|x| x.is_finite()));
    assert!(rms(&whole.left) > 1e-3, "{}", rms(&whole.left));
    (whole.left, whole.right)
}

#[test]
fn the_tape_is_the_same_whatever_the_blocks_with_every_section() {
    use calmsynth_dsp::surge::effects::tape::Controls;
    type T = SurgeTape;
    let tape =
        T { controls: Controls { depth: 0.5, amount: 0.5, variance: 0.3, ..Controls::default() }, ..T::default() };
    let (patch, module) = through(tape);
    plays_alike(
        &patch,
        &[
            pressed(0),
            moved(5_000, module, T::DRIVE, 0.4),
            moved(9_001, module, T::TONE, -0.5),
            moved(13_000, module, T::SPEED, 7.5),
            moved(20_000, module, T::GAP, 20.0),
            moved(30_000, module, T::MIX, 0.6),
        ],
    );
}

#[test]
fn chow_is_the_same_whatever_the_blocks() {
    type C = SurgeChow;
    let (patch, module) = through(C { flip: true, ..C::default() });
    plays_alike(
        &patch,
        &[
            pressed(0),
            moved(5_000, module, C::THRESHOLD, -40.0),
            moved(9_001, module, C::RATIO, 3.0),
            moved(20_000, module, C::MIX, 0.5),
        ],
    );
}

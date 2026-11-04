//! Surge XT's filter effects, the Resonator and the Combulator (calmsynth_dsp::surge::effects):
//! each fed a saw at 440 Hz held from the start, as a patch plays it, the same whatever the host's
//! blocks with its inputs moved as it plays, finite, and heard.

use calmsynth_engine::modules::{Oscillator, SurgeCombulator, SurgeResonator};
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
fn the_resonator_is_the_same_whatever_the_blocks_in_every_mode() {
    type R = SurgeResonator;
    for mode in 0..4 {
        let (patch, module) = through(R { mode, ..R::default() });
        plays_alike(
            &patch,
            &[
                pressed(0),
                moved(5_000, module, R::FREQUENCY, 220.0),
                moved(9_001, module, R::RESONANCE + 3, 0.95),
                moved(13_000, module, R::BAND_GAIN + 6, 1.0),
                moved(20_000, module, R::GAIN, -6.0),
                moved(30_000, module, R::MIX, 0.5),
            ],
        );
    }
}

#[test]
fn the_combulator_is_the_same_whatever_the_blocks_offset_and_absolute() {
    type C = SurgeCombulator;
    for (absolute, tone_on) in [([false, false], true), ([true, false], false), ([true, true], true)] {
        let others = [if absolute[0] { 300.0 } else { 0.25 }, if absolute[1] { 523.0 } else { -0.25 }];
        let (patch, module) = through(C { absolute, others, tone_on, noise: 0.3, ..C::default() });
        let (left, right) = plays_alike(
            &patch,
            &[
                pressed(0),
                moved(5_000, module, C::FREQUENCY, 110.0),
                moved(9_001, module, C::FEEDBACK, -0.9),
                moved(13_000, module, C::TONE, -0.5),
                moved(20_000, module, C::PAN, -1.0),
                moved(25_000, module, C::NOISE, 1.0),
                moved(30_000, module, C::MIX, 0.5),
            ],
        );
        // The second and third combs are panned apart, so the sides differ.
        assert_ne!(left, right);
    }
}

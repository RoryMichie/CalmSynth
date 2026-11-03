//! Rory's Specials: the worst interpolator's turns, its follower, and its smoothing.

use calmsynth_engine::modules::{Constant, WorstInterpolator};
use calmsynth_engine::{Document, EngineConfig};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

/// A worst interpolator taking steady a and b, its output the patch's.
fn worst(a: f32, b: f32, spec: WorstInterpolator) -> Vec<f32> {
    let mut patch = Document::new();
    let a = patch.add(Constant { value: a, ..Constant::default() });
    let b = patch.add(Constant { value: b, ..Constant::default() });
    let worst = patch.add(spec);
    let output = patch.output();
    patch.connect(a.port(0), worst.port(WorstInterpolator::A)).unwrap();
    patch.connect(b.port(0), worst.port(WorstInterpolator::B)).unwrap();
    patch.connect(worst.port(0), output.port(0)).unwrap();
    render(&patch, CONFIG, &[960], &[]).left
}

#[test]
fn the_worst_interpolator_turns_after_its_hold() {
    let out = worst(0.25, 1.0, WorstInterpolator { hold: 3.0, ..WorstInterpolator::default() });
    assert_eq!(&out[..8], [0.25, 0.25, 0.25, 1.0, 1.0, 1.0, 0.25, 0.25]);
}

#[test]
fn the_worst_interpolators_follower_takes_b_to_as_level() {
    // A silent a takes b to nothing at a follow of 1, to half at a follow of a half.
    let all = worst(0.0, 1.0, WorstInterpolator { follow: 1.0, ..WorstInterpolator::default() });
    assert!(all.iter().all(|&s| s == 0.0), "{all:?}");
    let half = worst(0.0, 1.0, WorstInterpolator { follow: 0.5, ..WorstInterpolator::default() });
    assert_eq!(&half[..4], [0.0, 0.5, 0.0, 0.5]);
    // A steady a at full, followed past its attack of 24 samples, leaves b nearly as it is.
    let full = worst(1.0, 0.5, WorstInterpolator { follow: 1.0, ..WorstInterpolator::default() });
    assert!((full[959] - 0.5).abs() < 1e-3, "{}", full[959]);
}

#[test]
fn the_worst_interpolators_smoothing_is_polyblep_a_sample_late() {
    let out = worst(0.0, 1.0, WorstInterpolator { hold: 4.0, smoothing: true, ..WorstInterpolator::default() });
    // Turns between samples 3 and 4 and 7 and 8, heard a sample late: an eighth of each step
    // before it and after.
    assert_eq!(&out[..11], [0.0, 0.0, 0.0, 0.0, 0.125, 0.875, 1.0, 1.0, 0.875, 0.125, 0.0]);
}

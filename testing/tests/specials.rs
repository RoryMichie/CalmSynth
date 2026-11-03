//! Rory's Specials: the sample interleaver's turns, its follower, and its smoothing, polyBLEP and fade.

use calmsynth_engine::modules::{Constant, InterleaverSmoothing, SampleInterleaver};
use calmsynth_engine::{Document, EngineConfig};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

/// A sample interleaver taking steady a and b, its output the patch's.
fn interleaved(a: f32, b: f32, spec: SampleInterleaver) -> Vec<f32> {
    let mut patch = Document::new();
    let a = patch.add(Constant { value: a, ..Constant::default() });
    let b = patch.add(Constant { value: b, ..Constant::default() });
    let interleaver = patch.add(spec);
    let output = patch.output();
    patch.connect(a.port(0), interleaver.port(SampleInterleaver::A)).unwrap();
    patch.connect(b.port(0), interleaver.port(SampleInterleaver::B)).unwrap();
    patch.connect(interleaver.port(0), output.port(0)).unwrap();
    render(&patch, CONFIG, &[960], &[]).left
}

#[test]
fn the_sample_interleaver_turns_after_its_hold() {
    let out = interleaved(0.25, 1.0, SampleInterleaver { hold: 3.0, ..SampleInterleaver::default() });
    assert_eq!(&out[..8], [0.25, 0.25, 0.25, 1.0, 1.0, 1.0, 0.25, 0.25]);
}

#[test]
fn the_sample_interleavers_follower_takes_b_to_as_level() {
    // A silent a takes b to nothing at a follow of 1, to half at a follow of a half.
    let all = interleaved(0.0, 1.0, SampleInterleaver { follow: 1.0, ..SampleInterleaver::default() });
    assert!(all.iter().all(|&s| s == 0.0), "{all:?}");
    let half = interleaved(0.0, 1.0, SampleInterleaver { follow: 0.5, ..SampleInterleaver::default() });
    assert_eq!(&half[..4], [0.0, 0.5, 0.0, 0.5]);
    // A steady a at full, followed past its attack of 24 samples, leaves b nearly as it is.
    let full = interleaved(1.0, 0.5, SampleInterleaver { follow: 1.0, ..SampleInterleaver::default() });
    assert!((full[959] - 0.5).abs() < 1e-3, "{}", full[959]);
}

#[test]
fn the_sample_interleavers_smoothing_is_polyblep_a_sample_late() {
    let out = interleaved(
        0.0,
        1.0,
        SampleInterleaver { hold: 4.0, smoothing: InterleaverSmoothing::PolyBlep, ..SampleInterleaver::default() },
    );
    // Turns between samples 3 and 4 and 7 and 8, heard a sample late: an eighth of each step
    // before it and after.
    assert_eq!(&out[..11], [0.0, 0.0, 0.0, 0.0, 0.125, 0.875, 1.0, 1.0, 0.875, 0.125, 0.0]);
}

#[test]
fn the_sample_interleavers_fade_is_a_raised_cosine_begun_at_the_turn() {
    let fade = |share: f32| SampleInterleaver {
        hold: 4.0,
        fade: share,
        smoothing: InterleaverSmoothing::Fade,
        ..SampleInterleaver::default()
    };
    // Half of a hold of 4 is 2 samples: a quarter of the way, a raised cosine's half, then b.
    let out = interleaved(0.0, 1.0, fade(0.5));
    assert_eq!(&out[..4], [0.0; 4]);
    assert!((out[4] - 0.5).abs() < 1e-6, "{out:?}");
    assert_eq!(&out[5..8], [1.0; 3]);
    assert!((out[8] - 0.5).abs() < 1e-6, "{out:?}");
    assert_eq!(&out[9..12], [0.0; 3]);
    // At 0 it is off's hard turn.
    let hard = SampleInterleaver { hold: 4.0, ..SampleInterleaver::default() };
    assert_eq!(interleaved(0.25, 1.0, fade(0.0)), interleaved(0.25, 1.0, hard));
    // At 1 the swing is a sine at rate / 8, between 0 and 1: (1 - cos(pi n / 4)) / 2 from the
    // first turn.
    let out = interleaved(0.0, 1.0, fade(1.0));
    for n in 0..16 {
        let sine = (1.0 - (std::f32::consts::PI * n as f32 / 4.0).cos()) / 2.0;
        assert!((out[3 + n] - sine).abs() < 1e-5, "{n}: {} against {sine}", out[3 + n]);
    }
    // The same sound on both sides passes unchanged.
    assert!(interleaved(0.7, 0.7, fade(0.6)).iter().all(|&s| (s - 0.7).abs() < 1e-6));
}

//! The shaper table: its first frame is the sound; a soft curve makes odd harmonics alone and a
//! bias even ones too; the DC filter takes out the offset; the overflow.

use calmsynth_engine::modules::{Oscillator, Overflow, Oversampling, Shape, ShaperTable};
use calmsynth_engine::{Document, EngineConfig, Event, Played};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

fn pressed(at: usize) -> Event {
    Event { at, played: Played::Pressed { key: 60, velocity: 1.0 } }
}

/// A sine at 1 kHz, at `level`, through `shaper`: what comes out, settled.
fn shaped(level: f32, shaper: ShaperTable) -> Vec<f32> {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(1000.0).shaped(Shape::Sine));
    let gain = patch.add(calmsynth_engine::modules::Gain { amplitude: level });
    let module = patch.add(shaper);
    let output = patch.output();
    patch.connect(sine.port(0), gain.port(0)).unwrap();
    patch.connect(gain.port(0), module.port(ShaperTable::AUDIO)).unwrap();
    patch.connect(module.port(0), output.port(0)).unwrap();
    render(&patch, CONFIG, &[48_000], &[pressed(0)]).left[24_000..].to_vec()
}

/// The amplitude of harmonic `h` of 1 kHz in 24000 samples at 48 kHz, 500 cycles exactly.
fn harmonic(samples: &[f32], h: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (n, &s) in samples.iter().enumerate() {
        let angle = std::f64::consts::TAU * 1000.0 * h * n as f64 / 48_000.0;
        re += f64::from(s) * angle.cos();
        im += f64::from(s) * angle.sin();
    }
    2.0 * (re * re + im * im).sqrt() / samples.len() as f64
}

fn mean(samples: &[f32]) -> f64 {
    samples.iter().map(|&s| f64::from(s)).sum::<f64>() / samples.len() as f64
}

/// A new shaper table changed by `set`; its curves are its own, made with its table.
fn with(set: impl FnOnce(&mut ShaperTable)) -> ShaperTable {
    let mut shaper = ShaperTable::default();
    set(&mut shaper);
    shaper
}

#[test]
fn the_first_frame_is_the_sound() {
    let out = shaped(0.5, ShaperTable::default());
    let first = harmonic(&out, 1.0);
    assert!((first - 0.5).abs() < 0.005, "{first}");
    for h in 2..6 {
        assert!(harmonic(&out, f64::from(h)) < 1e-4, "harmonic {h}");
    }
}

#[test]
fn a_soft_curve_makes_odd_harmonics_and_a_bias_even_ones() {
    let soft = || {
        with(|s| {
            s.position = 4.0 / 15.0;
            s.oversampling = Oversampling::Four;
        })
    };
    let out = shaped(0.8, soft());
    assert!(harmonic(&out, 3.0) > 0.01, "{}", harmonic(&out, 3.0));
    assert!(harmonic(&out, 2.0) < 1e-3, "{}", harmonic(&out, 2.0));
    let mut lopsided = soft();
    lopsided.bias = 0.3;
    let lopsided = shaped(0.8, lopsided);
    assert!(harmonic(&lopsided, 2.0) > 0.01, "{}", harmonic(&lopsided, 2.0));
    assert!(mean(&lopsided).abs() < 1e-3, "{}", mean(&lopsided));
    let mut offset = soft();
    (offset.bias, offset.dc_filter) = (0.3, false);
    let offset = shaped(0.8, offset);
    assert!(mean(&offset).abs() > 0.05, "{}", mean(&offset));
}

#[test]
fn past_the_ends_the_overflow_holds_or_folds() {
    // The clean line, driven to twice full scale: held, a clipped sine; mirrored, folded back.
    let line = |overflow| {
        with(|s| {
            s.drive = 6.02;
            s.overflow = overflow;
        })
    };
    let held = shaped(1.0, line(Overflow::Hold));
    let most = held.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(most < 1.05, "{most}");
    let mirrored = shaped(1.0, line(Overflow::Mirror));
    let first = |samples: &[f32]| harmonic(samples, 1.0);
    // A sine folded at 1 from twice full scale has less of its fundamental than one clipped.
    assert!(first(&mirrored) < first(&held), "{} {}", first(&mirrored), first(&held));
}

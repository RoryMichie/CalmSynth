//! Placing sound in the stereo field: the binaural pan's time and shadow between the ears and its
//! drift, and the imager's mono sum.

use calmsynth_engine::modules::{BinauralPan, Imager, Oscillator, Shape};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleSpec, Played};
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

/// A saw of middle C through `module` for `samples`, and the saw alone.
fn saw_through(module: impl ModuleSpec + 'static, samples: usize) -> ([Vec<f32>; 2], Vec<f32>) {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let effect = patch.add(module);
    let output = patch.output();
    patch.connect(saw.port(0), effect.port(0)).unwrap();
    patch.connect(effect.port(0), output.port(0)).unwrap();
    let through = render(&patch, CONFIG, &[samples], &[pressed(0)]);
    let mut plain = Document::new();
    let saw = plain.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = plain.output();
    plain.connect(saw.port(0), output.port(0)).unwrap();
    let alone = render(&plain, CONFIG, &[samples], &[pressed(0)]);
    ([through.left, through.right], alone.left)
}

/// The lag, from -most to most samples, at which `late` best matches `early`, over `range`.
fn lag(early: &[f32], late: &[f32], range: std::ops::Range<usize>, most: isize) -> isize {
    (-most..=most)
        .max_by(|&a, &b| {
            let score = |lag: isize| -> f64 {
                range
                    .clone()
                    .map(|n| f64::from(early[n]) * f64::from(late[(n as isize + lag) as usize]))
                    .sum()
            };
            score(a).total_cmp(&score(b))
        })
        .unwrap()
}

fn still() -> BinauralPan {
    BinauralPan {
        drift: 0.0,
        ..BinauralPan::default()
    }
}

#[test]
fn a_binaural_pan_in_front_and_still_is_the_same_both_sides() {
    let ([l, r], _) = saw_through(still(), 4800);
    assert_eq!(l, r);
    assert!(l.iter().any(|&s| s.abs() > 0.1));
}

#[test]
fn the_far_ear_hears_it_woodworths_time_later() {
    // At 90 degrees, (a / c)(pi / 2 + 1) = 0.656 ms, 31.5 samples.
    let ([l, r], _) = saw_through(
        BinauralPan {
            angle: 90.0,
            shadow: 0.0,
            ..still()
        },
        9600,
    );
    let by = lag(&r, &l, 4800..9000, 60);
    assert!(by == 31 || by == 32, "the left {by} samples late");
}

#[test]
fn the_far_ear_is_dull_and_the_near_ear_bright() {
    let ([l, r], _) = saw_through(
        BinauralPan {
            angle: 90.0,
            ..still()
        },
        9600,
    );
    let ([fl, fr], saw) = saw_through(
        BinauralPan {
            angle: 90.0,
            shadow: 0.0,
            ..still()
        },
        9600,
    );
    // The highs, by the power of the steps between samples.
    let steps = |x: &[f32]| x[4800..].windows(2).map(|w| f64::from(w[1] - w[0]).powi(2)).sum::<f64>();
    assert!(steps(&l) < 0.3 * steps(&fl), "far {} against {}", steps(&l), steps(&fl));
    assert!(steps(&r) > 1.5 * steps(&fr), "near {} against {}", steps(&r), steps(&fr));
    // With no shadow, each ear is the saw, only late.
    assert!((steps(&fr) / steps(&saw) - 1.0).abs() < 0.02);
}

#[test]
fn drift_wanders_the_time_between_the_ears_within_its_depth() {
    // Each ear wanders by up to 0.5 ms, 24 samples, so they part by no more.
    let ([l, r], _) = saw_through(
        BinauralPan {
            drift: 0.5,
            drift_rate: 2.0,
            shadow: 0.0,
            ..BinauralPan::default()
        },
        96_000,
    );
    let lags: Vec<isize> = (1..19).map(|w| lag(&r, &l, w * 4800..w * 4800 + 2400, 40)).collect();
    assert!(lags.iter().all(|lag| lag.abs() <= 25), "{lags:?}");
    assert!(lags.iter().any(|&lag| lag != lags[0]), "{lags:?}");
}

/// Power in dB of `x` after the first tenth of a second.
fn power(x: impl Iterator<Item = f64>) -> f64 {
    let (sum, n) = x.skip(4800).fold((0.0, 0), |(s, n), v| (s + v * v, n + 1));
    10.0 * (sum / n as f64).log10()
}

#[test]
fn an_imager_s_mono_sum_is_as_loud_as_the_sound() {
    // A steady saw turned by allpasses keeps its power, so its mono sum is as loud as it was,
    // while the sides are wider.
    let ([l, r], saw) = saw_through(Imager::default(), 48_000);
    let mono = power(l.iter().zip(&r).map(|(a, b)| f64::from(0.5 * (a + b))));
    let alone = power(saw.iter().map(|&s| f64::from(s)));
    assert!((mono - alone).abs() < 0.05, "mono {mono} dB, the saw {alone} dB");
    let side = power(l.iter().zip(&r).map(|(a, b)| f64::from(0.5 * (a - b))));
    assert!(side > alone - 10.0, "side {side} dB against {alone}");
}

#[test]
fn an_imager_of_no_width_leaves_a_mono_sound_mono() {
    let ([l, r], _) = saw_through(
        Imager {
            width: 0.0,
            ..Imager::default()
        },
        4800,
    );
    assert_eq!(l, r);
}

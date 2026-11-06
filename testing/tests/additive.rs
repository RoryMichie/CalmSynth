//! Additive synthesis (docs/engine/partials.md): partials streamed between modules and rendered
//! once. The harmonics rendered are the wave their series says, without aliasing; a patch of them
//! is the same bits in any blocks and as the reference; partials join only partials, from one
//! connection; and the voices of partials going into a module with one voice are the newest
//! voice's, never their sum.

use calmsynth_engine::modules::{Gain, HarmonicShape, Harmonics, Render};
use calmsynth_engine::{Document, EditError, EngineConfig, Event, Played, Voicing};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;
use calmsynth_testing::reference::render_one_sample_at_a_time;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);
const RATE: f64 = 48_000.0;

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

fn hertz_of(key: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0)
}

/// Harmonics into a render into the output.
fn chain(harmonics: Harmonics, render: Render) -> Document {
    let mut patch = Document::new();
    let source = patch.add(harmonics);
    let renderer = patch.add(render);
    let output = patch.output();
    patch.connect(source.port(0), renderer.port(Render::PARTIALS)).unwrap();
    patch.connect(renderer.port(0), output.port(0)).unwrap();
    patch
}

/// The level of a sine at `hertz` in a run, by correlating with a sine and a cosine there under
/// a Hann window, so that a sine nearby leaks next to nothing into it.
fn level(samples: &[f32], hertz: f64) -> f64 {
    let (mut re, mut im, mut weight) = (0.0, 0.0, 0.0);
    let length = samples.len() as f64;
    for (k, &x) in samples.iter().enumerate() {
        let window = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / length).cos();
        let angle = std::f64::consts::TAU * hertz * k as f64 / RATE;
        re += window * f64::from(x) * angle.cos();
        im += window * f64::from(x) * angle.sin();
        weight += window;
    }
    2.0 * (re * re + im * im).sqrt() / weight
}

#[test]
fn the_saw_rendered_is_its_series_below_the_ceiling() {
    let key = 48;
    let patch = chain(Harmonics::default(), Render::default());
    let heard = render(&patch, CONFIG, &[4800], &[pressed(0, key)]);
    let f = hertz_of(key);
    // Every partial has come in by the end of the second frame; from there it is the series, each
    // partial where it would be had it sounded from the note's start, the even ones turned over.
    let mut worst = 0.0f64;
    for t in 128..4800 {
        let mut expected = 0.0;
        for n in 1..=256 {
            let hertz = n as f64 * f;
            if hertz >= 20_000.0 {
                break;
            }
            let turned = if n % 2 == 0 { 0.5 } else { 0.0 };
            let phase = hertz * (t + 1) as f64 / RATE + turned;
            expected += 2.0 / std::f64::consts::PI / n as f64 * (std::f64::consts::TAU * phase).sin();
        }
        worst = worst.max((f64::from(heard.left[t]) - expected).abs());
    }
    assert!(worst < 2e-3, "out by {worst}");
}

#[test]
fn nothing_sounds_above_half_the_rate_however_high_it_plays() {
    // A saw at 5.3 kHz, its fourth harmonic past 20 kHz and its fifth past half the rate, with
    // the ceiling opened up to it: only the first four are heard.
    let key = 112;
    let patch = chain(Harmonics::default(), Render { ceiling: 24_000.0 });
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, key)]);
    let f = hertz_of(key);
    let tail = &heard.left[4800..];
    for n in 1..=4 {
        let expected = 2.0 / std::f64::consts::PI / n as f64;
        assert!((level(tail, n as f64 * f) - expected).abs() < 2e-3, "harmonic {n}");
    }
    // What would have been the fifth harmonic, folded down below half the rate.
    let folded = RATE - 5.0 * f;
    assert!(level(tail, folded) < 1e-4);
}

#[test]
fn the_ceiling_leaves_out_what_is_above_it() {
    let key = 57; // 220 Hz
    let patch = chain(Harmonics { shape: HarmonicShape::Square, partials: 64 }, Render { ceiling: 1000.0 });
    let heard = render(&patch, CONFIG, &[24_000], &[pressed(0, key)]);
    let tail = &heard.left[4800..];
    assert!((level(tail, 660.0) - 4.0 / std::f64::consts::PI / 3.0).abs() < 2e-3);
    assert!(level(tail, 1100.0) < 1e-4);
}

#[test]
fn each_shape_peaks_where_its_wave_does() {
    // Rendered with every harmonic below 20 kHz, each wave's peak is near its classic one: the
    // series' overshoot at a jump (Gibbs) leaves the saw and square about 9 percent over.
    for (shape, low, high) in [
        (HarmonicShape::Sine, 0.99, 1.01),
        (HarmonicShape::Saw, 1.0, 1.2),
        (HarmonicShape::Square, 1.0, 1.2),
        (HarmonicShape::Triangle, 0.98, 1.02),
        (HarmonicShape::Pulse, 0.5, 1.2),
    ] {
        let patch = chain(Harmonics { shape, partials: 1024 }, Render::default());
        let heard = render(&patch, CONFIG, &[9600], &[pressed(0, 45)]);
        let peak = heard.left[4800..].iter().fold(0.0f32, |p, s| p.max(s.abs()));
        assert!((low..high).contains(&peak), "{shape:?} peaks at {peak}");
    }
}

#[test]
fn a_chain_of_partials_is_the_same_in_any_blocks_and_as_the_reference() {
    let patch = chain(Harmonics { shape: HarmonicShape::Pulse, partials: 300 }, Render { ceiling: 9000.0 });
    let played = [pressed(0, 40), pressed(700, 52), Event { at: 2500, played: Played::Released { key: 40 } }];
    let whole = render(&patch, CONFIG, &[6000], &played);
    for blocks in [&[1usize; 6000][..], &[7, 64, 1000, 4929], &[33; 182]] {
        let blocks: Vec<usize> = blocks.to_vec();
        let total: usize = blocks.iter().sum();
        let cut = render(&patch, CONFIG, &blocks, &played);
        assert_same_bits(&whole.left[..total.min(6000)], &cut.left[..total.min(6000)]);
    }
    let [left, _] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
    assert_same_bits(&whole.left, &left);
}

#[test]
fn partials_join_only_partials_and_from_one_connection() {
    let mut patch = Document::new();
    let source = patch.add(Harmonics::default());
    let other = patch.add(Harmonics::default());
    let renderer = patch.add(Render::default());
    let gain = patch.add(Gain { amplitude: 1.0 });
    let output = patch.output();
    assert_eq!(patch.connect(source.port(0), gain.port(Gain::AUDIO)).unwrap_err(), EditError::Partials);
    assert_eq!(patch.connect(source.port(0), output.port(0)).unwrap_err(), EditError::Partials);
    assert_eq!(patch.connect(gain.port(0), renderer.port(Render::PARTIALS)).unwrap_err(), EditError::Partials);
    patch.connect(source.port(0), renderer.port(Render::PARTIALS)).unwrap();
    assert_eq!(patch.connect(other.port(0), renderer.port(Render::PARTIALS)).unwrap_err(), EditError::PartialsTaken);
    // The render has partials in and sound out: there is nothing to join past it.
    assert_eq!(patch.set_bypassed(renderer, true).unwrap_err(), EditError::CannotBypass);
}

#[test]
fn partials_into_one_voice_are_the_newest_voice_s_never_their_sum() {
    let mut patch = chain(Harmonics { shape: HarmonicShape::Sine, partials: 1 }, Render::default());
    let renderer = patch.modules().find(|(_, spec)| spec.name() == "additive/render").unwrap().0;
    patch.set_voicing(renderer, Voicing::Global).unwrap();
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57), pressed(24_000, 64)]);
    // Before the second key, the first's sine alone at its level; after, the second's alone.
    let (first, second) = (&heard.left[4800..24_000], &heard.left[28_800..]);
    assert!((level(first, hertz_of(57)) - 1.0).abs() < 2e-3);
    assert!((level(second, hertz_of(64)) - 1.0).abs() < 2e-3);
    assert!(level(second, hertz_of(57)) < 1e-3);
}

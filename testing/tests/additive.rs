//! Additive synthesis (docs/engine/partials.md): partials streamed between modules and rendered
//! once. The harmonics rendered are the wave their series says, without aliasing; a patch of them
//! is the same bits in any blocks and as the reference; partials join only partials, two or more
//! into one input merged; and the voices of partials going into a module with one voice are the newest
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
fn a_render_holds_as_many_partials_as_it_is_set_to() {
    // A saw of 2000 harmonics on the lowest key, 8.2 Hz, so all of them sound below the ceiling:
    // harmonic 1500 is heard where the render holds 4096 and not where it holds the 1024 it holds
    // unless set.
    let key = 0;
    let f = hertz_of(key);
    let at = |partials| {
        let patch = chain(Harmonics::of(HarmonicShape::Saw, 2000), Render { partials, ..Render::default() });
        let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, key)]);
        level(&heard.left[..], 1500.0 * f)
    };
    let expected = 2.0 / std::f64::consts::PI / 1500.0;
    let (many, few) = (at(4096), at(1024));
    assert!((many - expected).abs() < 0.1 * expected, "{many} where {expected} was expected");
    assert!(few < 0.02 * expected, "{few} where nothing was expected");
}

#[test]
fn nothing_sounds_above_half_the_rate_however_high_it_plays() {
    // A saw at 5.3 kHz, its fourth harmonic past 20 kHz and its fifth past half the rate, with
    // the ceiling opened up to it: only the first four are heard.
    let key = 112;
    let patch = chain(Harmonics::default(), Render { ceiling: 24_000.0, ..Render::default() });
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
    let patch = chain(Harmonics::of(HarmonicShape::Square, 64), Render { ceiling: 1000.0, ..Render::default() });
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
        let patch = chain(Harmonics::of(shape, 1024), Render::default());
        let heard = render(&patch, CONFIG, &[9600], &[pressed(0, 45)]);
        let peak = heard.left[4800..].iter().fold(0.0f32, |p, s| p.max(s.abs()));
        assert!((low..high).contains(&peak), "{shape:?} peaks at {peak}");
    }
}

#[test]
fn a_chain_of_partials_is_the_same_in_any_blocks_and_as_the_reference() {
    let patch = chain(Harmonics::of(HarmonicShape::Pulse, 300), Render { ceiling: 9000.0, ..Render::default() });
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
fn partials_join_only_partials_and_an_input_takes_more_than_one() {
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
    patch.connect(other.port(0), renderer.port(Render::PARTIALS)).unwrap();
    // The render has partials in and sound out: there is nothing to join past it.
    assert_eq!(patch.set_bypassed(renderer, true).unwrap_err(), EditError::CannotBypass);
}

#[test]
fn a_chain_is_per_voice_where_any_member_is() {
    // The render set to all voices, after harmonics per voice: the chain plays every voice, so
    // both keys sound.
    let mut patch = chain(Harmonics::of(HarmonicShape::Sine, 1), Render::default());
    let renderer = patch.modules().find(|(_, spec)| spec.name() == "render").unwrap().0;
    patch.set_voicing(renderer, Voicing::Global).unwrap();
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57), pressed(24_000, 64)]);
    let both = &heard.left[28_800..];
    assert!((level(both, hertz_of(57)) - 1.0).abs() < 2e-3);
    assert!((level(both, hertz_of(64)) - 1.0).abs() < 2e-3);
}

/// A member told to play for all voices in a chain per voice, a spectral echo after harmonics,
/// leaves the render after it per voice too, so its sound goes through the voice sum's amplitude
/// as every voice's does. Until 10 November 2026 the render was settled for all voices by the
/// echo before it and its sound added once past the sum, 12 dB louder at an amplitude of 0.25
/// (Rory: "everything is just louder").
#[test]
fn a_chain_with_a_member_for_all_voices_goes_through_the_sums_amplitude() {
    use calmsynth_engine::modules::{SpectralDelay, SummedVoices};
    let mut patch = Document::new();
    let source = patch.add(Harmonics::of(HarmonicShape::Sine, 1));
    let echo = patch.add(SpectralDelay::default());
    patch.set_voicing(echo, Voicing::Global).unwrap();
    let renderer = patch.add(Render::default());
    let sum = patch.add(SummedVoices { amplitude: 0.25 });
    let output = patch.output();
    patch.connect(source.port(0), echo.port(0)).unwrap();
    patch.connect(echo.port(0), renderer.port(Render::PARTIALS)).unwrap();
    patch.connect(renderer.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    assert!(patch.per_voice().contains(&renderer));
    // Mix 0 is the dry list alone, so the sine is the harmonic as it came, at the sum's 0.25.
    patch.set_rest(echo.port(SpectralDelay::MIX), 0.0).unwrap();
    let heard = render(&patch, CONFIG, &[24_000], &[pressed(0, 57)]);
    assert!((level(&heard.left[4_800..], hertz_of(57)) - 0.25).abs() < 2e-3);
}

// Shapers: each heard through a source and the render.

use calmsynth_engine::modules::{
    Choose, ChooseMode, Envelopes, Level, NotchSpacing, Notches, NotchesShape, Numbers, PartialFilter, Placing, Spread,
    SpreadShape, Stretch, Tilt,
};
use calmsynth_engine::{ModuleId, ModuleSpec};
use std::sync::Arc;

/// Harmonics, then each module in turn, then a render into the output; the modules' ids.
fn through(harmonics: Harmonics, between: Vec<Arc<dyn ModuleSpec>>) -> (Document, Vec<ModuleId>) {
    let mut patch = Document::new();
    let mut last = patch.add(harmonics);
    let mut ids = Vec::new();
    for (at, spec) in between.into_iter().enumerate() {
        let id = patch.add_named(spec, format!("shaper{at}"));
        patch.connect(last.port(0), id.port(0)).unwrap();
        ids.push(id);
        last = id;
    }
    let renderer = patch.add(Render::default());
    let output = patch.output();
    patch.connect(last.port(0), renderer.port(Render::PARTIALS)).unwrap();
    patch.connect(renderer.port(0), output.port(0)).unwrap();
    (patch, ids)
}

/// A saw of `partials` at A 220 through the modules, its levels at each harmonic up to 8 after
/// half a second, left and right.
fn harmonic_levels(partials: usize, between: Vec<Arc<dyn ModuleSpec>>, rests: &[(usize, usize, f32)]) -> [Vec<f64>; 2] {
    let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Saw, partials), between);
    for &(module, port, rest) in rests {
        patch.set_rest(ids[module].port(port), rest).unwrap();
    }
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
    let at = |side: &[f32]| (1..=8).map(|n| level(&side[24_000..], 220.0 * n as f64)).collect();
    [at(&heard.left), at(&heard.right)]
}

fn saw(n: usize) -> f64 {
    2.0 / std::f64::consts::PI / n as f64
}

fn by_number(text: &str) -> Choose {
    Choose { mode: ChooseMode::ByNumber, numbers: Numbers::parse(text).unwrap(), invert: false }
}

#[test]
fn a_level_by_number_turns_only_the_partials_listed() {
    let level = Level::default().choosing(by_number("2, 4-5"));
    // Port 1 is the amplitude.
    let [left, _] = harmonic_levels(8, vec![Arc::new(level)], &[(0, 1, 0.0)]);
    for n in 1..=8 {
        let expected = if [2, 4, 5].contains(&n) { 0.0 } else { saw(n) };
        assert!((left[n - 1] - expected).abs() < 2e-3, "harmonic {n}: {}", left[n - 1]);
    }
}

#[test]
fn choosing_by_frequency_fades_across_its_edges() {
    // Every partial from 600 Hz up silenced, with an edge of 1 octave centred at 600: the third
    // harmonic, 660 Hz, a seventh of an octave above, mostly silenced; the second, 440 Hz,
    // nearly half an octave below, hardly at all; the first and fourth not and wholly.
    let choose = Choose { mode: ChooseMode::ByFrequency, ..Choose::default() };
    let level = Level::default().choosing(choose);
    // Ports: partials, amplitude, dB, from, to, edge.
    let [left, _] = harmonic_levels(8, vec![Arc::new(level)], &[(0, 1, 0.0), (0, 3, 600.0), (0, 5, 1.0)]);
    let share = |n: usize| left[n - 1] / saw(n);
    assert!((share(1) - 1.0).abs() < 2e-3);
    assert!(share(2) > 0.9 && share(2) < 1.0, "{}", share(2));
    assert!(share(3) > 0.0 && share(3) < 0.4, "{}", share(3));
    assert!(share(4) < 2e-3);
}

#[test]
fn a_low_pass_is_3_db_down_at_its_cutoff() {
    // Ports: partials, cutoff, resonance, gain.
    let [left, _] = harmonic_levels(8, vec![Arc::new(PartialFilter::default())], &[(0, 1, 660.0)]);
    let share = |n: usize| left[n - 1] / saw(n);
    assert!((share(3) - std::f64::consts::FRAC_1_SQRT_2).abs() < 2e-3);
    // Two octaves above, 24 dB down.
    let down = 20.0 * (share(12.min(8)) / 1.0).log10();
    assert!(down < -12.0, "{down}");
}

#[test]
fn a_tilt_slopes_the_levels_by_octaves_and_turns_odd_from_even() {
    // -6 dB an octave about 220 Hz, and the even partials at -60 dB.
    let [left, _] = harmonic_levels(8, vec![Arc::new(Tilt::default())], &[(0, 1, -6.0), (0, 2, 220.0), (0, 4, -60.0)]);
    let db = |n: usize| 20.0 * (left[n - 1] / saw(n)).log10();
    assert!(db(1).abs() < 0.02);
    assert!((db(4) + 72.0).abs() < 1.0, "{}", db(4));
    let expected = -6.0 * (3.0f64).log2();
    assert!((db(3) - expected).abs() < 0.05, "{} against {expected}", db(3));
}

#[test]
fn a_stiff_string_s_partials_sharpen_as_they_rise() {
    let b = 0.001f32;
    let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Saw, 8), vec![Arc::new(Stretch::default())]);
    patch.set_rest(ids[0].port(1), b).unwrap();
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
    let tail = &heard.left[24_000..];
    for n in [1usize, 4, 8] {
        let moved = 220.0 * n as f64 * (1.0 + f64::from(b) * (n * n) as f64).sqrt();
        assert!((level(tail, moved) - saw(n)).abs() < 3e-3, "partial {n} at {moved}");
    }
}

#[test]
fn notches_cut_where_the_comb_has_them() {
    // Hertz apart, every 440 Hz: at position 0, as a flanger's, at 220, 660, and on, the odd
    // harmonics of 220, the even between them, and no fade.
    let notches = Notches::new(NotchesShape { spacing: NotchSpacing::Hertz });
    // Ports: partials, spacing, position, rate, depth, sharpness, lowest, highest, fade.
    let [left, _] =
        harmonic_levels(8, vec![Arc::new(notches)], &[(0, 1, 440.0), (0, 6, 20.0), (0, 7, 20_000.0), (0, 8, 0.0)]);
    let share = |n: usize| left[n - 1] / saw(n);
    for n in [1, 3, 5] {
        assert!(share(n) < 0.01, "harmonic {n}: {}", share(n));
    }
    for n in [2, 4] {
        assert!(share(n) > 0.9, "harmonic {n}: {}", share(n));
    }
}

#[test]
fn envelopes_let_the_high_partials_die_first() {
    let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Saw, 8), vec![Arc::new(Envelopes::default())]);
    // Ports: partials, attack, decay, sustain, release, pivot, ratio. A decay of 1 s at 220 Hz,
    // halving each octave up.
    for (port, rest) in [(2, 1.0), (5, 220.0), (6, 0.5)] {
        patch.set_rest(ids[0].port(port), rest).unwrap();
    }
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
    // Half a second in, around 0.5 s: the fundamental 30 dB down, the fourth harmonic (two
    // octaves up, its decay a quarter second) 120 dB down.
    let piece = &heard.left[22_800..25_200];
    let db = |n: usize| 20.0 * (level(piece, 220.0 * n as f64) / saw(n)).log10();
    assert!((db(1) + 30.0).abs() < 1.5, "{}", db(1));
    assert!(db(4) < -80.0, "{}", db(4));
}

#[test]
fn spread_alternate_puts_odd_partials_left_and_even_right() {
    let spread = Spread::new(SpreadShape { placing: Placing::Alternate });
    let [left, right] = harmonic_levels(8, vec![Arc::new(spread)], &[]);
    for n in 1..=8 {
        let (heard, unheard) = if n % 2 == 1 { (&left, &right) } else { (&right, &left) };
        assert!((heard[n - 1] - saw(n)).abs() < 2e-3);
        assert!(unheard[n - 1] < 1e-4);
    }
}

#[test]
fn every_shaper_in_a_chain_is_the_same_in_any_blocks_and_as_the_reference() {
    let spread = Spread::new(SpreadShape { placing: Placing::Rotate });
    let notches = Notches::default();
    let between: Vec<Arc<dyn ModuleSpec>> = vec![
        Arc::new(Level::default().choosing(by_number("odd"))),
        Arc::new(Tilt::default()),
        Arc::new(PartialFilter::default()),
        Arc::new(Stretch::default()),
        Arc::new(notches),
        Arc::new(Envelopes::default()),
        Arc::new(spread),
    ];
    let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Saw, 200), between);
    // Something moving in each: the notches rising, the stretch stiff.
    patch.set_rest(ids[4].port(3), 0.7).unwrap();
    patch.set_rest(ids[3].port(1), 0.0005).unwrap();
    let played = [pressed(0, 45), pressed(900, 57), Event { at: 3000, played: Played::Released { key: 45 } }];
    let whole = render(&patch, CONFIG, &[6000], &played);
    for blocks in [vec![1usize; 6000], vec![7, 64, 1000, 4929], vec![33; 181]] {
        let total: usize = blocks.iter().sum();
        let cut = render(&patch, CONFIG, &blocks, &played);
        assert_same_bits(&whole.left[..total], &cut.left[..total]);
        assert_same_bits(&whole.right[..total], &cut.right[..total]);
    }
    let [left, right] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
    assert_same_bits(&whole.left, &left);
    assert_same_bits(&whole.right, &right);
}

#[test]
fn envelopes_hold_the_voice_through_the_release_and_then_let_it_go() {
    let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), vec![Arc::new(Envelopes::default())]);
    // A sustain of 1, a release of 0.6 s at 220 Hz, and a ratio of 1.
    for (port, rest) in [(3, 1.0), (4, 0.6), (5, 220.0), (6, 1.0)] {
        patch.set_rest(ids[0].port(port), rest).unwrap();
    }
    let released = 12_000;
    let heard = render(
        &patch,
        CONFIG,
        &[96_000],
        &[pressed(0, 57), Event { at: released, played: Played::Released { key: 57 } }],
    );
    // 0.3 s after the key, half the release: 30 dB down, still sounding.
    let at = released + 14_400;
    let db = 20.0 * level(&heard.left[at - 1200..at + 1200], 220.0).log10();
    assert!((db + 30.0).abs() < 1.5, "{db}");
    // A second after it, 100 dB down and more, the voice gone: silence to the bit.
    assert!(heard.left[released + 60_000..].iter().all(|&s| s == 0.0));
}

// Two lists made one.

use calmsynth_engine::modules::{PartialMix, PartialMorph};

/// A saw into the first input of `two` and a square into its second, both of 8 partials at A
/// 220, through a render; the patch and the two-input module's id.
fn two_lists(two: Arc<dyn ModuleSpec>) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let a = patch.add(Harmonics::of(HarmonicShape::Saw, 8));
    let b = patch.add(Harmonics::of(HarmonicShape::Square, 8));
    let both = patch.add_named(two, "two".into());
    let renderer = patch.add(Render::default());
    let output = patch.output();
    patch.connect(a.port(0), both.port(0)).unwrap();
    patch.connect(b.port(0), both.port(1)).unwrap();
    patch.connect(both.port(0), renderer.port(Render::PARTIALS)).unwrap();
    patch.connect(renderer.port(0), output.port(0)).unwrap();
    (patch, both)
}

fn square(n: usize) -> f64 {
    if n % 2 == 1 { 4.0 / std::f64::consts::PI / n as f64 } else { 0.0 }
}

#[test]
fn a_mix_keeps_every_partial_of_both() {
    let (patch, _) = two_lists(Arc::new(PartialMix));
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
    // The two sines at each harmonic start in phase, so they add.
    for n in 1..=8 {
        let expected = saw(n) + square(n);
        assert!((level(&heard.left[24_000..], 220.0 * n as f64) - expected).abs() < 3e-3, "harmonic {n}");
    }
}

#[test]
fn a_morph_chosen_by_frequency_is_the_second_list_only_there() {
    let morph = PartialMorph { choose: Choose { mode: ChooseMode::ByFrequency, ..Choose::default() } };
    let (mut patch, id) = two_lists(Arc::new(morph));
    // Ports: a, b, morph, from, to, edge. All the way, from 400 to 1000 Hz, hard edges.
    for (port, rest) in [(2, 1.0), (3, 400.0), (4, 1000.0), (5, 0.0)] {
        patch.set_rest(id.port(port), rest).unwrap();
    }
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
    for n in 1..=8 {
        let hertz = 220.0 * n as f64;
        let expected = if (400.0..1000.0).contains(&hertz) { square(n) } else { saw(n) };
        assert!((level(&heard.left[24_000..], hertz) - expected).abs() < 3e-3, "harmonic {n}");
    }
}

#[test]
fn a_morph_halfway_moves_frequency_evenly_in_pitch() {
    // The same saw twice, the second stretched an octave higher through power 2 on partial 2
    // alone, would be roundabout; a morph of a saw at 220 into one at 880 halfway is at 440.
    let mut patch = Document::new();
    let a = patch.add(Harmonics::of(HarmonicShape::Sine, 1));
    let b = patch.add(Harmonics::of(HarmonicShape::Sine, 1));
    let morph = patch.add(PartialMorph::default());
    let renderer = patch.add(Render::default());
    let output = patch.output();
    patch.set_rest(b.port(Harmonics::PITCH), 24.0).unwrap();
    patch.connect(a.port(0), morph.port(0)).unwrap();
    patch.connect(b.port(0), morph.port(1)).unwrap();
    patch.connect(morph.port(0), renderer.port(Render::PARTIALS)).unwrap();
    patch.connect(renderer.port(0), output.port(0)).unwrap();
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
    assert!((level(&heard.left[24_000..], 440.0) - 1.0).abs() < 3e-3);
}

/// A saw and a square, both of 8 partials at A 220, into one input: the render's, or a level's
/// before it; the patch.
fn merged(through_a_level: bool) -> Document {
    let mut patch = Document::new();
    let a = patch.add(Harmonics::of(HarmonicShape::Saw, 8));
    let b = patch.add(Harmonics::of(HarmonicShape::Square, 8));
    let renderer = patch.add(Render::default());
    let output = patch.output();
    let into = if through_a_level {
        let level = patch.add(Level::default());
        patch.connect(level.port(0), renderer.port(Render::PARTIALS)).unwrap();
        level.port(0)
    } else {
        renderer.port(Render::PARTIALS)
    };
    patch.connect(a.port(0), into).unwrap();
    patch.connect(b.port(0), into).unwrap();
    patch.connect(renderer.port(0), output.port(0)).unwrap();
    patch
}

#[test]
fn two_sources_into_one_input_are_both() {
    for through_a_level in [false, true] {
        let heard = render(&merged(through_a_level), CONFIG, &[48_000], &[pressed(0, 57)]);
        for n in 1..=8 {
            let expected = saw(n) + square(n);
            let got = level(&heard.left[24_000..], 220.0 * n as f64);
            assert!((got - expected).abs() < 3e-3, "harmonic {n}, through a level {through_a_level}: {got}");
        }
    }
}

#[test]
fn two_sources_into_one_input_are_the_same_in_any_blocks_and_as_the_reference() {
    let patch = merged(true);
    let played = [pressed(0, 45), pressed(900, 57), Event { at: 3000, played: Played::Released { key: 45 } }];
    let whole = render(&patch, CONFIG, &[6000], &played);
    for blocks in [vec![1usize; 6000], vec![7, 64, 1000, 4929], vec![33; 181]] {
        let total: usize = blocks.iter().sum();
        let cut = render(&patch, CONFIG, &blocks, &played);
        assert_same_bits(&whole.left[..total], &cut.left[..total]);
    }
    let [left, _] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
    assert_same_bits(&whole.left, &left);
}

#[test]
fn two_lists_are_the_same_in_any_blocks_and_as_the_reference() {
    for two in [Arc::new(PartialMix) as Arc<dyn ModuleSpec>, Arc::new(PartialMorph::default())] {
        let (patch, _) = two_lists(two);
        let played = [pressed(0, 45), pressed(900, 57), Event { at: 3000, played: Played::Released { key: 45 } }];
        let whole = render(&patch, CONFIG, &[6000], &played);
        for blocks in [vec![1usize; 6000], vec![7, 64, 1000, 4929], vec![33; 181]] {
            let total: usize = blocks.iter().sum();
            let cut = render(&patch, CONFIG, &blocks, &played);
            assert_same_bits(&whole.left[..total], &cut.left[..total]);
        }
        let [left, _] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
        assert_same_bits(&whole.left, &left);
    }
}

// Modulation by a sine, as sidebands.

use calmsynth_engine::modules::{SidebandModulation, Sidebands};

/// A sine at A 220 through the sidebands module, rendered: the patch with its rests set.
fn modulated(sidebands: Sidebands, ratio: f32, index: f32) -> Vec<f32> {
    let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), vec![Arc::new(sidebands)]);
    patch.set_rest(ids[0].port(Sidebands::RATIO), ratio).unwrap();
    patch.set_rest(ids[0].port(Sidebands::INDEX), index).unwrap();
    render(&patch, CONFIG, &[9600], &[pressed(0, 57)]).left
}

/// How far a rendering is from a wave worked out sample by sample, from the third frame, when
/// every sideband has come in.
fn worst(heard: &[f32], wave: impl Fn(f64, f64) -> f64, ratio: f64) -> f64 {
    let f = hertz_of(57);
    (192..heard.len())
        .map(|t| {
            // The carrier and the modulator where they are at sample t, both from 0 at the note.
            let time = (t + 1) as f64 / RATE;
            let (c, m) = (std::f64::consts::TAU * f * time, std::f64::consts::TAU * ratio * f * time);
            (f64::from(heard[t]) - wave(c, m)).abs()
        })
        .fold(0.0, f64::max)
}

#[test]
fn fm_rendered_is_fm_worked_out_on_the_wave() {
    // Harmonic, its low sidebands folded below 0 Hz, and not harmonic.
    for (ratio, index) in [(1.0f32, 2.0f32), (2.5, 1.5), (0.5, 3.0)] {
        let heard = modulated(Sidebands { sidebands: 8, ..Sidebands::default() }, ratio, index);
        let out = worst(&heard, |c, m| (c + f64::from(index) * m.sin()).sin(), f64::from(ratio));
        assert!(out < 2e-3, "ratio {ratio}, index {index}: out by {out}");
    }
}

#[test]
fn am_and_ring_rendered_are_the_wave_times_the_modulator() {
    let am = Sidebands { modulation: SidebandModulation::Amplitude, ..Sidebands::default() };
    let heard = modulated(am, 0.25, 0.8);
    assert!(worst(&heard, |c, m| c.sin() * (1.0 + 0.8 * m.cos()), 0.25) < 2e-3);
    let ring = Sidebands { modulation: SidebandModulation::Ring, ..Sidebands::default() };
    let heard = modulated(ring, 1.5, 0.0);
    assert!(worst(&heard, |c, m| c.sin() * m.cos(), 1.5) < 2e-3);
}

#[test]
fn fm_chosen_by_number_modulates_only_those_carriers() {
    // A saw of 8 partials, FM only on partial 1: partials 2 to 8 as they were.
    let fm = Sidebands { choose: by_number("1"), sidebands: 3, ..Sidebands::default() };
    let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Saw, 8), vec![Arc::new(fm)]);
    // Ratio 0.25, index 1: partial 1's sidebands at 165, 110, 55, 275, 330, 385 Hz, none on a
    // harmonic of 220.
    patch.set_rest(ids[0].port(Sidebands::RATIO), 0.25).unwrap();
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
    let tail = &heard.left[24_000..];
    for n in 2..=8 {
        assert!((level(tail, 220.0 * n as f64) - saw(n)).abs() < 3e-3, "harmonic {n}");
    }
    // The carrier at J_0(1) and its first sidebands at J_1(1).
    assert!((level(tail, 220.0) - saw(1) * 0.765_197_7).abs() < 3e-3);
    assert!((level(tail, 275.0) - saw(1) * 0.440_050_6).abs() < 3e-3);
}

#[test]
fn sidebands_are_the_same_in_any_blocks_and_as_the_reference() {
    for modulation in [SidebandModulation::Frequency, SidebandModulation::Amplitude, SidebandModulation::Ring] {
        let fm = Sidebands { modulation, sidebands: 5, ..Sidebands::default() };
        let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Square, 40), vec![Arc::new(fm)]);
        patch.set_rest(ids[0].port(Sidebands::RATIO), 1.41).unwrap();
        let played = [pressed(0, 45), pressed(900, 57), Event { at: 3000, played: Played::Released { key: 45 } }];
        let whole = render(&patch, CONFIG, &[6000], &played);
        for blocks in [vec![1usize; 6000], vec![7, 64, 1000, 4929], vec![33; 181]] {
            let total: usize = blocks.iter().sum();
            let cut = render(&patch, CONFIG, &blocks, &played);
            assert_same_bits(&whole.left[..total], &cut.left[..total]);
        }
        let [left, _] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
        assert_same_bits(&whole.left, &left);
    }
}

#[test]
fn formulas_place_and_level_the_partials() {
    use calmsynth_engine::settings::{FormulaAbout, SettingChange};
    // Partials at n^1.5 times the pitch, each at 1 / n^2.
    let table = |f: &dyn Fn(f32) -> f32| -> Arc<[f32]> { (1..=1024).map(|n| f(n as f32)).collect() };
    let mut patch = chain(Harmonics::of(HarmonicShape::Formula, 4), Render::default());
    let source = patch.modules().find(|(_, spec)| spec.name() == "harmonics").unwrap().0;
    for (name, about, made, text) in [
        ("ratio formula", FormulaAbout::ModeRatio, table(&|n| n.powf(1.5)), "n^1.5"),
        ("level formula", FormulaAbout::ModeLevel, table(&|n| 1.0 / (n * n)), "1/n^2"),
    ] {
        let _ = about;
        let changed =
            patch.module(source).unwrap().with_setting(name, &SettingChange::Formula(made, text.into())).unwrap();
        patch.replace(source, changed).unwrap();
    }
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
    for n in 1..=4 {
        let f = 220.0 * (n as f64).powf(1.5);
        assert!((level(&heard.left[24_000..], f) - 1.0 / (n * n) as f64).abs() < 3e-3, "partial {n} at {f}");
    }
}

// Sources from tables and bodies.

use calmsynth_dsp::wavetable::{FRAME, Wavetable};
use calmsynth_engine::modules::{ModeBody, ModePartials, WavetablePartials};

#[test]
fn a_wavetable_s_harmonics_are_its_wave_at_each_frame_and_between() {
    // Frame 0 a sine, frame 1 its second harmonic at half and starting a quarter cycle on (a
    // cosine).
    let frames: Vec<Vec<f32>> = vec![
        (0..FRAME).map(|j| (std::f64::consts::TAU * j as f64 / FRAME as f64).sin() as f32).collect(),
        (0..FRAME).map(|j| (0.5 * (2.0 * std::f64::consts::TAU * j as f64 / FRAME as f64).cos()) as f32).collect(),
    ];
    let table = Arc::new(Wavetable::from_frames(&frames));
    for (position, one, two) in [(0.0f32, 1.0, 0.0), (1.0, 0.0, 0.5), (0.5, 0.5, 0.25)] {
        let mut patch = chain(Harmonics::default(), Render::default());
        let source = patch.modules().find(|(_, spec)| spec.name() == "harmonics").unwrap().0;
        let wavetable = WavetablePartials::new(Arc::clone(&table), "two frames");
        patch.replace(source, Arc::new(wavetable)).unwrap();
        patch.set_rest(source.port(WavetablePartials::FRAME), position).unwrap();
        let heard = render(&patch, CONFIG, &[9600], &[pressed(0, 57)]);
        let f = hertz_of(57);
        let worst = (192..9600)
            .map(|t| {
                let c = std::f64::consts::TAU * f * (t + 1) as f64 / RATE;
                let wave = one * c.sin() + two * (2.0 * c).cos();
                (f64::from(heard.left[t]) - wave).abs()
            })
            .fold(0.0, f64::max);
        assert!(worst < 2e-3, "at {position}: out by {worst}");
    }
}

fn wavetable_source(table: Wavetable) -> (Document, calmsynth_engine::ModuleId) {
    let mut patch = chain(Harmonics::default(), Render::default());
    let source = patch.modules().find(|(_, spec)| spec.name() == "harmonics").unwrap().0;
    patch.replace(source, Arc::new(WavetablePartials::new(Arc::new(table), "made"))).unwrap();
    (patch, source)
}

#[test]
fn a_wavetable_s_harmonics_sit_at_its_ratio_formula() {
    use calmsynth_engine::settings::SettingChange;
    // Harmonics 1 and 2 of one frame, at half and a quarter, moved to 1.5 and 2.7 times the pitch.
    let (mut patch, source) = wavetable_source(Wavetable::from_harmonics(1, |_, h| match h {
        1 => 0.5,
        2 => 0.25,
        _ => 0.0,
    }));
    let ratios: Arc<[f32]> = (1..=1024).map(|n| if n == 1 { 1.5 } else { 2.7 }).collect();
    let changed = patch.module(source).unwrap().with_setting("ratio formula", &SettingChange::Formula(ratios, "moved".into())).unwrap();
    patch.replace(source, changed).unwrap();
    let heard = render(&patch, CONFIG, &[24_000], &[pressed(0, 57)]);
    let (f, tail) = (hertz_of(57), &heard.left[4800..]);
    assert!((level(tail, 1.5 * f) - 0.5).abs() < 3e-3, "{}", level(tail, 1.5 * f));
    assert!((level(tail, 2.7 * f) - 0.25).abs() < 3e-3, "{}", level(tail, 2.7 * f));
    assert!(level(tail, f) < 1e-3 && level(tail, 2.0 * f) < 1e-3);
}

#[test]
fn a_wavetable_s_formants_stay_where_they_were_as_it_is_played_higher() {
    // A body's peak about the fifth harmonic of the root. Played a third above the root, the peak
    // stays at its frequency, now the fourth harmonic's, with the formants kept; with none it
    // moves up with the fifth.
    let f = hertz_of(57);
    let make = |formants: f32| {
        let (mut patch, source) = wavetable_source(Wavetable::from_harmonics(1, |_, h| match h {
            5 => 0.5,
            4 | 6 => 0.2,
            1..=8 => 0.05,
            _ => 0.0,
        }));
        let spec = patch
            .module(source)
            .unwrap()
            .with_setting("root", &calmsynth_engine::settings::SettingChange::Number(0.8 * f))
            .unwrap();
        patch.replace(source, spec).unwrap();
        patch.set_rest(source.port(WavetablePartials::FORMANTS), formants).unwrap();
        render(&patch, CONFIG, &[24_000], &[pressed(0, 57)])
    };
    let kept = make(1.0);
    let tail = &kept.left[4800..];
    assert!((level(tail, 4.0 * f) - 0.5).abs() < 5e-3, "kept: the fourth at {}", level(tail, 4.0 * f));
    assert!(level(tail, 5.0 * f) < 0.2, "kept: the fifth at {}", level(tail, 5.0 * f));
    let moved = make(0.0);
    let tail = &moved.left[4800..];
    assert!((level(tail, 5.0 * f) - 0.5).abs() < 5e-3, "moved: the fifth at {}", level(tail, 5.0 * f));
    assert!((level(tail, 4.0 * f) - 0.2).abs() < 5e-3, "moved: the fourth at {}", level(tail, 4.0 * f));
}

/// A wavetable source with its root at `root` hertz, formants at 1, and `pitch track` as given.
fn rooted(table: Wavetable, root: f64, track: bool) -> Document {
    use calmsynth_engine::settings::SettingChange;
    let (mut patch, source) = wavetable_source(table);
    let spec = patch.module(source).unwrap().with_setting("root", &SettingChange::Number(root)).unwrap();
    let spec = spec.with_setting("pitch track", &SettingChange::Switch(track)).unwrap();
    patch.replace(source, spec).unwrap();
    patch.set_rest(source.port(WavetablePartials::FORMANTS), 1.0).unwrap();
    patch
}

#[test]
fn a_square_s_even_harmonics_stay_quiet_played_away_from_its_root() {
    // Odd harmonics only, a square's, made an octave below where it is played and an octave
    // above. Its missing even harmonics are its own, not a body's: they stay missing, and the
    // fundamental sounds, where reading each level off the table at its new frequency would give
    // every harmonic an even one's silence an octave up.
    let f = hertz_of(57);
    let square = || Wavetable::from_harmonics(1, |_, h| if h % 2 == 1 && h <= 15 { 0.5 / h as f32 } else { 0.0 });
    for root in [0.5 * f, 2.0 * f] {
        let made = render(&rooted(square(), root, false), CONFIG, &[24_000], &[pressed(0, 57)]);
        let tail = &made.left[4800..];
        let (first, second, third) = (level(tail, f), level(tail, 2.0 * f), level(tail, 3.0 * f));
        assert!(first > 0.1, "root {root}: the fundamental at {first}");
        assert!(third > 0.03, "root {root}: the third at {third}");
        assert!(second < 0.01 * first, "root {root}: the second at {second}, the first at {first}");
    }
}

#[test]
fn a_wavetable_played_lower_carries_its_harmonics_on_up_its_envelope() {
    // Eight harmonics, all alike, made an octave above where it is played: the twelfth harmonic,
    // at six times the root, is within what was measured and sounds; past the sixteenth, nothing.
    let f = hertz_of(57);
    let flat = Wavetable::from_harmonics(1, |_, h| if h <= 8 { 0.1 } else { 0.0 });
    let mut patch = rooted(flat, 2.0 * f, false);
    let source = patch.modules().find(|(_, spec)| spec.name() == "wavetable (additive)").unwrap().0;
    let spec = patch
        .module(source)
        .unwrap()
        .with_setting("partials", &calmsynth_engine::settings::SettingChange::Whole(8))
        .unwrap();
    patch.replace(source, spec).unwrap();
    let made = render(&patch, CONFIG, &[24_000], &[pressed(0, 57)]);
    let tail = &made.left[4800..];
    assert!((level(tail, 12.0 * f) - 0.1).abs() < 5e-3, "the twelfth at {}", level(tail, 12.0 * f));
    assert!((level(tail, 3.0 * f) - 0.1).abs() < 5e-3, "the third at {}", level(tail, 3.0 * f));
    assert!(level(tail, 17.0 * f) < 1e-3, "the seventeenth at {}", level(tail, 17.0 * f));
}

#[test]
fn a_one_shot_wavetable_plays_to_its_end_after_a_short_note() {
    use calmsynth_engine::settings::SettingChange;
    // A sine that fades out over a scan of 0.2 seconds, let go after 20 ms: held, it stays loud
    // on the frame it reached; one shot, it plays on to its silent last frame.
    let f = hertz_of(57);
    for (one_shot, loud) in [(false, true), (true, false)] {
        // Envelopes held at 1 with a long release keep the voice sounding after the key.
        let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), vec![Arc::new(Envelopes::default())]);
        for (port, rest) in [(3, 1.0), (4, 10.0), (5, 220.0), (6, 1.0)] {
            patch.set_rest(ids[0].port(port), rest).unwrap();
        }
        let source = patch.modules().find(|(_, spec)| spec.name() == "harmonics").unwrap().0;
        let table = Wavetable::from_harmonics(2, |frame, h| if h == 1 && frame == 0 { 0.5 } else { 0.0 });
        let spec = WavetablePartials::new(Arc::new(table), "made").with_setting("one shot", &SettingChange::Switch(one_shot)).unwrap();
        patch.replace(source, spec).unwrap();
        patch.set_rest(source.port(WavetablePartials::SCAN), 0.2).unwrap();
        let let_go = Event { at: 960, played: Played::Released { key: 57 } };
        let made = render(&patch, CONFIG, &[48_000], &[pressed(0, 57), let_go]);
        let later = &made.left[(0.5 * RATE) as usize..(0.52 * RATE) as usize];
        let heard = level(later, f);
        assert_eq!(heard > 0.1, loud, "one shot {one_shot}: {heard} half a second after a 20 ms note");
    }
}

#[test]
fn a_wavetable_s_time_tracking_plays_it_faster_above_its_root() {
    // A sine fading from 0.5 to nothing over a scan of a second, its root A 3, played an octave
    // up: with time tracking at 1 it is through in half a second; at 0 it is halfway there.
    let f = hertz_of(57);
    for (time, wanted) in [(1.0f32, 0.0), (0.0, 0.25)] {
        let mut patch = rooted(Wavetable::from_harmonics(2, |frame, h| if h == 1 && frame == 0 { 0.5 } else { 0.0 }), f, false);
        let source = patch.modules().find(|(_, spec)| spec.name() == "wavetable (additive)").unwrap().0;
        patch.set_rest(source.port(WavetablePartials::SCAN), 1.0).unwrap();
        patch.set_rest(source.port(WavetablePartials::TIME), time).unwrap();
        patch.set_rest(source.port(WavetablePartials::FORMANTS), 0.0).unwrap();
        let made = render(&patch, CONFIG, &[48_000], &[pressed(0, 69)]);
        let middle = &made.left[(0.49 * RATE) as usize..(0.51 * RATE) as usize];
        let heard = level(middle, 2.0 * f);
        assert!((heard - wanted).abs() < 0.03, "time tracking {time}: {heard} at half a second, not {wanted}");
    }
}

#[test]
fn a_wavetable_s_pitch_track_moves_its_note() {
    use calmsynth_dsp::fft::Complex;
    use calmsynth_dsp::wavetable::{BINS, FRAME};
    // One frame, a sine, its offset an octave: with the track on it sounds an octave above the
    // note; with it off, at the note.
    let mut bins = vec![Complex::ZERO; BINS];
    bins[0] = Complex::new(FRAME as f32, 0.0);
    bins[1] = Complex::new(0.0, -0.5 * FRAME as f32 / 2.0);
    let f = hertz_of(57);
    for track in [true, false] {
        let made = render(&rooted(Wavetable::from_spectra(&[bins.clone()]), f, track), CONFIG, &[24_000], &[pressed(0, 57)]);
        let tail = &made.left[4800..];
        let (at, off) = if track { (2.0 * f, f) } else { (f, 2.0 * f) };
        assert!((level(tail, at) - 0.5).abs() < 5e-3, "track {track}: at {at} Hz, {}", level(tail, at));
        assert!(level(tail, off) < 1e-3, "track {track}: at {off} Hz, {}", level(tail, off));
    }
}

#[test]
fn a_wavetable_with_a_root_glides_where_its_phase_moves_and_does_not_buzz() {
    use calmsynth_dsp::fft::Complex;
    use calmsynth_dsp::wavetable::{BINS, FRAME};
    // A sine whose phase turns four times over a second of frames, scanned in that second: a sine
    // 4 Hz above the pitch. With a root, nothing at the frames' rate either side of it; with
    // none, each frame's turn is a step, heard there.
    let frames = 101;
    let spectra: Vec<Vec<Complex>> = (0..frames)
        .map(|j| {
            let mut bins = vec![Complex::ZERO; BINS];
            let (a, p) = (0.5 * FRAME as f64 / 2.0, std::f64::consts::TAU * 4.0 * j as f64 / (frames - 1) as f64);
            bins[1] = Complex::new((a * p.sin()) as f32, (-a * p.cos()) as f32);
            bins
        })
        .collect();
    let f = hertz_of(57);
    let make = |root: f64| {
        let (mut patch, source) = wavetable_source(Wavetable::from_spectra(&spectra));
        let spec = patch
            .module(source)
            .unwrap()
            .with_setting("root", &calmsynth_engine::settings::SettingChange::Number(root))
            .unwrap();
        patch.replace(source, spec).unwrap();
        patch.set_rest(source.port(WavetablePartials::SCAN), 1.0).unwrap();
        render(&patch, CONFIG, &[48_000], &[pressed(0, 57)])
    };
    let block = RATE / calmsynth_engine::partials::FRAME as f64;
    let glided = make(f);
    let held = &glided.left[4_800..43_200];
    assert!((level(held, f + 4.0) - 0.5).abs() < 0.02, "at 4 Hz above: {}", level(held, f + 4.0));
    for side in [f + 4.0 - block, f + 4.0 + block] {
        assert!(level(held, side) < 1e-3, "gliding, at {side} Hz: {}", level(held, side));
    }
    let stepped = make(0.0);
    let held = &stepped.left[4_800..43_200];
    assert!(level(held, f + 4.0 + block) > 1.5e-3, "stepped, at the frames' rate above: {}", level(held, f + 4.0 + block));
}

#[test]
fn a_wavetable_scanned_moves_through_its_frames_in_its_seconds_and_holds_the_last() {
    // A sine falling from 1 to nothing over two frames, scanned in a second while the key is
    // held: halfway at half a second, and nothing once it has reached the last frame.
    let (mut patch, source) = wavetable_source(Wavetable::from_harmonics(2, |f, h| if h == 1 && f == 0 { 1.0 } else { 0.0 }));
    patch.set_rest(source.port(WavetablePartials::SCAN), 1.0).unwrap();
    let heard = render(&patch, CONFIG, &[96_000], &[pressed(0, 57)]);
    let f = hertz_of(57);
    for (seconds, expected) in [(0.25, 0.75), (0.5, 0.5), (0.75, 0.25), (1.5, 0.0)] {
        let at = (seconds * RATE) as usize;
        let got = level(&heard.left[at - 480..at + 480], f);
        assert!((got - expected).abs() < 0.02, "at {seconds} s: {got}");
    }
    // The frame input starts it part way.
    patch.set_rest(source.port(WavetablePartials::FRAME), 0.5).unwrap();
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
    let got = level(&heard.left[12_000 - 480..12_000 + 480], f);
    assert!((got - 0.25).abs() < 0.02, "from halfway, at 0.25 s: {got}");
}

#[test]
fn a_string_struck_in_the_middle_has_no_even_modes() {
    let (mut patch, _) = through(Harmonics::of(HarmonicShape::Sine, 1), vec![]);
    let source = patch.modules().find(|(_, spec)| spec.name() == "harmonics").unwrap().0;
    patch.replace(source, Arc::new(ModePartials::new(ModeBody::String, 8, 1.0))).unwrap();
    patch.set_rest(source.port(ModePartials::STRIKE), 0.5).unwrap();
    patch.set_rest(source.port(ModePartials::PICKUP), 0.3).unwrap();
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
    let tail = &heard.left[24_000..];
    for n in 1..=8 {
        let expected =
            ((std::f64::consts::PI * n as f64 * 0.5).sin() * (std::f64::consts::PI * n as f64 * 0.3).sin()).abs();
        assert!((level(tail, 220.0 * n as f64) - expected).abs() < 3e-3, "mode {n}");
    }
}

// The chain as the planner plays it (docs/engine/partials.md, section 2).

#[test]
fn a_rest_set_while_playing_reaches_a_member_of_a_chain() {
    // The level's dB from 0 to -20 at half a second.
    let (patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), vec![Arc::new(Level::default())]);
    let played = [pressed(0, 57), Event { at: 24_000, played: Played::Rest { input: ids[0].port(2), value: -20.0 } }];
    let heard = render(&patch, CONFIG, &[48_000], &played);
    assert!((level(&heard.left[4800..24_000], 220.0) - 1.0).abs() < 2e-3);
    assert!((level(&heard.left[28_800..], 220.0) - 0.1).abs() < 2e-3);
    let [left, _] = render_one_sample_at_a_time(&patch, CONFIG, 48_000, &played);
    assert_same_bits(&heard.left, &left);
}

#[test]
fn a_muted_member_silences_what_it_feeds() {
    let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Saw, 8), vec![Arc::new(Tilt::default())]);
    patch.set_muted(ids[0], true).unwrap();
    let heard = render(&patch, CONFIG, &[9600], &[pressed(0, 57)]);
    assert!(heard.left.iter().all(|&s| s == 0.0));
}

#[test]
fn one_source_branched_into_two_shapers_and_mixed_is_both() {
    // The harmonics into a level that silences the odd partials and another that silences the
    // even, both into a mix: every harmonic once.
    let mut patch = Document::new();
    let source = patch.add(Harmonics::of(HarmonicShape::Saw, 8));
    let odd_out = patch.add(Level::default().choosing(by_number("odd")));
    let even_out = patch.add(Level::default().choosing(by_number("even")));
    let mix = patch.add(PartialMix);
    let renderer = patch.add(Render::default());
    let output = patch.output();
    patch.connect(source.port(0), odd_out.port(0)).unwrap();
    patch.connect(source.port(0), even_out.port(0)).unwrap();
    patch.set_rest(odd_out.port(1), 0.0).unwrap();
    patch.set_rest(even_out.port(1), 0.0).unwrap();
    patch.connect(odd_out.port(0), mix.port(PartialMix::A)).unwrap();
    patch.connect(even_out.port(0), mix.port(PartialMix::B)).unwrap();
    patch.connect(mix.port(0), renderer.port(Render::PARTIALS)).unwrap();
    patch.connect(renderer.port(0), output.port(0)).unwrap();
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
    for n in 1..=8 {
        assert!((level(&heard.left[24_000..], 220.0 * n as f64) - saw(n)).abs() < 3e-3, "harmonic {n}");
    }
}

#[test]
fn a_chain_keeps_its_state_through_an_edit_elsewhere() {
    // Planned again halfway with a gain added that nothing hears, the chain plays on from where
    // it was: the same bits as the patch played through without the edit.
    use calmsynth_engine::{Engine, Planner};
    let (patch, _) = through(Harmonics::of(HarmonicShape::Saw, 16), vec![Arc::new(Envelopes::default())]);
    let mut edited = patch.clone();
    edited.add(Gain { amplitude: 1.0 });
    let played = [pressed(0, 57)];
    let whole = render(&patch, CONFIG, &[4800], &played);
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    engine.install(planner.plan(&patch));
    let (mut left, mut right) = (vec![0.0; 4800], vec![0.0; 4800]);
    engine.process(&played, &mut left[..2400], &mut right[..2400]);
    engine.install(planner.plan(&edited));
    engine.process(&[], &mut left[2400..], &mut right[2400..]);
    assert_same_bits(&whole.left, &left);
}

// Flutter, compressor, stack, follower, imprint, operators, and the render's phase.

use calmsynth_engine::modules::{Flutter, Imprint, Operators, PartialCompressor, PartialFollower, PartialStack};

/// A partial's level, in dB, over successive runs of 1200 samples.
fn levels_over_time(samples: &[f32], hertz: f64) -> Vec<f64> {
    samples.chunks(1200).map(|run| 20.0 * level(run, hertz).log10()).collect()
}

#[test]
fn flutter_moves_each_partial_s_level_within_its_depth_and_alone() {
    let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Saw, 2), vec![Arc::new(Flutter::default())]);
    // Ports: partials, depth, pitch, rate, pivot, ratio. 6 dB, no pitch, 8 Hz.
    patch.set_rest(ids[0].port(1), 6.0).unwrap();
    patch.set_rest(ids[0].port(3), 8.0).unwrap();
    let heard = render(&patch, CONFIG, &[96_000], &[pressed(0, 57)]);
    let one: Vec<f64> =
        levels_over_time(&heard.left[4800..], 220.0).iter().map(|db| db - 20.0 * saw(1).log10()).collect();
    let two: Vec<f64> =
        levels_over_time(&heard.left[4800..], 440.0).iter().map(|db| db - 20.0 * saw(2).log10()).collect();
    for db in one.iter().chain(&two) {
        assert!(db.abs() < 6.5, "{db} dB from where it rests");
    }
    let span = |levels: &[f64]| {
        levels.iter().cloned().fold(f64::MIN, f64::max) - levels.iter().cloned().fold(f64::MAX, f64::min)
    };
    assert!(span(&one) > 3.0 && span(&two) > 3.0, "{} and {}", span(&one), span(&two));
    // Each its own path: the two not moving together.
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let (ma, mb) = (mean(&one), mean(&two));
    let covariance: f64 = one.iter().zip(&two).map(|(a, b)| (a - ma) * (b - mb)).sum();
    let spread = |v: &[f64], m: f64| v.iter().map(|a| (a - m) * (a - m)).sum::<f64>().sqrt();
    let correlation = covariance / (spread(&one, ma) * spread(&two, mb));
    assert!(correlation.abs() < 0.6, "the partials move together, {correlation}");
}

#[test]
fn a_compressor_holds_each_loud_partial_at_its_threshold_and_leaves_the_quiet() {
    let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Saw, 8), vec![Arc::new(PartialCompressor::default())]);
    // Ports: partials, threshold, ratio, knee, attack, release, makeup. -20 dB, 50:1, hard, at once.
    for (port, rest) in [(1, -20.0), (2, 50.0), (3, 0.0), (4, 0.0)] {
        patch.set_rest(ids[0].port(port), rest).unwrap();
    }
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
    let tail = &heard.left[24_000..];
    for n in 1..=8 {
        let at = 20.0 * saw(n).log10();
        let expected = if at > -20.0 { -20.0 + (at + 20.0) / 50.0 } else { at };
        let heard_db = 20.0 * level(tail, 220.0 * n as f64).log10();
        assert!((heard_db - expected).abs() < 0.05, "harmonic {n}: {heard_db} dB against {expected}");
    }
}

#[test]
fn a_stack_is_its_copies_detuned_and_at_their_share() {
    let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), vec![Arc::new(PartialStack::default())]);
    // Ports: partials, detune, spread. Three copies a semitone either side, all centred.
    patch.set_rest(ids[0].port(1), 100.0).unwrap();
    patch.set_rest(ids[0].port(2), 0.0).unwrap();
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
    let tail = &heard.left[9600..];
    for semitones in [-1.0f64, 0.0, 1.0] {
        let hertz = 220.0 * 2f64.powf(semitones / 12.0);
        assert!((level(tail, hertz) - 1.0 / 3f64.sqrt()).abs() < 3e-3, "the copy at {hertz}");
    }
}

#[test]
fn the_follower_reads_a_sine_s_level_and_where_it_is() {
    let mut patch = Document::new();
    let source = patch.add(Harmonics::of(HarmonicShape::Sine, 1));
    let follower = patch.add(PartialFollower::default());
    let output = patch.output();
    patch.connect(source.port(0), follower.port(0)).unwrap();
    patch.connect(follower.port(PartialFollower::LEVEL), output.port(0)).unwrap();
    let heard = render(&patch, CONFIG, &[4800], &[pressed(0, 57)]);
    assert!((heard.left[4799] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4, "{}", heard.left[4799]);
    let mut patch = Document::new();
    let source = patch.add(Harmonics::of(HarmonicShape::Sine, 1));
    let follower = patch.add(PartialFollower::default());
    let output = patch.output();
    patch.connect(source.port(0), follower.port(0)).unwrap();
    patch.connect(follower.port(PartialFollower::CENTROID), output.port(0)).unwrap();
    let heard = render(&patch, CONFIG, &[4800], &[pressed(0, 57)]);
    assert!((f64::from(heard.left[4799]) - 220.0).abs() < 0.05, "{}", heard.left[4799]);
}

#[test]
fn a_follower_modulating_the_chains_it_hears_closes_its_loop_a_delay_late() {
    // Two chains, a saw through a level and a follower of that level: each follower modulates
    // either its own chain's level, or the other's, and so the other its own.
    for crossed in [false, true] {
        let mut patch = Document::new();
        let output = patch.output();
        let chains: Vec<_> = (0..2)
            .map(|_| {
                let source = patch.add(Harmonics::of(HarmonicShape::Saw, 20));
                let level = patch.add(calmsynth_engine::modules::Level::default());
                let renderer = patch.add(Render::default());
                let follower = patch.add(PartialFollower::default());
                patch.connect(source.port(0), level.port(0)).unwrap();
                patch.connect(level.port(0), renderer.port(Render::PARTIALS)).unwrap();
                patch.connect(level.port(0), follower.port(0)).unwrap();
                patch.connect(renderer.port(0), output.port(0)).unwrap();
                (level, follower)
            })
            .collect();
        for at in 0..2 {
            let heard = chains[if crossed { 1 - at } else { at }].1;
            patch.modulate(heard.port(PartialFollower::LEVEL), chains[at].0.port(2), 0.0, -12.0).unwrap();
        }
        let played = [pressed(0, 45)];
        let whole = render(&patch, CONFIG, &[6000], &played);
        assert!(level(&whole.left[3000..], 110.0) > 0.05);
        let cut = render(&patch, CONFIG, &[33; 100], &played);
        assert_same_bits(&whole.left[..3300], &cut.left[..3300]);
        let [left, _] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
        assert_same_bits(&whole.left, &left);
    }
}

#[test]
fn an_imprint_gives_the_first_list_the_second_s_levels() {
    for (flatten, a_level) in [(0.0, 1.0), (1.0, 0.25)] {
        let mut patch = Document::new();
        let a = patch.add(Harmonics::of(HarmonicShape::Sine, 1));
        let b = patch.add(Harmonics::of(HarmonicShape::Sine, 1));
        let imprint = patch.add(Imprint::default());
        let renderer = patch.add(Render::default());
        let output = patch.output();
        patch.set_rest(a.port(Harmonics::LEVEL), a_level).unwrap();
        patch.set_rest(b.port(Harmonics::LEVEL), 0.5).unwrap();
        patch.set_rest(imprint.port(Imprint::FLATTEN), flatten).unwrap();
        patch.connect(a.port(0), imprint.port(Imprint::A)).unwrap();
        patch.connect(b.port(0), imprint.port(Imprint::B)).unwrap();
        patch.connect(imprint.port(0), renderer.port(Render::PARTIALS)).unwrap();
        patch.connect(renderer.port(0), output.port(0)).unwrap();
        let heard = render(&patch, CONFIG, &[24_000], &[pressed(0, 57)]);
        // Unflattened, a's 1 times b's 0.5; flattened, b's 0.5 whatever a's was.
        assert!((level(&heard.left[9600..], 220.0) - 0.5).abs() < 3e-3, "flatten {flatten}");
    }
}

#[test]
fn the_operators_rendered_are_fm_worked_out_on_the_wave() {
    // Operator 2 into operator 1, both at ratio 1, the index 2: sin(c + 2 sin c).
    let operators = Operators::default();
    let (mut patch, _) = through(Harmonics::of(HarmonicShape::Sine, 1), vec![]);
    let source = patch.modules().find(|(_, spec)| spec.name() == "harmonics").unwrap().0;
    patch.replace(source, Arc::new(operators)).unwrap();
    patch.set_rest(source.port(Operators::OPERATOR + 1), 2.0).unwrap();
    let heard = render(&patch, CONFIG, &[9600], &[pressed(0, 57)]).left;
    let out = worst(&heard, |c, m| (c + 2.0 * m.sin()).sin(), 1.0);
    assert!(out < 2e-3, "out by {out}");
}

#[test]
fn the_render_s_phase_moves_the_wave() {
    // A quarter cycle on: a sine becomes a cosine, and a saw's second harmonic moves half a cycle.
    let (mut patch, _) = through(Harmonics::of(HarmonicShape::Saw, 2), vec![]);
    let renderer = patch.modules().find(|(_, spec)| spec.name() == "render").unwrap().0;
    patch.set_rest(renderer.port(2), 0.25).unwrap();
    let heard = render(&patch, CONFIG, &[9600], &[pressed(0, 57)]).left;
    let out = worst(
        &heard,
        |c, _| saw(1) * (c + std::f64::consts::FRAC_PI_2).sin() - saw(2) * (2.0 * c + std::f64::consts::PI).sin(),
        1.0,
    );
    assert!(out < 2e-3, "out by {out}");
}

#[test]
fn the_new_modules_are_the_same_in_any_blocks_and_as_the_reference() {
    let between: Vec<Arc<dyn ModuleSpec>> =
        vec![Arc::new(Flutter::default()), Arc::new(PartialCompressor::default()), Arc::new(PartialStack::default())];
    let (mut patch, _) = through(Harmonics::of(HarmonicShape::Square, 60), between);
    let source = patch.modules().find(|(_, spec)| spec.name() == "harmonics").unwrap().0;
    patch.replace(source, Arc::new(Operators::default())).unwrap();
    let renderer = patch.modules().find(|(_, spec)| spec.name() == "render").unwrap().0;
    // An LFO on the render's phase, and the operators' second level moving.
    let lfo = patch.add(calmsynth_engine::modules::Oscillator::hertz(5.0));
    patch.modulate(lfo.port(0), renderer.port(2), -0.05, 0.05).unwrap();
    patch.modulate(lfo.port(0), source.port(Operators::OPERATOR + 1), 0.5, 2.0).unwrap();
    let played = [pressed(0, 45), pressed(900, 57), Event { at: 3000, played: Played::Released { key: 45 } }];
    let whole = render(&patch, CONFIG, &[6000], &played);
    for blocks in [vec![1usize; 6000], vec![7, 64, 1000, 4929], vec![33; 181]] {
        let total: usize = blocks.iter().sum();
        let cut = render(&patch, CONFIG, &blocks, &played);
        assert_same_bits(&whole.left[..total], &cut.left[..total]);
        assert_same_bits(&whole.right[..total], &cut.right[..total]);
    }
    let [left, right] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
    assert_same_bits(&whole.left, &left);
    assert_same_bits(&whole.right, &right);
}

// Intervals.

use calmsynth_engine::modules::{IntervalMode, Intervals};

#[test]
fn a_chord_of_intervals_sounds_every_copy() {
    let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), vec![Arc::new(Intervals::default())]);
    patch.set_rest(ids[0].port(Intervals::LEVEL), 0.5).unwrap();
    let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
    let tail = &heard.left[9600..];
    assert!((level(tail, 220.0) - 1.0).abs() < 3e-3);
    assert!((level(tail, 220.0 * 2f64.powf(7.0 / 12.0)) - 0.5).abs() < 3e-3);
    assert!((level(tail, 440.0) - 0.5).abs() < 3e-3);
}

#[test]
fn particles_come_and_go_at_their_intervals_only() {
    // A fifth and an octave up, none at the partial itself.
    let intervals = Intervals { mode: IntervalMode::Particles, ..Intervals::default() }
        .with_setting("intervals", &calmsynth_engine::settings::SettingChange::Text("7, 12".into()))
        .unwrap();
    let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), vec![intervals]);
    patch.set_rest(ids[0].port(Intervals::LEVEL), 1.0).unwrap();
    let heard = render(&patch, CONFIG, &[96_000], &[pressed(0, 57)]);
    let tail = &heard.left[9600..];
    let fifth = 220.0 * 2f64.powf(7.0 / 12.0);
    // Particles at the fifth and the octave, on and off; nothing at a fourth, where none may be.
    let over = levels_over_time(tail, fifth);
    let (loudest, quietest) =
        (over.iter().cloned().fold(f64::MIN, f64::max), over.iter().cloned().fold(f64::MAX, f64::min));
    assert!(loudest - quietest > 12.0, "the fifth from {quietest} to {loudest} dB");
    assert!(level(tail, 440.0) > 0.02);
    assert!(level(tail, 220.0 * 2f64.powf(5.0 / 12.0)) < 2e-3);
    // The partial itself as it came.
    assert!((level(tail, 220.0) - 1.0).abs() < 0.02);
}

#[test]
fn intervals_are_the_same_in_any_blocks_and_as_the_reference() {
    for mode in [IntervalMode::Chord, IntervalMode::Particles] {
        let intervals = Intervals { mode, ..Intervals::default() };
        let (patch, _) = through(Harmonics::of(HarmonicShape::Saw, 40), vec![Arc::new(intervals)]);
        let played = [pressed(0, 45), pressed(900, 57), Event { at: 3000, played: Played::Released { key: 45 } }];
        let whole = render(&patch, CONFIG, &[6000], &played);
        for blocks in [vec![1usize; 6000], vec![7, 64, 1000, 4929], vec![33; 181]] {
            let total: usize = blocks.iter().sum();
            let cut = render(&patch, CONFIG, &blocks, &played);
            assert_same_bits(&whole.left[..total], &cut.left[..total]);
            assert_same_bits(&whole.right[..total], &cut.right[..total]);
        }
        let [left, _] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
        assert_same_bits(&whole.left, &left);
    }
}

mod resynthesis {
    use std::sync::Arc;

    use calmsynth_engine::modules::{Render, Resynthesis};
    use calmsynth_engine::samples::{SampleAudio, SampleReference};
    use calmsynth_engine::settings::SettingChange;
    use calmsynth_engine::{Document, ModuleId, ModuleSpec};
    use calmsynth_render::render;
    use calmsynth_testing::assert_same_bits;
    use calmsynth_testing::reference::render_one_sample_at_a_time;

    use super::{CONFIG, RATE, level, pressed};

    /// A recording, left and right, of sines each `(hertz, left, right)`: the first list for the
    /// first second, the second for the next.
    fn recording(first: &[(f64, f32, f32)], second: &[(f64, f32, f32)]) -> Arc<SampleAudio> {
        let mut channels = vec![Vec::new(), Vec::new()];
        for (part, sines) in [first, second].into_iter().enumerate() {
            for n in 0..RATE as usize {
                let t = (part * RATE as usize + n) as f64 / RATE;
                for (side, channel) in channels.iter_mut().enumerate() {
                    let sum: f64 = sines
                        .iter()
                        .map(|&(hertz, l, r)| {
                            f64::from(if side == 0 { l } else { r }) * (std::f64::consts::TAU * hertz * t).sin()
                        })
                        .sum();
                    channel.push(sum as f32);
                }
            }
        }
        Arc::new(SampleAudio::new(channels, RATE, Some(60), None))
    }

    /// The recording resynthesized into the render, with its settings changed so.
    fn patch(audio: Arc<SampleAudio>, settings: &[(&str, SettingChange)]) -> (Document, ModuleId) {
        let mut spec: Arc<dyn ModuleSpec> =
            Arc::new(Resynthesis::with(audio, SampleReference { name: "test".into(), ..SampleReference::default() }));
        for (name, change) in settings {
            spec = spec.with_setting(name, change).unwrap();
        }
        let mut patch = Document::new();
        let source = patch.add_named(spec, "resynthesis".into());
        let renderer = patch.add(Render::default());
        let output = patch.output();
        patch.connect(source.port(0), renderer.port(Render::PARTIALS)).unwrap();
        patch.connect(renderer.port(0), output.port(0)).unwrap();
        (patch, source)
    }

    /// Levels left and right at `hertz` over the samples from `from` to `to`.
    fn heard(patch: &Document, key: u8, from: usize, to: usize, hertz: f64) -> (f64, f64) {
        let sound = render(patch, CONFIG, &[to], &[pressed(0, key)]);
        (level(&sound.left[from..to], hertz), level(&sound.right[from..to], hertz))
    }

    #[test]
    fn a_recording_resynthesized_is_its_sines_at_their_levels_and_places() {
        let audio = recording(&[(300.0, 0.4, 0.2), (1200.0, 0.3, 0.3)], &[(300.0, 0.4, 0.2), (1200.0, 0.3, 0.3)]);
        let (patch, _) = patch(audio, &[]);
        for (hertz, left, right) in [(300.0, 0.4, 0.2), (1200.0, 0.3, 0.3)] {
            let (l, r) = heard(&patch, 60, 48_000, 52_800, hertz);
            assert!((l - left).abs() < 0.01 && (r - right).abs() < 0.01, "{l} and {r} at {hertz}");
        }
    }

    #[test]
    fn an_octave_up_doubles_every_partial_and_tracking_off_keeps_them() {
        let audio = recording(&[(300.0, 0.4, 0.4)], &[(300.0, 0.4, 0.4)]);
        let (tracked, _) = patch(Arc::clone(&audio), &[]);
        assert!((heard(&tracked, 72, 48_000, 52_800, 600.0).0 - 0.4).abs() < 0.01);
        assert!(heard(&tracked, 72, 48_000, 52_800, 300.0).0 < 1e-3);
        let (kept, _) = patch(audio, &[("key tracking", SettingChange::Number(0.0))]);
        assert!((heard(&kept, 72, 48_000, 52_800, 300.0).0 - 0.4).abs() < 0.01);
    }

    #[test]
    fn time_moves_at_the_speed_and_the_pitch_stays() {
        // 300 Hz for a second, then 1200: at half speed, the second half second is still 300.
        let audio = recording(&[(300.0, 0.4, 0.4)], &[(1200.0, 0.4, 0.4)]);
        let (whole, _) = patch(Arc::clone(&audio), &[]);
        assert!(heard(&whole, 60, 72_000, 76_800, 1200.0).0 > 0.38);
        let (mut half, source) = patch(audio, &[]);
        half.set_rest(source.port(Resynthesis::SPEED), 0.5).unwrap();
        let (slow, fast) = (heard(&half, 60, 72_000, 76_800, 300.0).0, heard(&half, 60, 72_000, 76_800, 1200.0).0);
        assert!((slow - 0.4).abs() < 0.01 && fast < 1e-3, "{slow} and {fast}");
    }

    #[test]
    fn slowed_an_attack_plays_at_its_own_speed() {
        // Half a second of silence, then a 1 kHz pluck falling with a time of 20 ms. At a quarter
        // speed the pluck is reached 2 s in; 60 ms after, with attacks its 40 ms have passed at
        // their own speed and it has fallen far, where without them only 15 ms of it have.
        let mut channels = vec![vec![0.0f32; 24_000]; 2];
        for n in 0..24_000 {
            let t = n as f64 / RATE;
            let x = ((-t / 0.02).exp() * (std::f64::consts::TAU * 1000.0 * t).sin()) as f32 * 0.5;
            channels[0].push(x);
            channels[1].push(x);
        }
        let audio = Arc::new(SampleAudio::new(channels, RATE, Some(60), None));
        let after = |attacks: bool| {
            let (mut patch, source) = patch(Arc::clone(&audio), &[("attacks", SettingChange::Switch(attacks))]);
            patch.set_rest(source.port(Resynthesis::SPEED), 0.25).unwrap();
            let sound = render(&patch, CONFIG, &[110_000], &[pressed(0, 60)]);
            level(&sound.left[98_400..99_840], 1000.0)
        };
        let (with, without) = (after(true), after(false));
        assert!(with < 0.4 * without, "{with} with attacks, {without} without");
    }

    /// The best correlation, normalized, of `heard` from `at` for `length` samples against
    /// `wave` from `from`, within `reach` samples either way.
    fn best_correlation(heard: &[f32], at: usize, wave: &[f32], from: usize, length: usize, reach: usize) -> f64 {
        (0..=2 * reach)
            .map(|lag| {
                let h = &heard[at + lag - reach..at + lag - reach + length];
                let w = &wave[from..from + length];
                let dot: f64 = h.iter().zip(w).map(|(a, b)| f64::from(*a) * f64::from(*b)).sum();
                let size = |x: &[f32]| x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>().sqrt();
                dot / (size(h) * size(w)).max(1e-12)
            })
            .fold(f64::MIN, f64::max)
    }

    #[test]
    fn an_attack_comes_back_in_phase_at_its_own_speed_and_slowed() {
        // Half a second of silence, then a chord of three sines all starting at 0 at once: an
        // attack whose shape is its partials' phases. Played back, just after the attack the wave
        // is the recording's, lined up within a millisecond, at speed 1 and at half speed, where
        // the attack plays at its own speed.
        let mut wave = vec![0.0f32; 24_000];
        for n in 0..24_000 {
            let t = n as f64 / RATE;
            let x: f64 = [220.0, 330.0, 550.0].iter().map(|f| (std::f64::consts::TAU * f * t).sin() * 0.2).sum();
            wave.push(x as f32);
        }
        let audio = Arc::new(SampleAudio::new(vec![wave.clone(), wave.clone()], RATE, Some(60), None));
        for speed in [1.0f32, 0.5] {
            let (mut patch, source) = patch(Arc::clone(&audio), &[("noise density", SettingChange::Whole(0))]);
            patch.set_rest(source.port(Resynthesis::SPEED), speed).unwrap();
            let heard = render(&patch, CONFIG, &[72_000], &[pressed(0, 60)]).left;
            let at = (24_000.0 / speed) as usize;
            // Where the attack lands is where the onset was found, within a hop of 5.3 ms of it.
            let correlation = best_correlation(&heard, at + 960, &wave, 24_000 + 960, 960, 480);
            assert!(correlation > 0.9, "{correlation} at speed {speed}");
        }
    }

    #[test]
    fn a_noise_density_past_what_the_list_holds_plays_what_fits() {
        // 40 bands in half of 1024 partials hold 12 each: 13 and 16 play as 12.
        let audio = recording(&[(300.0, 0.4, 0.4)], &[(300.0, 0.4, 0.4)]);
        let played = |density: i64| {
            let (patch, _) = patch(Arc::clone(&audio), &[("noise density", SettingChange::Whole(density))]);
            render(&patch, CONFIG, &[24_000], &[pressed(0, 60)]).left
        };
        let twelve = played(12);
        for density in [13, 16] {
            assert_same_bits(&twelve, &played(density));
        }
    }

    #[test]
    fn noise_comes_back_as_noise_at_its_power() {
        // White noise, two seconds: played back, its power within 1.5 dB, and as much in each
        // hertz from 1 to 2 kHz as from 4 to 8 kHz, within a factor of two.
        let mut z: u64 = 0x2468_ace0;
        let wave: Vec<f32> = (0..96_000)
            .map(|_| {
                z ^= z << 13;
                z ^= z >> 7;
                z ^= z << 17;
                0.3 * ((z >> 40) as f32 / (1u64 << 23) as f32 - 1.0)
            })
            .collect();
        let audio = Arc::new(SampleAudio::new(vec![wave.clone(), wave.clone()], RATE, Some(60), None));
        let (patch, _) = patch(audio, &[]);
        let heard = render(&patch, CONFIG, &[96_000], &[pressed(0, 60)]).left;
        let power = |x: &[f32]| x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len() as f64;
        let (made, was) = (power(&heard[24_000..72_000]), power(&wave[24_000..72_000]));
        // White noise to half the rate, the critical bands reaching some 18.6 kHz of it.
        let db = 10.0 * (made / (was * 18_600.0 / 24_000.0)).log10();
        assert!(db.abs() < 1.5, "{db} dB from the noise's power");
        // Each hertz's share, by summing the levels of sines every 50 Hz across each band.
        let band = |low: f64, high: f64| {
            let steps = ((high - low) / 50.0) as usize;
            (0..steps).map(|k| level(&heard[24_000..33_600], low + 50.0 * k as f64).powi(2)).sum::<f64>() / steps as f64
        };
        let ratio = band(1000.0, 2000.0) / band(4000.0, 8000.0);
        assert!((0.5..2.0).contains(&ratio), "{ratio}");
    }

    /// The recording resynthesized as bins, into a render of 4096 partials.
    fn bins(audio: Arc<SampleAudio>) -> (Document, ModuleId) {
        let mut spec: Arc<dyn ModuleSpec> =
            Arc::new(Resynthesis::with(audio, SampleReference { name: "test".into(), ..SampleReference::default() }));
        spec = spec.with_setting("model", &SettingChange::Choice(1)).unwrap();
        let mut patch = Document::new();
        let source = patch.add_named(spec, "resynthesis".into());
        let renderer = patch.add(Render { partials: 4096, ..Render::default() });
        let output = patch.output();
        patch.connect(source.port(0), renderer.port(Render::PARTIALS)).unwrap();
        patch.connect(renderer.port(0), output.port(0)).unwrap();
        (patch, source)
    }

    #[test]
    fn as_bins_a_recording_comes_back_as_its_wave() {
        // Noise on the left and a chord on the right, at its own speed: each side the recording's
        // own wave, sample by sample.
        let mut z: u64 = 0x9e37_79b9;
        let left: Vec<f32> = (0..48_000)
            .map(|_| {
                z ^= z << 13;
                z ^= z >> 7;
                z ^= z << 17;
                0.3 * ((z >> 40) as f32 / (1u64 << 23) as f32 - 1.0)
            })
            .collect();
        let right: Vec<f32> = (0..48_000)
            .map(|n| {
                let t = n as f64 / RATE;
                [110.0, 440.0, 795.0, 3300.0].iter().map(|f| 0.2 * (std::f64::consts::TAU * f * t).sin()).sum::<f64>()
                    as f32
            })
            .collect();
        let audio = Arc::new(SampleAudio::new(vec![left.clone(), right.clone()], RATE, Some(60), None));
        let (patch, _) = bins(audio);
        let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 60)]);
        for (made, was, side) in [(&heard.left, &left, "left"), (&heard.right, &right, "right")] {
            let (a, b) = (&made[12_000..36_000], &was[12_000..36_000]);
            let dot: f64 = a.iter().zip(b).map(|(x, y)| f64::from(*x) * f64::from(*y)).sum();
            let size = |x: &[f32]| x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>().sqrt();
            let correlation = dot / (size(a) * size(b));
            let db = 20.0 * (size(a) / size(b)).log10();
            // White noise has 17 percent of its power above the render's ceiling of 20 kHz,
            // which caps its correlation at sqrt(0.83), 0.91, and its level at -0.8 dB.
            let (least, quietest) = if side == "left" { (0.88, -1.3) } else { (0.97, -0.5) };
            assert!(correlation > least && db > quietest && db < 0.5, "{side}: correlated {correlation}, {db} dB");
        }
    }

    #[test]
    fn as_bins_slowed_it_keeps_its_level_and_is_the_same_bits() {
        let right: Vec<f32> = (0..48_000)
            .map(|n| {
                let t = n as f64 / RATE;
                [220.0, 330.0, 990.0].iter().map(|f| 0.2 * (std::f64::consts::TAU * f * t).sin()).sum::<f64>() as f32
            })
            .collect();
        let audio = Arc::new(SampleAudio::new(vec![right.clone(), right.clone()], RATE, Some(60), None));
        let (mut patch, source) = bins(audio);
        patch.set_rest(source.port(Resynthesis::SPEED), 0.5).unwrap();
        let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 60)]);
        for f in [220.0, 330.0, 990.0] {
            let at = level(&heard.left[24_000..33_600], f);
            assert!((at - 0.2).abs() < 0.02, "{at} at {f}");
        }
        let played = [pressed(0, 60)];
        let whole = render(&patch, CONFIG, &[6000], &played);
        for blocks in [vec![1usize; 6000], vec![7, 64, 1000, 4929]] {
            assert_same_bits(&whole.left, &render(&patch, CONFIG, &blocks, &played).left);
        }
        let [left, _] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
        assert_same_bits(&whole.left, &left);
    }

    #[test]
    fn as_bins_moved_in_pitch_a_steady_sine_stays_one_sine() {
        // Two sines, one in a band and one on the crossover at 800 Hz, moved up four semitones:
        // each the one sine at its new pitch and level, all but a little of the power at them, as
        // the bins of each, and the two bands' halves of the one on the crossover, keep the phases
        // between them that make it one. Each bin to its peak alone, the locking before, left the
        // one on the crossover 1.5 dB quiet.
        let wave: Vec<f32> = (0..48_000)
            .map(|n| {
                let t = n as f64 / RATE;
                [440.0, 800.0].iter().map(|f| 0.2 * (std::f64::consts::TAU * f * t).sin()).sum::<f64>() as f32
            })
            .collect();
        let audio = Arc::new(SampleAudio::new(vec![wave.clone(), wave], RATE, Some(60), None));
        let (patch, _) = bins(audio);
        let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 64)]);
        let part = &heard.left[12_000..36_000];
        let ratio = 2f64.powf(4.0 / 12.0);
        let mut at_them = 0.0;
        for f in [440.0 * ratio, 800.0 * ratio] {
            let at = level(part, f);
            assert!((at - 0.2).abs() < 0.02, "{at} at {f}");
            at_them += at * at / 2.0;
        }
        let all = part.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / part.len() as f64;
        assert!(at_them / all > 0.98, "{} of the power at the sines", at_them / all);
        let played = [pressed(0, 64)];
        let whole = render(&patch, CONFIG, &[6000], &played);
        assert_same_bits(&whole.left, &render(&patch, CONFIG, &[7, 64, 1000, 4929], &played).left);
    }

    #[test]
    fn as_bins_a_note_after_one_let_go_is_the_first_again() {
        // A chord with a gap at 0.2 s, at half speed, where the bins keep the phases they were
        // born with: its tracks are born again after the gap, well into the first note. Played
        // again on the same voice, once the first has ended or while it rings, the second note is
        // the first again; its sines are not the first's, born by the first's clock, sounding on.
        let wave: Vec<f32> = (0..48_000)
            .map(|n| {
                let t = n as f64 / RATE;
                if (0.2..0.3).contains(&t) {
                    return 0.0;
                }
                [110.0, 440.0, 795.0, 3300.0].iter().map(|f| 0.2 * (std::f64::consts::TAU * f * t).sin()).sum::<f64>()
                    as f32
            })
            .collect();
        let audio = Arc::new(SampleAudio::new(vec![wave.clone(), wave], RATE, Some(60), None));
        for reuse in [false, true] {
            let mut spec: Arc<dyn ModuleSpec> = Arc::new(Resynthesis::with(
                audio.clone(),
                SampleReference { name: "test".into(), ..SampleReference::default() },
            ));
            spec = spec.with_setting("model", &SettingChange::Choice(1)).unwrap();
            let mut patch = Document::new();
            let source = patch.add_named(spec, "resynthesis".into());
            patch.set_rest(source.port(Resynthesis::SPEED), 0.5).unwrap();
            let renderer = patch.add(Render { partials: 4096, ..Render::default() });
            let output = patch.output();
            patch.connect(renderer.port(0), output.port(0)).unwrap();
            if reuse {
                // Envelopes hold the voice through a release of a second, and the key played
                // again takes it while it rings.
                let envelopes = patch.add(calmsynth_engine::modules::Envelopes::default());
                for (port, rest) in [(1, 0.0), (3, 1.0), (4, 1.0), (6, 1.0)] {
                    patch.set_rest(envelopes.port(port), rest).unwrap();
                }
                patch.connect(source.port(0), envelopes.port(0)).unwrap();
                patch.connect(envelopes.port(0), renderer.port(Render::PARTIALS)).unwrap();
                patch.set_polyphony(calmsynth_engine::polyphony::Polyphony::Poly(1)).unwrap();
                let note = patch.group_note(None).unwrap();
                let changed = patch
                    .module(note)
                    .unwrap()
                    .with_setting("reuse old voice if key is played again", &SettingChange::Switch(true))
                    .unwrap();
                patch.replace(note, changed).unwrap();
            } else {
                patch.connect(source.port(0), renderer.port(Render::PARTIALS)).unwrap();
            }
            // One voice, so the second note is played by the voice that played the first.
            patch.set_voices(1).unwrap();
            let again = 40_000;
            let released =
                calmsynth_engine::Event { at: again, played: calmsynth_engine::Played::Released { key: 60 } };
            let played = [pressed(0, 60), released, pressed(again, 60)];
            let heard = render(&patch, CONFIG, &[80_000], &played).left;
            // From a tenth of a second in, the first note's sines faded and the envelope steady.
            let (first, second) = (&heard[4_800..again], &heard[again + 4_800..]);
            let worst = first.iter().zip(second).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
            // Carried on, the clock runs on from the first note, which rounds a little differently.
            assert!(worst < 5e-3, "reusing {reuse}: the second note strays {worst} from the first");
        }
    }

    #[test]
    fn slowed_with_attacks_it_keeps_the_speed_s_time() {
        // Clicks every 250 ms over a tone that goes from 1 to 2 kHz at 1.5 s: at half speed, six
        // attacks played at their own speed before the change would bring it 120 ms early, but
        // caught up after each, the change is heard at 3 s.
        let wave: Vec<f32> = (0..96_000)
            .map(|n| {
                let t = n as f64 / RATE;
                let tone = if t < 1.5 { 1000.0 } else { 2000.0 };
                let click = if n % 12_000 < 48 { 0.8 * (1.0 - (n % 12_000) as f64 / 48.0) } else { 0.0 };
                (0.3 * (std::f64::consts::TAU * tone * t).sin() + click) as f32
            })
            .collect();
        let audio = Arc::new(SampleAudio::new(vec![wave.clone(), wave], RATE, Some(60), None));
        let (mut patch, source) = patch(audio, &[("noise density", SettingChange::Whole(0))]);
        patch.set_rest(source.port(Resynthesis::SPEED), 0.5).unwrap();
        let heard = render(&patch, CONFIG, &[168_000], &[pressed(0, 60)]).left;
        // Where 2 kHz first outweighs 1 kHz, in 10 ms steps.
        let change = (250..340)
            .map(|k| k * 480)
            .find(|&at| level(&heard[at..at + 480], 2000.0) > level(&heard[at..at + 480], 1000.0))
            .expect("the change");
        let seconds = change as f64 / RATE;
        assert!((seconds - 3.0).abs() < 0.04, "the change heard at {seconds} s");
    }

    #[test]
    fn resynthesis_is_the_same_bits_in_any_blocks_and_as_the_reference() {
        let audio = recording(&[(300.0, 0.4, 0.2), (1250.0, 0.3, 0.3)], &[(450.0, 0.2, 0.4)]);
        let (mut patch, source) = patch(audio, &[]);
        patch.set_rest(source.port(Resynthesis::POSITION), 0.4).unwrap();
        let played = [pressed(0, 64)];
        let whole = render(&patch, CONFIG, &[6000], &played);
        for blocks in [vec![1usize; 6000], vec![7, 64, 1000, 4929]] {
            let cut = render(&patch, CONFIG, &blocks, &played);
            assert_same_bits(&whole.left, &cut.left);
            assert_same_bits(&whole.right, &cut.right);
        }
        let [left, right] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
        assert_same_bits(&whole.left, &left);
        assert_same_bits(&whole.right, &right);
    }
}

#[test]
fn a_stack_skips_partials_none_of_whose_copies_can_sound() {
    use calmsynth_engine::modules::PartialStack;
    use calmsynth_engine::settings::SettingChange;
    // A saw whose partials fall as they go, partial n at (1025 - n) times the pitch: at C3, the
    // first 841 are above half the rate. Two copies of each leave room for 512, so without
    // skipping every one kept is silent, and with it the 183 that sound are kept.
    let rms = |skip: bool| {
        let stack = PartialStack::default().with_setting("copies", &SettingChange::Whole(2)).unwrap();
        let stack = stack.with_setting("skip unheard", &SettingChange::Switch(skip)).unwrap();
        let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Saw, 1024), vec![stack]);
        let source = patch.modules().find(|(_, spec)| spec.name() == "harmonics").unwrap().0;
        let table: Arc<[f32]> = (1..=1024).map(|n| (1025 - n) as f32).collect();
        let falling = patch
            .module(source)
            .unwrap()
            .with_setting("ratio formula", &SettingChange::Formula(table, "1025 - n".into()))
            .unwrap();
        patch.replace(source, falling).unwrap();
        patch.set_rest(ids[0].port(PartialStack::DETUNE), 0.0).unwrap();
        let heard = render(&patch, CONFIG, &[9600], &[pressed(0, 48)]);
        (heard.left[4800..].iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / 4800.0).sqrt()
    };
    let (kept, lost) = (rms(true), rms(false));
    assert!(kept > 1e-3 && lost < 1e-6, "{kept} skipping, {lost} not");
}

mod phase_loudest_lag {
    use std::sync::Arc;

    use calmsynth_engine::ModuleSpec;
    use calmsynth_engine::modules::{HarmonicShape, Harmonics, Lag, Loudest, Phase};
    use calmsynth_engine::settings::SettingChange;
    use calmsynth_render::render;
    use calmsynth_testing::assert_same_bits;
    use calmsynth_testing::reference::render_one_sample_at_a_time;

    use super::{CONFIG, harmonic_levels, level, pressed, saw, through};

    /// The peak of 64 harmonics of one level at A3 with every phase set so, after the first frames.
    fn peak(phasing: &str) -> f32 {
        let phase = Phase::default().with_setting(
            "phasing",
            &SettingChange::Choice(match phasing {
                "zero" => 0,
                _ => 3,
            }),
        );
        let (mut patch, _) = through(Harmonics::of(HarmonicShape::Formula, 64), vec![phase.unwrap()]);
        let source = patch.modules().find(|(_, spec)| spec.name() == "harmonics").unwrap().0;
        let flat: Arc<[f32]> = vec![0.05; 1024].into();
        let flat =
            patch.module(source).unwrap().with_setting("level formula", &SettingChange::Formula(flat, "0.05".into()));
        patch.replace(source, flat.unwrap()).unwrap();
        let heard = render(&patch, CONFIG, &[9600], &[pressed(0, 57)]);
        heard.left[4800..].iter().fold(0.0f32, |a, &b| a.max(b.abs()))
    }

    #[test]
    fn schroeder_s_phases_keep_the_peak_low_and_the_levels_as_they_were() {
        let (zero, schroeder) = (peak("zero"), peak("Schroeder's"));
        assert!(schroeder < 0.6 * zero, "{schroeder} against {zero}");
        let phase = Phase::default();
        let [left, _] = harmonic_levels(8, vec![Arc::new(phase)], &[]);
        for (n, &heard) in left.iter().enumerate() {
            assert!((heard - saw(n + 1)).abs() < 3e-3, "harmonic {} at {heard}", n + 1);
        }
    }

    #[test]
    fn the_loudest_keeps_so_many_and_those_within_so_far() {
        // Port 1 is the count, port 2 how far below the loudest.
        let [left, _] = harmonic_levels(8, vec![Arc::new(Loudest::default())], &[(0, 1, 3.0), (0, 2, 120.0)]);
        for (n, &heard) in left.iter().enumerate() {
            let expected = if n < 3 { saw(n + 1) } else { 0.0 };
            assert!((heard - expected).abs() < 3e-3, "harmonic {} at {heard}", n + 1);
        }
        let [left, _] = harmonic_levels(8, vec![Arc::new(Loudest::default())], &[(0, 1, 100.0), (0, 2, 7.0)]);
        for (n, &heard) in left.iter().enumerate() {
            let expected = if n < 2 { saw(n + 1) } else { 0.0 };
            assert!((heard - expected).abs() < 3e-3, "harmonic {} at {heard}", n + 1);
        }
    }

    #[test]
    fn the_lag_rises_at_its_attack_and_holds_still() {
        // A sine at A3 through a lag of 0.15 s attack, from a tenth of a second in to two
        // tenths; with no attack, at its level; held from the start, never heard.
        let sine = |attack: f32, hold: f32| {
            let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), vec![Arc::new(Lag::default())]);
            patch.set_rest(ids[0].port(Lag::ATTACK), attack).unwrap();
            patch.set_rest(ids[0].port(Lag::HOLD), hold).unwrap();
            let heard = render(&patch, CONFIG, &[9600], &[pressed(0, 57)]);
            level(&heard.left[4800..9600], 220.0)
        };
        let (slow, quick, held) = (sine(0.15, 0.0), sine(0.0, 0.0), sine(0.0, 1.0));
        // The attack is a time constant: 1 - e^(-t / attack), 0.625 on average over that tenth.
        assert!((slow - 0.625).abs() < 0.02 && (quick - 1.0).abs() < 3e-3 && held < 1e-6, "{slow}, {quick}, {held}");
    }

    #[test]
    fn the_phase_the_loudest_and_the_lag_are_the_same_bits_in_any_blocks_and_as_the_reference() {
        let modules: Vec<Arc<dyn ModuleSpec>> =
            vec![Arc::new(Phase::default()), Arc::new(Loudest::default()), Arc::new(Lag::default())];
        let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Saw, 128), modules);
        patch.set_rest(ids[1].port(1), 20.0).unwrap();
        patch.set_rest(ids[2].port(Lag::ATTACK), 0.02).unwrap();
        let played = [pressed(0, 57), pressed(3000, 62)];
        let whole = render(&patch, CONFIG, &[6000], &played);
        for blocks in [vec![1usize; 6000], vec![7, 64, 1000, 4929]] {
            let cut = render(&patch, CONFIG, &blocks, &played);
            assert_same_bits(&whole.left, &cut.left);
        }
        let [left, _] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
        assert_same_bits(&whole.left, &left);
    }
}

mod magnet {
    use std::sync::Arc;

    use calmsynth_engine::ModuleSpec;
    use calmsynth_engine::modules::{HarmonicShape, Harmonics, Magnet};
    use calmsynth_engine::settings::SettingChange;
    use calmsynth_render::render;
    use calmsynth_testing::assert_same_bits;
    use calmsynth_testing::reference::render_one_sample_at_a_time;

    use super::{CONFIG, level, pressed, saw, through};

    /// A saw of 8 at A3 drawn to these targets at this strength, the run from half a second on.
    fn drawn(targets: &str, strength: f32, normalize: bool) -> Vec<f32> {
        let magnet = Magnet::default().with_setting("targets", &SettingChange::Text(targets.into())).unwrap();
        let magnet = magnet.with_setting("normalize", &SettingChange::Switch(normalize)).unwrap();
        let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Saw, 8), vec![magnet]);
        patch.set_rest(ids[0].port(Magnet::STRENGTH), strength).unwrap();
        let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
        heard.left[24_000..].to_vec()
    }

    #[test]
    fn octaves_draw_each_harmonic_to_the_nearest_in_pitch_and_fuse_them() {
        // 220 Hz in every octave: harmonic 3, 660 Hz, is nearer 880 than 440 in pitch, as is 5;
        // 6 and 7 go to 1760. Fused, each octave is one partial at its harmonics' power.
        let heard = drawn("0s, every 12s", 1.0, true);
        let power = |ns: &[usize]| ns.iter().map(|&n| saw(n) * saw(n)).sum::<f64>().sqrt();
        for (hertz, ns) in [(220.0, &[1][..]), (440.0, &[2][..]), (880.0, &[3, 4, 5][..]), (1760.0, &[6, 7, 8][..])] {
            let at = level(&heard, hertz);
            assert!((at - power(ns)).abs() < 3e-3, "{at} at {hertz} where {} was expected", power(ns));
        }
        for hertz in [660.0, 1100.0, 1320.0, 1540.0] {
            assert!(level(&heard, hertz) < 1e-3, "something left at {hertz}");
        }
    }

    #[test]
    fn at_no_strength_nothing_moves_and_a_target_in_hertz_stays_put() {
        let heard = drawn("0s, every 12s", 0.0, true);
        for n in 1..=8 {
            assert!((level(&heard, 220.0 * n as f64) - saw(n)).abs() < 3e-3, "harmonic {n}");
        }
        let heard = drawn("1000h", 1.0, true);
        let all = (1..=8).map(|n| saw(n) * saw(n)).sum::<f64>().sqrt();
        assert!((level(&heard, 1000.0) - all).abs() < 3e-3);
    }

    #[test]
    fn the_magnet_is_the_same_bits_in_any_blocks_and_as_the_reference() {
        let magnet: Arc<dyn ModuleSpec> = Arc::new(Magnet::default());
        let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Saw, 64), vec![magnet]);
        patch.set_rest(ids[0].port(Magnet::STRENGTH), 0.95).unwrap();
        patch.set_rest(ids[0].port(Magnet::REACH), 3.0).unwrap();
        let played = [pressed(0, 57), pressed(3000, 62)];
        let whole = render(&patch, CONFIG, &[6000], &played);
        for blocks in [vec![1usize; 6000], vec![7, 64, 1000, 4929]] {
            let cut = render(&patch, CONFIG, &blocks, &played);
            assert_same_bits(&whole.left, &cut.left);
        }
        let [left, _] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
        assert_same_bits(&whole.left, &left);
    }
}

mod excitable {
    use calmsynth_engine::modules::{ExcitableMorph, HarmonicShape, Harmonics, Render};
    use calmsynth_engine::settings::SettingChange;
    use calmsynth_engine::{Document, ModuleId};
    use calmsynth_render::render;
    use calmsynth_testing::assert_same_bits;
    use calmsynth_testing::reference::render_one_sample_at_a_time;

    use super::{CONFIG, level, pressed, saw};

    /// Harmonics of a formula's levels, `levels` of them, at the note.
    fn levels(patch: &mut Document, levels: &[f32]) -> ModuleId {
        let source = patch.add(Harmonics::of(HarmonicShape::Formula, levels.len()));
        let mut table = vec![0.0; 1024];
        table[..levels.len()].copy_from_slice(levels);
        let changed = patch
            .module(source)
            .unwrap()
            .with_setting("level formula", &SettingChange::Formula(table.into(), "test".into()));
        patch.replace(source, changed.unwrap()).unwrap();
        source
    }

    /// A saw into a and a square into b; a sine as least excited and two harmonics of one level as
    /// most; the probe's harmonic 2 at `second`. The patch, the morph, and the probe.
    fn morph(second: Option<f32>, excitement_out: bool) -> Document {
        let mut patch = Document::new();
        let morph = patch.add(ExcitableMorph::default());
        let a = patch.add(Harmonics::of(HarmonicShape::Saw, 8));
        let b = patch.add(Harmonics::of(HarmonicShape::Square, 8));
        let least = levels(&mut patch, &[1.0]);
        let most = levels(&mut patch, &[1.0, 1.0]);
        for (from, to) in [
            (a, ExcitableMorph::A),
            (b, ExcitableMorph::B),
            (least, ExcitableMorph::LEAST),
            (most, ExcitableMorph::MOST),
        ] {
            patch.connect(from.port(0), morph.port(to)).unwrap();
        }
        if let Some(second) = second {
            let probe = levels(&mut patch, &[1.0, second]);
            patch.connect(probe.port(0), morph.port(ExcitableMorph::PROBE)).unwrap();
        }
        patch.set_rest(morph.port(ExcitableMorph::SMOOTHING), 0.0).unwrap();
        let output = patch.output();
        if excitement_out {
            patch.connect(morph.port(ExcitableMorph::EXCITEMENT), output.port(0)).unwrap();
        } else {
            let renderer = patch.add(Render::default());
            patch.connect(morph.port(0), renderer.port(Render::PARTIALS)).unwrap();
            patch.connect(renderer.port(0), output.port(0)).unwrap();
        }
        patch
    }

    #[test]
    fn excitement_is_how_far_the_probe_is_from_least_to_most() {
        // The probe's second harmonic at -30 dB is 30 dB from each: halfway. At 0 dB it is most
        // excited. With nothing in the probe, a, a saw, is measured: harmonic k at -20 log k dB,
        // its second 6 dB from most's and 54 from least's, and the rest as far from both, each
        // against the floor of -60.
        let db = |k: f64| -20.0 * k.log10();
        let rest: f64 = (3..=8).map(|k| (db(k as f64) + 60.0).powi(2)).sum();
        let (to_least, to_most) = (((db(2.0) + 60.0).powi(2) + rest).sqrt(), (db(2.0).powi(2) + rest).sqrt());
        let saw = (to_least / (to_least + to_most)) as f32;
        for (second, expected) in [(Some(10f32.powf(-1.5)), 0.5), (Some(1.0), 1.0), (None, saw)] {
            let heard = render(&morph(second, true), CONFIG, &[960], &[pressed(0, 57)]);
            let excitement = heard.left[900];
            assert!((excitement - expected).abs() < 2e-3, "{excitement} where {expected} was expected");
        }
    }

    #[test]
    fn least_excited_is_a_and_most_is_b() {
        let tiny = 1e-4; // as good as none: 80 dB down, under the floor
        let heard = render(&morph(Some(tiny), false), CONFIG, &[48_000], &[pressed(0, 57)]);
        for n in 1..=4 {
            assert!((level(&heard.left[24_000..], 220.0 * n as f64) - saw(n)).abs() < 3e-3, "a's harmonic {n}");
        }
        let heard = render(&morph(Some(1.0), false), CONFIG, &[48_000], &[pressed(0, 57)]);
        let square = |n: usize| if n % 2 == 1 { 4.0 / std::f64::consts::PI / n as f64 } else { 0.0 };
        for n in 1..=4 {
            assert!((level(&heard.left[24_000..], 220.0 * n as f64) - square(n)).abs() < 3e-3, "b's harmonic {n}");
        }
    }

    #[test]
    fn halfway_between_spectra_with_nothing_in_common_the_power_is_kept() {
        // a, the fundamental alone, and b, harmonic 2 alone, at right angles: halfway along the
        // great circle each is at sin 45 degrees, 0.707, where a line would leave each at 0.5.
        let mut patch = Document::new();
        let morph = patch.add(ExcitableMorph::default());
        let a = levels(&mut patch, &[1.0]);
        let b = levels(&mut patch, &[0.0, 1.0]);
        let least = levels(&mut patch, &[1.0]);
        let most = levels(&mut patch, &[1.0, 1.0]);
        let probe = levels(&mut patch, &[1.0, 10f32.powf(-1.5)]);
        for (from, to) in [
            (a, ExcitableMorph::A),
            (b, ExcitableMorph::B),
            (least, ExcitableMorph::LEAST),
            (most, ExcitableMorph::MOST),
            (probe, ExcitableMorph::PROBE),
        ] {
            patch.connect(from.port(0), morph.port(to)).unwrap();
        }
        let renderer = patch.add(Render::default());
        let output = patch.output();
        patch.connect(morph.port(0), renderer.port(Render::PARTIALS)).unwrap();
        patch.connect(renderer.port(0), output.port(0)).unwrap();
        let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
        for hertz in [220.0, 440.0] {
            let at = level(&heard.left[24_000..], hertz);
            assert!((at - std::f64::consts::FRAC_1_SQRT_2).abs() < 3e-3, "{at} at {hertz}");
        }
    }

    #[test]
    fn the_excitable_morph_is_the_same_bits_in_any_blocks_and_as_the_reference() {
        let mut patch = morph(Some(0.1), false);
        let id = patch.modules().find(|(_, spec)| spec.name() == "auto morph").unwrap().0;
        patch.set_rest(id.port(ExcitableMorph::SMOOTHING), 0.05).unwrap();
        let played = [pressed(0, 57), pressed(3000, 62)];
        let whole = render(&patch, CONFIG, &[6000], &played);
        for blocks in [vec![1usize; 6000], vec![7, 64, 1000, 4929]] {
            let cut = render(&patch, CONFIG, &blocks, &played);
            assert_same_bits(&whole.left, &cut.left);
        }
        let [left, _] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
        assert_same_bits(&whole.left, &left);
    }
}

mod sync_and_saturator {
    use std::sync::Arc;

    use calmsynth_engine::modules::{HarmonicShape, Harmonics, Render, Saturator, SyncPartials};
    use calmsynth_engine::settings::SettingChange;
    use calmsynth_engine::{Document, ModuleSpec};
    use calmsynth_render::render;
    use calmsynth_testing::assert_same_bits;
    use calmsynth_testing::reference::render_one_sample_at_a_time;

    use super::{CONFIG, level, pressed, saw, through};

    /// A sync at a ratio, at A3, into the render: the run from half a second on.
    fn synced(shape: usize, ratio: f32) -> Vec<f32> {
        let mut patch = Document::new();
        let sync = SyncPartials::default().with_setting("shape", &SettingChange::Choice(shape)).unwrap();
        let source = patch.add_named(sync, "sync".into());
        let renderer = patch.add(Render::default());
        let output = patch.output();
        patch.connect(source.port(0), renderer.port(Render::PARTIALS)).unwrap();
        patch.connect(renderer.port(0), output.port(0)).unwrap();
        patch.set_rest(source.port(SyncPartials::RATIO), ratio).unwrap();
        render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]).left[24_000..].to_vec()
    }

    #[test]
    fn a_saw_synced_at_a_whole_ratio_is_a_saw_that_many_times_higher() {
        // Ratio 1 is the saw itself, and 2 a saw an octave up: its odd harmonics absent.
        let one = synced(2, 1.0);
        for n in 1..=6 {
            assert!((level(&one, 220.0 * n as f64) - saw(n)).abs() < 3e-3, "ratio 1, harmonic {n}");
        }
        let two = synced(2, 2.0);
        for n in 1..=6 {
            let expected = if n % 2 == 0 { saw(n / 2) } else { 0.0 };
            assert!((level(&two, 220.0 * n as f64) - expected).abs() < 3e-3, "ratio 2, harmonic {n}");
        }
    }

    #[test]
    fn a_sine_synced_at_one_and_a_half_is_its_series_worked_on_the_wave() {
        // sin(3 pi t) over a period, begun again at each: its harmonics by a long sum on the wave.
        let heard = synced(0, 1.5);
        let steps = 1 << 16;
        for n in 1..=5 {
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for j in 0..steps {
                let t = (j as f64 + 0.5) / steps as f64;
                let x = (std::f64::consts::TAU * 1.5 * t).sin();
                re += x * (std::f64::consts::TAU * n as f64 * t).cos();
                im += x * (std::f64::consts::TAU * n as f64 * t).sin();
            }
            let expected = 2.0 * re.hypot(im) / steps as f64;
            let at = level(&heard, 220.0 * n as f64);
            assert!((at - expected).abs() < 3e-3, "harmonic {n}: {at} where {expected}");
        }
    }

    #[test]
    fn the_saturator_of_a_sine_is_its_shape_s_series_and_passes_the_rest() {
        // A sine of 1 hard clipped at a drive of 6 dB: twice a sine, held at 1, its odd harmonics
        // as a long sum on the wave says.
        let saturator = Saturator::default().with_setting("shape", &SettingChange::Choice(1)).unwrap();
        let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), vec![saturator]);
        patch.set_rest(ids[0].port(Saturator::DRIVE), 20.0 * 2f32.log10()).unwrap();
        let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]).left[24_000..].to_vec();
        let steps = 1 << 16;
        for n in 1..=7 {
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for j in 0..steps {
                let t = (j as f64 + 0.5) / steps as f64;
                let x = (2.0 * (std::f64::consts::TAU * t).sin()).clamp(-1.0, 1.0);
                re += x * (std::f64::consts::TAU * n as f64 * t).cos();
                im += x * (std::f64::consts::TAU * n as f64 * t).sin();
            }
            let expected = 2.0 * re.hypot(im) / steps as f64;
            let at = level(&heard, 220.0 * n as f64);
            assert!((at - expected).abs() < 3e-3, "harmonic {n}: {at} where {expected}");
        }
    }

    #[test]
    fn the_saturator_chosen_by_frequency_distorts_a_song_s_bass_alone() {
        // A bass at 55 Hz and a tone at 1 kHz, resynthesized as bins, the saturator hard clipping
        // only 30 to 120 Hz: the bass gains its odd harmonics, and the tone, though no harmonic
        // of the bass, passes whole and makes none of its own.
        use calmsynth_engine::modules::Resynthesis;
        use calmsynth_engine::samples::{SampleAudio, SampleReference};
        let wave: Vec<f32> = (0..48_000)
            .map(|n| {
                let t = n as f64 / 48_000.0;
                (0.4 * (std::f64::consts::TAU * 55.0 * t).sin() + 0.2 * (std::f64::consts::TAU * 1000.0 * t).sin())
                    as f32
            })
            .collect();
        let audio = Arc::new(SampleAudio::new(vec![wave.clone(), wave], 48_000.0, Some(60), None));
        let source = Resynthesis::with(audio, SampleReference { name: "test".into(), ..SampleReference::default() })
            .with_setting("model", &SettingChange::Choice(1))
            .unwrap();
        let saturator = Saturator::default()
            .with_setting("shape", &SettingChange::Choice(1))
            .unwrap()
            .with_setting("choose", &SettingChange::Choice(2))
            .unwrap();
        let mut patch = calmsynth_engine::Document::new();
        let source = patch.add_named(source, "resynthesis".into());
        let shaper = patch.add_named(saturator, "saturator".into());
        let renderer = patch.add(Render { partials: 8192, ..Render::default() });
        let output = patch.output();
        patch.connect(source.port(0), shaper.port(0)).unwrap();
        patch.connect(shaper.port(0), renderer.port(Render::PARTIALS)).unwrap();
        patch.connect(renderer.port(0), output.port(0)).unwrap();
        patch.set_rest(shaper.port(Saturator::DRIVE), 20.0).unwrap();
        for (port, rest) in [(5, 30.0), (6, 120.0), (7, 0.0)] {
            patch.set_rest(shaper.port(port), rest).unwrap();
        }
        let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 60)]).left[12_000..36_000].to_vec();
        let (third, tone, tone_third) = (level(&heard, 165.0), level(&heard, 1000.0), level(&heard, 3000.0));
        assert!(third > 0.1 && (tone - 0.2).abs() < 0.02 && tone_third < 1e-3, "{third} {tone} {tone_third}");
    }

    #[test]
    fn sync_and_the_saturator_are_the_same_bits_in_any_blocks_and_as_the_reference() {
        let saturator: Arc<dyn ModuleSpec> = Arc::new(Saturator::default());
        let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Saw, 64), vec![saturator]);
        patch.set_rest(ids[0].port(Saturator::DRIVE), 12.0).unwrap();
        let sync = patch.add(SyncPartials::default());
        let render_id = patch.modules().find(|(_, spec)| spec.name() == "render").unwrap().0;
        patch.connect(sync.port(0), render_id.port(Render::PARTIALS)).unwrap();
        patch.set_rest(sync.port(SyncPartials::RATIO), 3.3).unwrap();
        let played = [pressed(0, 57), pressed(3000, 62)];
        let whole = render(&patch, CONFIG, &[6000], &played);
        for blocks in [vec![1usize; 6000], vec![7, 64, 1000, 4929]] {
            let cut = render(&patch, CONFIG, &blocks, &played);
            assert_same_bits(&whole.left, &cut.left);
        }
        let [left, _] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
        assert_same_bits(&whole.left, &left);
    }
}

mod spectral_delay {
    use std::sync::Arc;

    use calmsynth_engine::modules::{Envelopes, HarmonicShape, Harmonics, SpectralDelay};
    use calmsynth_engine::{Event, ModuleSpec, Played};
    use calmsynth_render::render;
    use calmsynth_testing::assert_same_bits;
    use calmsynth_testing::reference::render_one_sample_at_a_time;

    use super::{CONFIG, level, pressed, through};

    /// A tenth of a second of a sine at A3 through the delay, its time at 1 kHz `time`, `tilt`,
    /// and `feedback`, the echoes at full level.
    fn echoed(time: f32, tilt: f32, feedback: f32) -> Vec<f32> {
        echoed_with(SpectralDelay::default(), time, tilt, feedback, 1.0)
    }

    fn echoed_with(spec: SpectralDelay, time: f32, tilt: f32, feedback: f32, mix: f32) -> Vec<f32> {
        let modules: Vec<Arc<dyn ModuleSpec>> = vec![Arc::new(Envelopes::default()), Arc::new(spec)];
        let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), modules);
        // The envelopes: a sustain of 1 and a release of a hundredth, the same at every pitch.
        for (port, rest) in [(3, 1.0), (4, 0.01), (5, 220.0), (6, 1.0)] {
            patch.set_rest(ids[0].port(port), rest).unwrap();
        }
        for (port, rest) in [
            (SpectralDelay::TIME, time),
            (SpectralDelay::TILT, tilt),
            (SpectralDelay::FEEDBACK, feedback),
            (SpectralDelay::MIX, mix),
        ] {
            patch.set_rest(ids[1].port(port), rest).unwrap();
        }
        let played = [pressed(0, 57), Event { at: 4800, played: Played::Released { key: 57 } }];
        render(&patch, CONFIG, &[48_000], &played).left.to_vec()
    }

    /// The level at 220 Hz from `from` to `to` seconds.
    fn at(heard: &[f32], from: f64, to: f64) -> f64 {
        level(&heard[(from * 48_000.0) as usize..(to * 48_000.0) as usize], 220.0)
    }

    #[test]
    fn a_partial_echoes_after_its_time_and_again_at_the_feedback() {
        let heard = echoed(0.3, 0.0, 0.5);
        let (gap, first, between, second) =
            (at(&heard, 0.15, 0.25), at(&heard, 0.32, 0.38), at(&heard, 0.45, 0.55), at(&heard, 0.62, 0.68));
        assert!(
            gap < 1e-3 && (first - 1.0).abs() < 0.01 && between < 1e-3 && (second - 0.5).abs() < 0.01,
            "{gap} {first} {between} {second}"
        );
    }

    #[test]
    fn the_tilt_moves_the_time_by_frequency() {
        // 220 Hz is log2(0.22) octaves from 1 kHz: a tilt of 1 makes its time 0.22 as long.
        let heard = echoed(0.5, 1.0, 0.0);
        assert!((at(&heard, 0.12, 0.2) - 1.0).abs() < 0.01 && at(&heard, 0.3, 0.45) < 1e-3);
    }

    #[test]
    fn dry_at_the_time_the_sound_comes_at_the_time_once_and_sooner_echoes_lead_up_to_it() {
        let at_time = SpectralDelay { dry_at_time: true, ..SpectralDelay::default() };
        // No echoes: the sine at 0.3 s and not before, once despite the feedback.
        let heard = echoed_with(at_time, 0.3, 0.0, 0.5, 0.0);
        let (now, then, again) = (at(&heard, 0.02, 0.08), at(&heard, 0.32, 0.38), at(&heard, 0.62, 0.68));
        assert!(now < 1e-4 && (then - 1.0).abs() < 0.01 && again < 1e-3, "{now} {then} {again}");
        // A tilt of 1: the echo at 220 Hz at 0.11 s, before the sound at 0.5.
        let heard = echoed_with(at_time, 0.5, 1.0, 0.0, 1.0);
        let (now, echo, between, sound) =
            (at(&heard, 0.02, 0.08), at(&heard, 0.12, 0.2), at(&heard, 0.3, 0.45), at(&heard, 0.52, 0.58));
        assert!(
            now < 1e-4 && (echo - 1.0).abs() < 0.01 && between < 1e-3 && (sound - 1.0).abs() < 0.01,
            "{now} {echo} {between} {sound}"
        );
    }

    #[test]
    fn a_source_giving_on_after_its_key_is_cut_there_and_its_echoes_ring_out() {
        // A sine with no envelope, which gives on for as long as it is asked: once its key is up
        // the delay hears no more of it, echoes what came before, and lets the voice go.
        let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), vec![Arc::new(SpectralDelay::default())]);
        for (port, rest) in [
            (SpectralDelay::TIME, 0.3),
            (SpectralDelay::TILT, 0.0),
            (SpectralDelay::FEEDBACK, 0.0),
            (SpectralDelay::MIX, 1.0),
        ] {
            patch.set_rest(ids[0].port(port), rest).unwrap();
        }
        let played = [pressed(0, 57), Event { at: 4800, played: Played::Released { key: 57 } }];
        let heard = render(&patch, CONFIG, &[48_000 * 4], &played).left.to_vec();
        let (dry, after, echo) = (at(&heard, 0.02, 0.08), at(&heard, 0.15, 0.25), at(&heard, 0.32, 0.38));
        assert!((dry - 1.0).abs() < 0.01 && after < 1e-3 && (echo - 1.0).abs() < 0.01, "{dry} {after} {echo}");
        assert!(heard[48_000 * 3..].iter().all(|&s| s == 0.0), "the voice is let go");
    }

    #[test]
    fn the_spectral_delay_is_the_same_bits_in_any_blocks_and_as_the_reference() {
        for dry_at_time in [false, true] {
            let modules: Vec<Arc<dyn ModuleSpec>> =
                vec![Arc::new(SpectralDelay { dry_at_time, ..SpectralDelay::default() })];
            let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Saw, 32), modules);
            patch.set_rest(ids[0].port(SpectralDelay::TIME), 0.03).unwrap();
            let played = [pressed(0, 57), pressed(3000, 62)];
            let whole = render(&patch, CONFIG, &[6000], &played);
            for blocks in [vec![1usize; 6000], vec![7, 64, 1000, 4929]] {
                let cut = render(&patch, CONFIG, &blocks, &played);
                assert_same_bits(&whole.left, &cut.left);
            }
            let [left, _] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
            assert_same_bits(&whole.left, &left);
        }
    }
}

mod other_spectral_delay {
    use std::sync::Arc;

    use calmsynth_engine::modules::{Envelopes, HarmonicShape, Harmonics, OtherSpectralDelay, Render, Resynthesis};
    use calmsynth_engine::samples::{SampleAudio, SampleReference};
    use calmsynth_engine::settings::SettingChange;
    use calmsynth_engine::{Document, Event, ModuleSpec, Played};
    use calmsynth_render::render;
    use calmsynth_testing::assert_same_bits;
    use calmsynth_testing::reference::render_one_sample_at_a_time;

    use super::{CONFIG, RATE, level, pressed, through};

    /// A sine at A3 through the delay, its key let go at `off` seconds, the delay's rests set.
    fn delayed(spec: OtherSpectralDelay, rests: &[(usize, f32)], off: f64) -> Vec<f32> {
        let modules: Vec<Arc<dyn ModuleSpec>> = vec![Arc::new(Envelopes::default()), Arc::new(spec)];
        let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), modules);
        // The envelopes: a sustain of 1 and a release of a hundredth, the same at every pitch.
        for (port, rest) in [(3, 1.0), (4, 0.01), (5, 220.0), (6, 1.0)] {
            patch.set_rest(ids[0].port(port), rest).unwrap();
        }
        for &(port, rest) in rests {
            patch.set_rest(ids[1].port(port), rest).unwrap();
        }
        let played = [pressed(0, 57), Event { at: (off * RATE) as usize, played: Played::Released { key: 57 } }];
        render(&patch, CONFIG, &[48_000], &played).left.to_vec()
    }

    /// The level at 220 Hz from `from` to `to` seconds.
    fn at(heard: &[f32], from: f64, to: f64) -> f64 {
        level(&heard[(from * RATE) as usize..(to * RATE) as usize], 220.0)
    }

    #[test]
    fn a_partial_sounds_only_after_its_time() {
        let heard = delayed(
            OtherSpectralDelay::default(),
            &[(OtherSpectralDelay::TIME, 0.3), (OtherSpectralDelay::SLOPE, 0.0)],
            0.1,
        );
        let (before, after, gone) = (at(&heard, 0.02, 0.25), at(&heard, 0.32, 0.38), at(&heard, 0.45, 0.6));
        assert!(before < 1e-4 && (after - 1.0).abs() < 0.01 && gone < 1e-3, "{before} {after} {gone}");
    }

    #[test]
    fn the_slope_moves_the_time_by_octaves_from_the_pivot() {
        // 220 Hz is log2(0.22), -2.18, octaves from 1 kHz: at 0.1 s an octave, 0.218 s sooner.
        let rests = [(OtherSpectralDelay::TIME, 0.3), (OtherSpectralDelay::SLOPE, 0.1)];
        let heard = delayed(OtherSpectralDelay::default(), &rests, 0.1);
        assert!((at(&heard, 0.1, 0.17) - 1.0).abs() < 0.01 && at(&heard, 0.25, 0.4) < 1e-3);
        // Bent by a curve of 2, 2.18 octaves count as 4.77: no less than 0.
        let heard = delayed(
            OtherSpectralDelay::default(),
            &[(OtherSpectralDelay::CURVE, 2.0), (OtherSpectralDelay::TIME, 0.3), (OtherSpectralDelay::SLOPE, 0.1)],
            0.1,
        );
        assert!((at(&heard, 0.02, 0.08) - 1.0).abs() < 0.01, "{}", at(&heard, 0.02, 0.08));
    }

    #[test]
    fn a_resynthesis_s_bins_come_through_each_sine_whole() {
        // Two sines resynthesized as bins, delayed by their frequencies apart: each the one sine
        // at its level, all but a little of the power at them, as each bin begins with the phase
        // it had and keeps it through every move of its time.
        let wave: Vec<f32> = (0..48_000)
            .map(|n| {
                let t = n as f64 / RATE;
                [440.0, 800.0].iter().map(|f| 0.2 * (std::f64::consts::TAU * f * t).sin()).sum::<f64>() as f32
            })
            .collect();
        let audio = Arc::new(SampleAudio::new(vec![wave.clone(), wave], RATE, Some(60), None));
        let mut source: Arc<dyn ModuleSpec> =
            Arc::new(Resynthesis::with(audio, SampleReference { name: "test".into(), ..SampleReference::default() }));
        source = source.with_setting("model", &SettingChange::Choice(1)).unwrap();
        let mut patch = Document::new();
        let source = patch.add_named(source, "resynthesis".into());
        let delay = patch.add(OtherSpectralDelay::default());
        let renderer = patch.add(Render { partials: 8192, ..Render::default() });
        let output = patch.output();
        patch.connect(source.port(0), delay.port(0)).unwrap();
        patch.connect(delay.port(0), renderer.port(Render::PARTIALS)).unwrap();
        patch.connect(renderer.port(0), output.port(0)).unwrap();
        // A steep slope, half a frame of delay a hertz at 440: the bins of a sine, their
        // frequencies a little apart, must still be delayed alike to the fraction of a frame.
        patch.set_rest(delay.port(OtherSpectralDelay::TIME), 0.3).unwrap();
        patch.set_rest(delay.port(OtherSpectralDelay::SLOPE), 0.2).unwrap();
        let heard = render(&patch, CONFIG, &[48_000], &[pressed(0, 60)]);
        let part = &heard.left[12_000..36_000];
        let mut at_them = 0.0;
        for f in [440.0, 800.0] {
            let at = level(part, f);
            assert!((at - 0.2).abs() < 0.02, "{at} at {f}");
            at_them += at * at / 2.0;
        }
        let all = part.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / part.len() as f64;
        assert!(at_them / all > 0.98, "{} of the power at the sines", at_them / all);
    }

    #[test]
    fn an_attack_cuts_through_and_comes_again_only_if_echoed() {
        let gated = OtherSpectralDelay { transients: true, ..OtherSpectralDelay::default() };
        let rests = [(OtherSpectralDelay::TIME, 0.3), (OtherSpectralDelay::SLOPE, 0.0)];
        let heard = delayed(gated, &rests, 0.6);
        // Open at once on the attack, closed after the hold and release, then the delayed sine.
        let (attack, between, later) = (at(&heard, 0.0, 0.02), at(&heard, 0.15, 0.28), at(&heard, 0.4, 0.55));
        assert!(attack > 0.5 && between < 1e-3 && (later - 1.0).abs() < 0.02, "{attack} {between} {later}");
        // The attack, 0.3 s on: as loud echoed as the rest, and all but gone when not.
        let echoed = at(&heard, 0.3, 0.32);
        let once = at(&delayed(OtherSpectralDelay { echoed: false, ..gated }, &rests, 0.6), 0.3, 0.32);
        assert!(echoed > 0.5 && once < 0.5 * echoed, "{echoed} {once}");
    }

    #[test]
    fn dry_at_the_time_the_sound_comes_at_the_time_and_sooner_partials_lead_up_to_it() {
        // Pivot at 20 kHz, 0.03 s an octave: 220 Hz, 6.5 octaves below, at 0.105 s; the sound at 0.3.
        let at_time = OtherSpectralDelay { dry_at_time: true, ..OtherSpectralDelay::default() };
        let rests =
            [(OtherSpectralDelay::TIME, 0.3), (OtherSpectralDelay::PIVOT, 20_000.0), (OtherSpectralDelay::SLOPE, 0.03)];
        let heard = delayed(at_time, &rests, 0.1);
        let (now, early, between, sound) =
            (at(&heard, 0.02, 0.08), at(&heard, 0.12, 0.19), at(&heard, 0.22, 0.28), at(&heard, 0.32, 0.38));
        assert!(
            now < 1e-4 && (early - 1.0).abs() < 0.01 && between < 1e-3 && (sound - 1.0).abs() < 0.01,
            "{now} {early} {between} {sound}"
        );
        // With transients, the attack lands at the time, the delayed partial falling away for it,
        // and the gate closes behind it.
        let gated = OtherSpectralDelay { transients: true, ..at_time };
        let heard = delayed(gated, &rests, 0.6);
        let (now, early, attack, later) =
            (at(&heard, 0.0, 0.02), at(&heard, 0.12, 0.2), at(&heard, 0.3, 0.32), at(&heard, 0.45, 0.55));
        assert!(
            now < 1e-4 && (early - 1.0).abs() < 0.01 && (attack - 1.0).abs() < 0.1 && (later - 1.0).abs() < 0.02,
            "{now} {early} {attack} {later}"
        );
    }

    #[test]
    fn a_source_giving_on_after_its_key_lets_the_voice_go_after_the_longest() {
        let (mut patch, ids) =
            through(Harmonics::of(HarmonicShape::Sine, 1), vec![Arc::new(OtherSpectralDelay::default())]);
        patch.set_rest(ids[0].port(OtherSpectralDelay::TIME), 0.3).unwrap();
        patch.set_rest(ids[0].port(OtherSpectralDelay::SLOPE), 0.0).unwrap();
        let played = [pressed(0, 57), Event { at: 4800, played: Played::Released { key: 57 } }];
        let heard = render(&patch, CONFIG, &[48_000 * 4], &played).left.to_vec();
        let echo = level(&heard[(0.32 * 48_000.0) as usize..(0.38 * 48_000.0) as usize], 220.0);
        let after = level(&heard[(0.45 * 48_000.0) as usize..(0.55 * 48_000.0) as usize], 220.0);
        assert!((echo - 1.0).abs() < 0.01 && after < 1e-3, "{echo} {after}");
        assert!(heard[48_000 * 3..].iter().all(|&s| s == 0.0), "the voice is let go");
    }

    #[test]
    fn the_other_spectral_delay_is_the_same_bits_in_any_blocks_and_as_the_reference() {
        for dry_at_time in [false, true] {
            let spec = OtherSpectralDelay { transients: true, dry_at_time, ..OtherSpectralDelay::default() };
            let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Saw, 32), vec![Arc::new(spec)]);
            patch.set_rest(ids[0].port(OtherSpectralDelay::TIME), 0.02).unwrap();
            let played = [pressed(0, 57), pressed(3000, 62)];
            let whole = render(&patch, CONFIG, &[6000], &played);
            for blocks in [vec![1usize; 6000], vec![7, 64, 1000, 4929]] {
                let cut = render(&patch, CONFIG, &blocks, &played);
                assert_same_bits(&whole.left, &cut.left);
            }
            let [left, _] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
            assert_same_bits(&whole.left, &left);
        }
    }
}

mod not_harmonic {
    use std::sync::Arc;

    use calmsynth_engine::ModuleSpec;
    use calmsynth_engine::modules::{HarmonicShape, Harmonics, NotHarmonic};
    use calmsynth_engine::settings::SettingChange;
    use calmsynth_render::render;
    use calmsynth_testing::assert_same_bits;
    use calmsynth_testing::reference::render_one_sample_at_a_time;

    use super::{CONFIG, level, pressed, through};

    /// The shifter choosing by number the partials listed.
    fn by_number(numbers: &str) -> Arc<dyn ModuleSpec> {
        NotHarmonic::default()
            .with_setting("choose", &SettingChange::Choice(1))
            .unwrap()
            .with_setting("numbers", &SettingChange::Text(numbers.into()))
            .unwrap()
    }

    #[test]
    fn a_square_s_major_third_moved_down_a_semitone_is_a_minor_third() {
        let square = || Harmonics::of(HarmonicShape::Square, 16);
        let (plain, _) = through(square(), vec![]);
        let was = render(&plain, CONFIG, &[24_000], &[pressed(0, 57)]).left[4800..].to_vec();
        let (mut patch, ids) = through(square(), vec![by_number("5")]);
        patch.set_rest(ids[0].port(NotHarmonic::SEMITONES), -1.0).unwrap();
        let heard = render(&patch, CONFIG, &[24_000], &[pressed(0, 57)]).left[4800..].to_vec();
        let minor = 1100.0 * 2f64.powf(-1.0 / 12.0);
        let (third, moved, gone, fifth) =
            (level(&was, 1100.0), level(&heard, minor), level(&heard, 1100.0), level(&heard, 660.0));
        assert!(third > 0.05 && (moved - third).abs() < 3e-3 && gone < 1e-3, "{third} {moved} {gone}");
        assert!((fifth - level(&was, 660.0)).abs() < 3e-3, "the rest as it was");
    }

    #[test]
    fn hertz_are_added_after_the_semitones() {
        let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), vec![Arc::new(NotHarmonic::default())]);
        patch.set_rest(ids[0].port(NotHarmonic::SEMITONES), 12.0).unwrap();
        patch.set_rest(ids[0].port(NotHarmonic::HERTZ), 50.0).unwrap();
        let heard = render(&patch, CONFIG, &[24_000], &[pressed(0, 57)]).left[4800..].to_vec();
        assert!((level(&heard, 490.0) - 1.0).abs() < 3e-3 && level(&heard, 220.0) < 1e-3);
    }

    #[test]
    fn absolutely_not_the_harmonic_series_is_the_same_bits_in_any_blocks_and_as_the_reference() {
        let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Saw, 32), vec![by_number("odd")]);
        patch.set_rest(ids[0].port(NotHarmonic::SEMITONES), 0.5).unwrap();
        let played = [pressed(0, 57), pressed(3000, 62)];
        let whole = render(&patch, CONFIG, &[6000], &played);
        for blocks in [vec![1usize; 6000], vec![7, 64, 1000, 4929]] {
            assert_same_bits(&whole.left, &render(&patch, CONFIG, &blocks, &played).left);
        }
        let [left, _] = render_one_sample_at_a_time(&patch, CONFIG, 6000, &played);
        assert_same_bits(&whole.left, &left);
    }
}

#[test]
fn the_intervals_dry_level_sets_the_chosen_partials_as_they_came() {
    // Chord: a copy at 0 at the dry level, the fifth at the copies'.
    let intervals = Intervals::default()
        .with_setting("intervals", &calmsynth_engine::settings::SettingChange::Text("0, 7".into()))
        .unwrap();
    let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), vec![intervals]);
    patch.set_rest(ids[0].port(Intervals::LEVEL), 0.5).unwrap();
    patch.set_rest(ids[0].port(Intervals::DRY), 0.25).unwrap();
    let tail = render(&patch, CONFIG, &[24_000], &[pressed(0, 57)]).left[9600..].to_vec();
    assert!(
        (level(&tail, 220.0) - 0.25).abs() < 3e-3 && (level(&tail, 220.0 * 2f64.powf(7.0 / 12.0)) - 0.5).abs() < 3e-3
    );
    // Particles: at a dry of 0, only the particles.
    let intervals = Intervals { mode: IntervalMode::Particles, ..Intervals::default() }
        .with_setting("intervals", &calmsynth_engine::settings::SettingChange::Text("7, 12".into()))
        .unwrap();
    let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), vec![intervals]);
    patch.set_rest(ids[0].port(Intervals::DRY), 0.0).unwrap();
    let tail = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]).left[9600..].to_vec();
    assert!(level(&tail, 220.0) < 2e-3 && level(&tail, 440.0) > 0.01);
}

mod release_through_delays {
    use std::sync::Arc;

    use calmsynth_engine::modules::{
        Envelope, EnvelopeCurves, EnvelopeMode, HarmonicShape, Harmonics, OtherSpectralDelay, Retrigger, SpectralDelay,
    };
    use calmsynth_engine::{Event, ModuleSpec, Played};
    use calmsynth_render::render;

    use super::{RATE, level, pressed, through};

    /// A sine at A3 whose level an envelope moves, a release of half a second, through `delay`,
    /// its key let go at 0.5 s.
    fn released(delay: Arc<dyn ModuleSpec>, rests: &[(usize, f32)]) -> Vec<f32> {
        let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), vec![delay]);
        for &(port, rest) in rests {
            patch.set_rest(ids[0].port(port), rest).unwrap();
        }
        let harmonics = patch.modules().find(|(_, m)| m.name() == "harmonics").map(|(id, _)| id).unwrap();
        let envelope = patch.add(Envelope {
            attack: 0.01,
            decay: 0.1,
            sustain: 1.0,
            release: 0.5,
            retrigger: Retrigger::EveryNote,
            mode: EnvelopeMode::Gated,
            hold: 0.0,
            retrigger_on_glide: false,
            curves: EnvelopeCurves::EXPONENTIAL,
        });
        patch.modulate(envelope.port(0), harmonics.port(Harmonics::LEVEL), 0.0, 1.0).unwrap();
        let played = [pressed(0, 57), Event { at: 24_000, played: Played::Released { key: 57 } }];
        render(&patch, super::CONFIG, &[96_000], &played).left
    }

    /// The level at 220 Hz from `from` to `to` seconds.
    fn at(heard: &[f32], from: f64, to: f64) -> f64 {
        level(&heard[(from * RATE) as usize..(to * RATE) as usize], 220.0)
    }

    #[test]
    fn an_envelope_moving_the_source_is_heard_through_its_release_by_the_delays() {
        // The release, 0.3 s on, falling and not cut where the key came up 0.3 s before (Rory, 8
        // November 2026: "a harsh click ... when I release a voice", the delay hearing nothing
        // once the key was up, as an envelope modulating the source is outside the chain).
        let other = released(
            Arc::new(OtherSpectralDelay::default()),
            &[(OtherSpectralDelay::TIME, 0.3), (OtherSpectralDelay::SLOPE, 0.0)],
        );
        let (held, falling, later) = (at(&other, 0.7, 0.8), at(&other, 0.8, 0.85), at(&other, 0.9, 1.0));
        assert!(
            (held - 1.0).abs() < 0.02 && falling > 0.3 && falling < held && later > 0.05 && later < falling,
            "{held} {falling} {later}"
        );
        // The first delay's partials as they come, falling too, where they were cut at the key.
        let first = released(
            Arc::new(SpectralDelay::default()),
            &[
                (SpectralDelay::TIME, 0.3),
                (SpectralDelay::TILT, 0.0),
                (SpectralDelay::FEEDBACK, 0.0),
                (SpectralDelay::MIX, 0.0),
            ],
        );
        let (held, falling) = (at(&first, 0.4, 0.5), at(&first, 0.5, 0.55));
        assert!((held - 1.0).abs() < 0.02 && falling > 0.3 && falling < held, "{held} {falling}");
    }
}

mod live_resynthesis {
    use std::sync::Arc;

    use calmsynth_engine::modules::{HostInputSignals, Level, LiveResynthesis, NoteSignals, Oscillator, Render};
    use calmsynth_engine::settings::SettingChange;
    use calmsynth_engine::{Document, Event, ModuleId, ModuleSpec, Played, Voicing};
    use calmsynth_render::{render, render_with_input};
    use calmsynth_testing::allocation::{Counted, measure};
    use calmsynth_testing::assert_same_bits;
    use calmsynth_testing::reference::render_one_sample_at_a_time_with_input;

    use super::{CONFIG, RATE, level, pressed};

    /// The host's sound resynthesized as it comes, with its settings changed so, into a render of
    /// so many partials.
    fn patch(settings: &[(&str, SettingChange)], partials: usize) -> (Document, ModuleId, Arc<dyn ModuleSpec>) {
        let mut spec: Arc<dyn ModuleSpec> = Arc::new(LiveResynthesis::default());
        for (name, change) in settings {
            spec = spec.with_setting(name, change).unwrap();
        }
        let mut patch = Document::new();
        let host = patch.add(HostInputSignals::default());
        let source = patch.add_named(Arc::clone(&spec), "live".into());
        let renderer = patch.add(Render { partials, ..Render::default() });
        let output = patch.output();
        patch.connect(host.port(0), source.port(LiveResynthesis::AUDIO)).unwrap();
        patch.connect(source.port(0), renderer.port(Render::PARTIALS)).unwrap();
        patch.connect(renderer.port(0), output.port(0)).unwrap();
        (patch, source, spec)
    }

    /// Sines, each `(hertz, left, right)`, for so many samples: left and right.
    fn sines(sines: &[(f64, f32, f32)], samples: usize) -> Vec<Vec<f32>> {
        (0..2)
            .map(|side| {
                (0..samples)
                    .map(|n| {
                        let t = n as f64 / RATE;
                        sines
                            .iter()
                            .map(|&(hertz, l, r)| {
                                f64::from(if side == 0 { l } else { r }) * (std::f64::consts::TAU * hertz * t).sin()
                            })
                            .sum::<f64>() as f32
                    })
                    .collect()
            })
            .collect()
    }

    fn noise(samples: usize, seed: u64) -> Vec<f32> {
        let mut z = seed;
        (0..samples)
            .map(|_| {
                z ^= z << 13;
                z ^= z >> 7;
                z ^= z << 17;
                0.3 * ((z >> 40) as f32 / (1u64 << 23) as f32 - 1.0)
            })
            .collect()
    }

    const BINS: (&str, SettingChange) = ("model", SettingChange::Choice(1));

    #[test]
    fn sound_comes_back_as_its_sines_as_late_as_the_host_is_told() {
        let input = sines(&[(300.0, 0.4, 0.2), (1200.0, 0.3, 0.3)], 96_000);
        let (patch, _, spec) = patch(&[], 1024);
        let late = spec.latency(&CONFIG);
        assert!((38_000..42_000).contains(&late), "{late} samples late");
        let heard = render_with_input(&patch, CONFIG, &[96_000], &[], &input);
        assert_eq!(heard.latency, late);
        for (hertz, left, right) in [(300.0, 0.4, 0.2), (1200.0, 0.3, 0.3)] {
            let (l, r) = (level(&heard.left[72_000..76_800], hertz), level(&heard.right[72_000..76_800], hertz));
            assert!((l - left).abs() < 0.01 && (r - right).abs() < 0.01, "{l} and {r} at {hertz}");
            // Nothing before the sound's start has had time to come through.
            assert!(level(&heard.left[late - 9600..late - 4800], hertz) < 1e-3);
        }
    }

    #[test]
    fn as_bins_sound_comes_back_as_its_wave_the_latency_late() {
        // Noise on the left and a chord on the right: each side the sound's own wave, sample by
        // sample, as late as the module says and no later.
        let left = noise(72_000, 0x9e37_79b9);
        let right =
            sines(&[(110.0, 0.2, 0.2), (440.0, 0.2, 0.2), (795.0, 0.2, 0.2), (3300.0, 0.2, 0.2)], 72_000).remove(0);
        let (patch, _, spec) = patch(&[BINS], 4096);
        let late = spec.latency(&CONFIG);
        assert!((10_000..13_000).contains(&late), "{late} samples late");
        let heard = render_with_input(&patch, CONFIG, &[72_000], &[], &[left.clone(), right.clone()]);
        assert_eq!(heard.latency, late);
        for (made, was, side) in [(&heard.left, &left, "left"), (&heard.right, &right, "right")] {
            let (a, b) = (&made[24_000 + late..48_000 + late], &was[24_000..48_000]);
            let dot: f64 = a.iter().zip(b).map(|(x, y)| f64::from(*x) * f64::from(*y)).sum();
            let size = |x: &[f32]| x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>().sqrt();
            let correlation = dot / (size(a) * size(b));
            let db = 20.0 * (size(a) / size(b)).log10();
            // White noise has 17 percent of its power above the render's ceiling of 20 kHz,
            // which caps its correlation at sqrt(0.83), 0.91, and its level at -0.8 dB.
            let (least, quietest) = if side == "left" { (0.88, -1.3) } else { (0.97, -0.5) };
            assert!(correlation > least && db > quietest && db < 0.5, "{side}: correlated {correlation}, {db} dB");
        }
    }

    #[test]
    fn its_pitch_moves_every_partial_in_either_model() {
        let input = sines(&[(300.0, 0.4, 0.4)], 96_000);
        for (settings, partials, from) in [(vec![], 1024, 72_000), (vec![BINS], 4096, 48_000)] {
            let (mut patch, source, _) = patch(&settings, partials);
            patch.set_rest(source.port(LiveResynthesis::PITCH), 12.0).unwrap();
            let heard = render_with_input(&patch, CONFIG, &[96_000], &[], &input).left;
            let (up, was) = (level(&heard[from..from + 9600], 600.0), level(&heard[from..from + 9600], 300.0));
            assert!((up - 0.4).abs() < 0.02 && was < 0.01, "{up} an octave up and {was} where it was");
        }
    }

    #[test]
    fn a_filter_after_it_filters_the_sound() {
        // What the module is for: a shaper of partials working on sound. A level chosen by
        // frequency takes the upper sine out and leaves the lower.
        let input = sines(&[(300.0, 0.4, 0.4), (3000.0, 0.3, 0.3)], 96_000);
        let mut patch = Document::new();
        let host = patch.add(HostInputSignals::default());
        let source = patch.add(LiveResynthesis::default());
        let cut: Arc<dyn ModuleSpec> = Arc::new(Level::default());
        let cut = patch.add_named(cut.with_setting("choose", &SettingChange::Choice(2)).unwrap(), "cut".into());
        let renderer = patch.add(Render::default());
        let output = patch.output();
        patch.connect(host.port(0), source.port(LiveResynthesis::AUDIO)).unwrap();
        patch.connect(source.port(0), cut.port(0)).unwrap();
        patch.connect(cut.port(0), renderer.port(Render::PARTIALS)).unwrap();
        patch.connect(renderer.port(0), output.port(0)).unwrap();
        let named =
            |name: &str| patch.module(cut).unwrap().inputs().iter().position(|input| input.name == name).unwrap();
        let (amplitude, from, to) = (named("amplitude"), named("from"), named("to"));
        patch.set_rest(cut.port(amplitude), 0.0).unwrap();
        patch.set_rest(cut.port(from), 1000.0).unwrap();
        patch.set_rest(cut.port(to), 20_000.0).unwrap();
        let heard = render_with_input(&patch, CONFIG, &[96_000], &[], &input).left;
        let (low, high) = (level(&heard[72_000..81_600], 300.0), level(&heard[72_000..81_600], 3000.0));
        assert!((low - 0.4).abs() < 0.01 && high < 0.01, "{low} at 300 Hz and {high} at 3 kHz");
    }

    #[test]
    fn per_voice_a_key_plays_the_sound_at_its_pitch_and_the_voice_is_held_until_it_has_played() {
        // An oscillator a voice at its key's pitch, resynthesized per voice with key tracking: an
        // octave above the root key it is heard an octave above itself. The key is let go after
        // half a second: as bins are a quarter of a second late, the sound is still coming a
        // third of a second after, and gone a second after.
        let mut spec: Arc<dyn ModuleSpec> = Arc::new(LiveResynthesis::default());
        for (name, change) in [BINS, ("key tracking", SettingChange::Number(1.0))] {
            spec = spec.with_setting(name, &change).unwrap();
        }
        let late = spec.latency(&CONFIG);
        let mut patch = Document::new();
        let note = patch.add(NoteSignals::default());
        let oscillator = patch.add(Oscillator::ratio(1.0));
        let source = patch.add_named(spec, "live".into());
        let renderer = patch.add(Render { partials: 4096, ..Render::default() });
        let output = patch.output();
        let _ = note;
        patch.connect(oscillator.port(0), source.port(LiveResynthesis::AUDIO)).unwrap();
        patch.connect(source.port(0), renderer.port(Render::PARTIALS)).unwrap();
        patch.connect(renderer.port(0), output.port(0)).unwrap();
        assert_eq!(patch.voicing(oscillator), Some(Voicing::PerVoice));
        let played = [pressed(0, 72), Event { at: 24_000, played: Played::Released { key: 72 } }];
        let heard = render(&patch, CONFIG, &[96_000], &played);
        assert_eq!(heard.latency, late);
        let (was, up) = (super::hertz_of(72), 2.0 * super::hertz_of(72));
        let sounding = level(&heard.left[late + 9600..late + 19_200], up);
        assert!(
            sounding > 0.3 && level(&heard.left[late + 9600..late + 19_200], was) < 0.02,
            "{sounding} an octave up"
        );
        // Let go at 24,000, it was heard until then, which is played until then and the latency.
        let tail = level(&heard.left[late + 14_400..late + 24_000], up);
        assert!(tail > 0.3, "{tail} just before what was heard ends");
        let after: f32 = heard.left[late + 24_000 + 24_000..].iter().fold(0.0, |most, x| most.max(x.abs()));
        assert!(after < 1e-3, "{after} long after");
    }

    #[test]
    fn it_takes_the_memory_it_declares_and_allocates_nothing_as_it_plays() {
        for settings in [vec![], vec![BINS], vec![("bands", SettingChange::Choice(1))]] {
            let (patch, _, spec) = patch(&settings, 2048);
            drop(spec.partial_unit(&CONFIG, 2048));
            let (unit, counted) = measure(|| spec.partial_unit(&CONFIG, 2048));
            assert_eq!(counted.bytes, spec.partial_unit_memory(&CONFIG, 2048), "{settings:?}");
            assert_eq!(counted.frees, 0, "{settings:?}");
            drop(unit);
            // And its chain, as the planner builds it.
            let chained = patch.with_partials().expect("a chain");
            let chain = chained
                .modules()
                .find(|(_, spec)| spec.name() == calmsynth_engine::partials::CHAIN)
                .map(|(id, _)| chained.module(id).unwrap())
                .expect("the chain");
            drop(chain.build(&CONFIG, calmsynth_engine::Numbering::all(1)));
            let (_module, counted) = measure(|| chain.build(&CONFIG, calmsynth_engine::Numbering::all(2)));
            assert_eq!(counted.bytes, chain.memory(&CONFIG, 2), "{settings:?}");
            assert_eq!(counted.frees, 0, "{settings:?}");
        }
        // Playing: the analysis is made on the audio side, and asks nothing of the allocator.
        let input = [noise(48_000, 0x1357_9bdf), sines(&[(220.0, 0.3, 0.3)], 48_000).remove(0)];
        for settings in [vec![], vec![BINS]] {
            let (patch, _, _) = patch(&settings, 2048);
            let mut planner = calmsynth_engine::Planner::new(CONFIG);
            let mut engine = calmsynth_engine::Engine::new();
            let plan = planner.plan(&patch);
            let (mut left, mut right) = (vec![0.0; 480], vec![0.0; 480]);
            let ((), counted) = measure(|| {
                engine.install(plan);
                for block in 0..100 {
                    let channels =
                        [&input[0][block * 480..(block + 1) * 480], &input[1][block * 480..(block + 1) * 480]];
                    engine.process_with_input(&[], &channels, &mut left, &mut right, &calmsynth_engine::Serial);
                }
            });
            assert_eq!(counted, Counted::NOTHING, "{settings:?}");
            assert!(left.iter().any(|x| x.abs() > 1e-3), "it played");
        }
    }

    #[test]
    fn live_resynthesis_is_the_same_bits_in_any_blocks_and_as_the_reference() {
        const LENGTH: usize = 48_000;
        let input = [noise(LENGTH, 0x2468_ace0), sines(&[(300.0, 0.4, 0.2), (1250.0, 0.3, 0.3)], LENGTH).remove(1)];
        for settings in [vec![], vec![BINS], vec![BINS, ("bands", SettingChange::Choice(1))]] {
            let (mut patch, source, _) = patch(&settings, 2048);
            patch.set_rest(source.port(LiveResynthesis::PITCH), 3.0).unwrap();
            let whole = render_with_input(&patch, CONFIG, &[LENGTH], &[], &input);
            assert!(whole.left[whole.latency..].iter().any(|x| x.abs() > 1e-2), "it sounds, {settings:?}");
            for blocks in [vec![1usize; LENGTH], vec![7, 64, 1000, LENGTH - 1071]] {
                let cut = render_with_input(&patch, CONFIG, &blocks, &[], &input);
                assert_same_bits(&whole.left, &cut.left);
                assert_same_bits(&whole.right, &cut.right);
            }
            let channels: Vec<&[f32]> = input.iter().map(Vec::as_slice).collect();
            let [left, right] = render_one_sample_at_a_time_with_input(&patch, CONFIG, LENGTH, &[], &channels);
            assert_same_bits(&whole.left, &left);
            assert_same_bits(&whole.right, &right);
        }
    }
}

#[test]
fn a_spectral_echo_and_dispersion_in_either_order_hear_both_halves_of_each_other() {
    use calmsynth_engine::modules::{OtherSpectralDelay, SpectralDelay};
    // A sine held for 0.1 s, dispersed by 0.2 s and echoed once after 0.3 s: heard at 0.2 and
    // at 0.5 s, whichever comes first in the chain.
    for echo_first in [false, true] {
        let (disperse, echo): (Arc<dyn ModuleSpec>, Arc<dyn ModuleSpec>) =
            (Arc::new(OtherSpectralDelay::default()), Arc::new(SpectralDelay::default()));
        let between = if echo_first { vec![echo, disperse] } else { vec![disperse, echo] };
        let (mut patch, ids) = through(Harmonics::of(HarmonicShape::Sine, 1), between);
        let (disperse, echo) = if echo_first { (ids[1], ids[0]) } else { (ids[0], ids[1]) };
        for (port, value) in [(OtherSpectralDelay::TIME, 0.2), (OtherSpectralDelay::SLOPE, 0.0)] {
            patch.set_rest(disperse.port(port), value).unwrap();
        }
        for (port, value) in
            [(SpectralDelay::TIME, 0.3), (SpectralDelay::TILT, 0.0), (SpectralDelay::FEEDBACK, 0.0), (SpectralDelay::MIX, 1.0)]
        {
            patch.set_rest(echo.port(port), value).unwrap();
        }
        let played = [pressed(0, 57), Event { at: 4800, played: Played::Released { key: 57 } }];
        let whole = render(&patch, CONFIG, &[33_600], &played);
        let at = |from: usize| level(&whole.left[from..from + 2400], 220.0);
        let (before, delayed, between, echoed) = (at(1200), at(10_800), at(18_000), at(25_200));
        assert!(
            before < 1e-3 && (delayed - 1.0).abs() < 0.02 && between < 1e-3 && (echoed - 1.0).abs() < 0.02,
            "echo first {echo_first}: {before} {delayed} {between} {echoed}"
        );
        let [left, _] = render_one_sample_at_a_time(&patch, CONFIG, 33_600, &played);
        assert_same_bits(&whole.left, &left);
    }
}


#[test]
fn a_wavetable_s_frame_moved_down_takes_its_phases_with_it() {
    use calmsynth_engine::modules::{Envelope, EnvelopeCurves, EnvelopeMode, Retrigger};
    // A sine whose phase is 0.3 cycles on at the last frame, an envelope moving the frame from
    // last to first in 50 ms: from there it is the first frame, as if it had never moved.
    let make = |moved: bool| {
        let frames: Vec<Vec<f32>> = [0.0, 0.3]
            .map(|phase| (0..FRAME).map(|j| (std::f64::consts::TAU * (j as f64 / FRAME as f64 + phase)).sin() as f32).collect())
            .to_vec();
        let (mut patch, source) = wavetable_source(Wavetable::from_frames(&frames));
        if moved {
            let envelope = patch.add(Envelope {
                attack: 0.0,
                decay: 0.05,
                sustain: 0.0,
                release: 0.1,
                retrigger: Retrigger::EveryNote,
                mode: EnvelopeMode::Gated,
                hold: 0.0,
                retrigger_on_glide: false,
                curves: EnvelopeCurves::default(),
            });
            patch.modulate(envelope.port(Envelope::LEVEL), source.port(WavetablePartials::FRAME), 0.0, 1.0).unwrap();
        }
        render(&patch, CONFIG, &[24_000], &[pressed(0, 57)]).left
    };
    let (still, moved) = (make(false), make(true));
    let apart = |span: std::ops::Range<usize>| {
        still[span.clone()].iter().zip(&moved[span]).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max)
    };
    assert!(apart(0..1000) > 0.1, "it starts at the last frame");
    assert!(apart(9600..24_000) < 2e-3, "out by {} once it is at the first", apart(9600..24_000));
}

#[test]
fn a_wavetable_held_past_its_end_loops_or_falls_by_its_tail_decay() {
    // A sine fading from 0.5 to nothing over a scan of 0.2 seconds, held a second: unlooped it
    // stays silent on its last frame; looped from its first frame to its last, it comes back.
    let f = hertz_of(57);
    for looped in [false, true] {
        let mut patch = rooted(Wavetable::from_harmonics(2, |frame, h| if h == 1 && frame == 0 { 0.5 } else { 0.0 }), f, false);
        let source = patch.modules().find(|(_, spec)| spec.name() == "wavetable (additive)").unwrap().0;
        patch.set_rest(source.port(WavetablePartials::SCAN), 0.2).unwrap();
        patch.set_rest(source.port(WavetablePartials::FORMANTS), 0.0).unwrap();
        if looped {
            patch.set_rest(source.port(WavetablePartials::LOOP_END), 1.0).unwrap();
        }
        let made = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
        let loudest = (0..20)
            .map(|i| {
                let at = ((0.3 + 0.02 * f64::from(i)) * RATE) as usize;
                level(&made.left[at..at + (0.02 * RATE) as usize], f)
            })
            .fold(0.0f64, f64::max);
        assert_eq!(loudest > 0.2, looped, "looped {looped}: {loudest} at its loudest from 0.3 to 0.7 s");
    }
    // A steady sine over a scan of 0.1 seconds, with a tail decay of a second: half a second past
    // its end it is 30 dB down; with none, it holds.
    for (tail, wanted) in [(1.0f32, 0.5 * 10f32.powf(-1.5)), (0.0, 0.5)] {
        let mut patch = rooted(Wavetable::from_harmonics(2, |_, h| if h == 1 { 0.5 } else { 0.0 }), f, false);
        let source = patch.modules().find(|(_, spec)| spec.name() == "wavetable (additive)").unwrap().0;
        patch.set_rest(source.port(WavetablePartials::SCAN), 0.1).unwrap();
        patch.set_rest(source.port(WavetablePartials::FORMANTS), 0.0).unwrap();
        patch.set_rest(source.port(WavetablePartials::TAIL), tail).unwrap();
        let made = render(&patch, CONFIG, &[48_000], &[pressed(0, 57)]);
        let heard = level(&made.left[(0.59 * RATE) as usize..(0.61 * RATE) as usize], f);
        let wanted = f64::from(wanted);
        assert!((heard / wanted - 1.0).abs() < 0.15, "tail decay {tail}: {heard} half a second past its end, not {wanted}");
    }
}

#[test]
fn a_wavetable_s_timbre_tracking_lets_its_higher_partials_die_sooner_above_its_root() {
    // Harmonics 1 to 3 steady at 0.5 and the fourth falling from 0.5 to nothing over a scan of a
    // second. A quarter of a second in, an octave up with timbre tracking at 1, the fourth is
    // where it would be half a second in, 0.25, and the lowest three as they were; without it,
    // or an octave down, the fourth is 0.375.
    let f = hertz_of(57);
    for (timbre, key, wanted) in [(1.0f32, 69u8, 0.25), (0.0, 69, 0.375), (1.0, 45, 0.375)] {
        let table = Wavetable::from_harmonics(5, |frame, h| match h {
            1..=3 => 0.5,
            4 => 0.5 * (1.0 - frame as f32 / 4.0),
            _ => 0.0,
        });
        let mut patch = rooted(table, f, false);
        let source = patch.modules().find(|(_, spec)| spec.name() == "wavetable (additive)").unwrap().0;
        patch.set_rest(source.port(WavetablePartials::SCAN), 1.0).unwrap();
        patch.set_rest(source.port(WavetablePartials::FORMANTS), 0.0).unwrap();
        patch.set_rest(source.port(WavetablePartials::TIMBRE), timbre).unwrap();
        let made = render(&patch, CONFIG, &[24_000], &[pressed(0, key)]);
        let played = f * 2f64.powf((f64::from(key) - 57.0) / 12.0);
        let span = (0.24 * RATE) as usize..(0.26 * RATE) as usize;
        let (fourth, first) = (level(&made.left[span.clone()], 4.0 * played), level(&made.left[span], played));
        assert!((fourth / wanted - 1.0).abs() < 0.08, "timbre {timbre} at key {key}: the fourth at {fourth}, not {wanted}");
        assert!((first / 0.5 - 1.0).abs() < 0.08, "timbre {timbre} at key {key}: the first at {first}");
    }
}

#[test]
fn a_wavetable_s_register_turns_its_harmonics_by_the_key_and_is_not_played_as_time() {
    // One frame of time, harmonics 1 and 2 at 0.5, then three register frames: three octaves
    // below the root, at it, and three above, all 1 but the second harmonic's 0.5 three octaves
    // up. At the root both are 0.5; an octave and a half up, halfway in dB, the second is 0.5
    // times 0.5 ^ 0.5; the register's frames are never heard as time, though the scan is through.
    use calmsynth_engine::settings::SettingChange;
    let f = hertz_of(45);
    let table = Wavetable::from_harmonics(4, |frame, h| match (frame, h) {
        (0, 1 | 2) => 0.5,
        (0, _) => 0.0,
        (3, 2) => 0.5,
        _ => 1.0,
    });
    let mut patch = rooted(table, f, false);
    let source = patch.modules().find(|(_, spec)| spec.name() == "wavetable (additive)").unwrap().0;
    let spec = patch.module(source).unwrap().with_setting("register frames", &SettingChange::Whole(3)).unwrap();
    patch.replace(source, spec).unwrap();
    patch.set_rest(source.port(WavetablePartials::SCAN), 0.1).unwrap();
    patch.set_rest(source.port(WavetablePartials::FORMANTS), 0.0).unwrap();
    for (key, wanted) in [(45u8, 0.5f64), (63, 0.5 * 0.5f64.sqrt())] {
        let made = render(&patch, CONFIG, &[24_000], &[pressed(0, key)]);
        let played = f * 2f64.powf((f64::from(key) - 45.0) / 12.0);
        let tail = &made.left[(0.3 * RATE) as usize..(0.4 * RATE) as usize];
        let (first, second, third) = (level(tail, played), level(tail, 2.0 * played), level(tail, 3.0 * played));
        assert!((first / 0.5 - 1.0).abs() < 0.08, "key {key}: the first at {first}");
        assert!((second / wanted - 1.0).abs() < 0.08, "key {key}: the second at {second}, not {wanted}");
        assert!(third < 0.01, "key {key}: the third at {third}, a register frame played as time");
    }
}

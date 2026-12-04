//! The wavetable oscillator: what it plays, what it leaves out, and how it moves between frames.

use std::f64::consts::TAU;
use std::sync::Arc;

use calmsynth_dsp::spectral::{SpectralWarp, TABLE_FUNDAMENTAL};
use calmsynth_dsp::warp::PhaseWarp;
use calmsynth_dsp::wavetable::Wavetable;
use calmsynth_engine::modules::MsegPoint;
use calmsynth_engine::modules::{
    ALIASED, FrameInterpolation, Oscillator, Shape, SpreadMode, SyncMode, SyncSmoothing, WavetableOscillator,
};
use calmsynth_engine::settings::Reshape;
use calmsynth_engine::{Document, EditError, EngineConfig, Event, ModuleSpec, Played, gestures};
use calmsynth_render::render;
use calmsynth_testing::test_table;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

/// What a module at the output gives, left and right, over so many samples, with nothing played.
fn alone(spec: impl ModuleSpec + 'static, samples: usize) -> (Vec<f32>, Vec<f32>) {
    let mut patch = Document::new();
    let module = patch.add(spec);
    let output = patch.output();
    patch.connect(module.port(0), output.port(0)).unwrap();
    let rendered = render(&patch, CONFIG, &[samples], &[]);
    (rendered.left, rendered.right)
}

#[test]
fn a_table_of_one_sine_plays_as_the_sine_oscillator_does() {
    let sine = Arc::new(Wavetable::from_harmonics(1, |_, h| if h == 1 { 1.0 } else { 0.0 }));
    let (table, _) = alone(WavetableOscillator::hertz(sine, 330.0), 4800);
    let (oscillator, _) = alone(Oscillator::hertz(330.0), 4800);
    for (n, (a, b)) in table.iter().zip(&oscillator).enumerate() {
        assert!((a - b).abs() < 1e-5, "at {n}: {a} and {b}");
    }
}

/// The level of the component at `bin` of so many samples, a bin being one cycle in the whole.
fn level(samples: &[f32], bin: usize) -> f64 {
    let length = samples.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (n, &sample) in samples.iter().enumerate() {
        let angle = TAU * bin as f64 * n as f64 / length;
        re += f64::from(sample) * libm::cos(angle);
        im += f64::from(sample) * libm::sin(angle);
    }
    2.0 * libm::sqrt(re * re + im * im) / length
}

#[test]
fn a_saw_near_half_the_sample_rate_folds_back_almost_nothing() {
    // The test table's saw, at 5 kHz: its fourth harmonic is at 20 kHz, and its fifth would
    // fold back to 23 kHz, its sixth to 18. 4800 samples hold exactly 500 cycles, so each
    // harmonic falls in a bin of its own, a multiple of 500, and anything folded back falls
    // between them.
    let saw = WavetableOscillator { frame: 0.5, ..WavetableOscillator::hertz(test_table(), 5000.0) };
    let (played, _) = alone(saw, 4800 + 4800);
    // The first 7 ms are its first wave, played at once; take a whole second stretch.
    let played = &played[4800..];
    let fundamental = level(played, 500);
    assert!(fundamental > 0.5, "the fundamental is {fundamental}");
    for bin in (50..2400).step_by(50).filter(|bin| bin % 500 != 0) {
        let folded = level(played, bin);
        assert!(folded < 1e-4, "{folded} at bin {bin}");
    }
    for harmonic in [5, 6, 7] {
        let bin = (harmonic * 500usize).abs_diff(4800);
        let folded = level(played, bin);
        assert!(folded < 1e-4, "harmonic {harmonic}, folded to bin {bin}, at {folded}");
    }
}

#[test]
fn sweeping_the_frame_never_jumps_more_than_the_frames_themselves() {
    let steepest = |samples: &[f32]| samples.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0f32, f32::max);
    let frames = [0.0, 0.5, 1.0].map(|frame| {
        let (played, _) = alone(WavetableOscillator { frame, ..WavetableOscillator::hertz(test_table(), 110.0) }, 9600);
        steepest(&played[1000..])
    });
    let bound = frames.iter().copied().fold(0.0, f32::max) * 1.05;

    // The frame swept from end to end and back twice a second.
    let mut patch = Document::new();
    let table = patch.add(WavetableOscillator { frame: 0.5, ..WavetableOscillator::hertz(test_table(), 110.0) });
    let sweep = patch.add(Oscillator::hertz(2.0));
    let output = patch.output();
    patch.connect(table.port(0), output.port(0)).unwrap();
    patch.modulate(sweep.port(0), table.port(WavetableOscillator::FRAME), -0.5, 0.5).unwrap();
    let rendered = render(&patch, CONFIG, &[48_000], &[]);
    let swept = steepest(&rendered.left);
    assert!(swept <= bound, "{swept} beyond {bound}");
    // And it did move: the sound is not the middle frame's all through.
    let (middle, _) =
        alone(WavetableOscillator { frame: 0.5, ..WavetableOscillator::hertz(test_table(), 110.0) }, 48_000);
    let apart = rendered.left.iter().zip(&middle).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(apart > 0.1, "the sweep changed nothing: {apart}");
}

#[test]
fn a_jump_in_the_frame_is_faded_over_from_the_next_wave() {
    // A square LFO at 1 Hz holds the frame at 0, a sine, for its first half second and at 1, a
    // square, for its second: from its highest to its lowest, the modulation runs from 0 to 1.
    // The rebuild time, 3 ms to begin with, at 48 kHz.
    let every = (WavetableOscillator::REBUILD_MILLISECONDS * 48.0).round() as usize;
    let mut patch = Document::new();
    let table = patch.add(WavetableOscillator::hertz(test_table(), 110.0));
    let step = patch.add(Oscillator::hertz(1.0).shaped(Shape::Square));
    let output = patch.output();
    patch.connect(table.port(0), output.port(0)).unwrap();
    patch.modulate(step.port(0), table.port(WavetableOscillator::FRAME), 1.0, 0.0).unwrap();
    let rendered = render(&patch, CONFIG, &[30_000], &[]).left;

    let at_frame = |frame: f32| {
        let (played, _) =
            alone(WavetableOscillator { frame, ..WavetableOscillator::hertz(test_table(), 110.0) }, 30_000);
        played
    };
    let (sine, square) = (at_frame(0.0), at_frame(1.0));
    // The frame jumps at 24000; the wave is looked at again every 336 samples from the start.
    let from = 24_000usize.div_ceil(every) * every;
    // The LFO's first sample is on its own jump, halfway, so the first wave is built at a frame
    // of a half, and faded from at the next; from the second on, the frame is exactly 0.
    for n in 2 * every..30_000 {
        let expected = if n < from {
            sine[n]
        } else if n < from + every {
            let share = (n - from + 1) as f32 / every as f32;
            sine[n] + (square[n] - sine[n]) * share
        } else {
            square[n]
        };
        assert_eq!(rendered[n].to_bits(), (0.0 + expected).to_bits(), "at {n}: {} and {expected}", rendered[n]);
    }
}

fn one_sine() -> Arc<Wavetable> {
    Arc::new(Wavetable::from_harmonics(1, |_, h| if h == 1 { 1.0 } else { 0.0 }))
}

/// The A above middle C, from the start, held.
const A_HELD: [Event; 1] = [Event { at: 0, played: Played::Pressed { key: 69, velocity: 0.8 } }];

fn played(spec: WavetableOscillator, samples: usize) -> (Vec<f32>, Vec<f32>) {
    let mut patch = Document::new();
    let module = patch.add(spec);
    let output = patch.output();
    patch.connect(module.port(0), output.port(0)).unwrap();
    let rendered = render(&patch, CONFIG, &[samples], &A_HELD);
    (rendered.left, rendered.right)
}

/// What the oscillator plays from a key pressed `wait` samples in, for 4800 samples.
fn pressed_after(spec: WavetableOscillator, wait: usize) -> Vec<f32> {
    let mut patch = Document::new();
    let module = patch.add(spec);
    let output = patch.output();
    patch.connect(module.port(0), output.port(0)).unwrap();
    let press = [Event { at: wait, played: Played::Pressed { key: 69, velocity: 0.8 } }];
    render(&patch, CONFIG, &[wait + 4800], &press).left[wait..].to_vec()
}

#[test]
fn random_phases_by_note_are_the_same_whenever_the_note_and_by_time_are_not() {
    let scattered = |by_time: bool| WavetableOscillator {
        unison: 5,
        detune: 0.3,
        random_phase: 1.0,
        seed_by_time: by_time,
        // Following the key, going back to its start with every note, as a patch's does.
        ..WavetableOscillator::ratio(test_table(), 1.0)
    };
    // Notes wait whole chunks, so that where a chunk falls is the same for each.
    let chunks = |n: usize| n * calmsynth_engine::CHUNK;
    // By note, the first note on a voice draws the same phases however late it comes.
    assert_eq!(pressed_after(scattered(false), 0), pressed_after(scattered(false), chunks(30)));
    // By time, a note at another moment draws others, and the same moment the same again.
    let (now, later) = (pressed_after(scattered(true), chunks(30)), pressed_after(scattered(true), chunks(60)));
    assert_ne!(now, later);
    assert_eq!(now, pressed_after(scattered(true), chunks(30)));
    // And with nothing scattered, when the note comes and how changes nothing.
    let still = |by_time: bool| WavetableOscillator { random_phase: 0.0, ..scattered(by_time) };
    assert_eq!(pressed_after(still(true), 0), pressed_after(still(false), chunks(25)));
}

/// The player's seed draws other phases by note, the same every time for one seed; seed 0 as
/// before there were seeds.
#[test]
fn a_seed_draws_other_random_phases_the_same_every_time() {
    let seeded = |seed: u32| WavetableOscillator {
        unison: 5,
        detune: 0.3,
        random_phase: 1.0,
        seed,
        ..WavetableOscillator::ratio(test_table(), 1.0)
    };
    let (zero, three) = (pressed_after(seeded(0), 0), pressed_after(seeded(3), 0));
    assert_ne!(zero, three);
    assert_eq!(three, pressed_after(seeded(3), 0));
}

/// The unison's, the warp's, and the spectral warp's parameters each sit together in a category
/// (Rory, 5 October 2026), and a patch saved when the warp choices were called "warp" and
/// "spectral warp", as their amounts still are, loads as it was.
#[test]
fn the_unison_and_the_warps_are_in_categories_and_old_names_load() {
    let oscillator = WavetableOscillator {
        warp: PhaseWarp::Sync,
        spectral: SpectralWarp::HarmonicStretch,
        ..WavetableOscillator::ratio(test_table(), 1.0)
    };
    let category = |name: &str| {
        let input = oscillator.inputs().into_iter().find(|i| i.name == name).map(|i| i.category);
        let setting = oscillator.settings().into_iter().find(|s| s.name == name).map(|s| s.category);
        input.or(setting).unwrap_or_else(|| panic!("no {name}"))
    };
    for name in ["unison", "detune", "blend", "spread", "spread mode", "detune curve", "random phase", "random seed"] {
        assert_eq!(category(name), "unison", "{name}");
    }
    for name in ["warp", "warp phase", "warp mode"] {
        assert_eq!(category(name), "warp", "{name}");
    }
    for name in ["spectral warp", "spectral warp mode"] {
        assert_eq!(category(name), "spectral warp", "{name}");
    }
    let mut patch = Document::new();
    let module = patch.add(oscillator);
    let output = patch.output();
    patch.connect(module.port(0), output.port(0)).unwrap();
    let now = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&patch, None));
    let then = now
        .replace("\"warp mode\": \"sync\"", "\"warp\": \"sync\"")
        .replace("\"spectral warp mode\": \"harmonic stretch\"", "\"spectral warp\": \"harmonic stretch\"");
    assert_ne!(then, now, "the saved oscillator has its warps' modes");
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&then).unwrap()).unwrap();
    assert_eq!(calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&loaded, None)), now);
}

/// The gains of the middle pair and the rest, for so many pairs, by Vital's blend.
fn gains(blend: f32, pairs: usize) -> (f32, f32) {
    let middle = 1.0 - 0.6 * blend;
    let rest = 0.6 * (1.0 - (1.0 - blend) * (1.0 - blend));
    let gain = 1.0 / (middle * middle + rest * rest * (pairs - 1) as f32).sqrt();
    (gain * middle, gain * rest)
}

#[test]
fn copies_not_detuned_add_up_by_the_blend() {
    let (alone, _) = played(WavetableOscillator::ratio(one_sine(), 1.0), 2000);
    for copies in [3, 5] {
        let (together, _) = played(
            WavetableOscillator { detune: 0.0, ..WavetableOscillator::ratio(one_sine(), 1.0).copies(copies) },
            2000,
        );
        let (middle, rest) = gains(0.8, copies.div_ceil(2));
        let scale = middle + rest * (copies.div_ceil(2) - 1) as f32;
        for (n, (a, b)) in together.iter().zip(&alone).enumerate() {
            assert!((a - b * scale).abs() < 1e-5, "{copies} copies, at {n}: {a} and {b}");
        }
    }
}

#[test]
fn serums_blend_law_sets_the_copies_as_serum_does() {
    // Three copies not detuned and spread full: each channel holds the middle copy whole and one
    // other panned to it, 2.52218 times, all times 0.5 10^(-3 / 80), as read from Serum
    // (serum-notes/serum-unison.md), with w the blend squared.
    let (alone, _) = played(WavetableOscillator::ratio(one_sine(), 1.0), 2000);
    let whole = 0.5 * 10f32.powf(-3.0 / 80.0);
    for blend in [0.0f32, 0.5, 1.0] {
        let w = blend * blend;
        let middle = 0.957_95 * (0.997_85 - 0.553_66 * w);
        let rest = 0.957_95 * (0.044_37 + 1.284_1 * w - 0.737_64 * w * w);
        let (together, _) = played(
            WavetableOscillator {
                detune: 0.0,
                blend,
                spread: 1.0,
                serum_blend: true,
                ..WavetableOscillator::ratio(one_sine(), 1.0).copies(3)
            },
            2000,
        );
        let scale = whole * (middle + 2.0 * 1.261_09 * rest);
        for (n, (a, b)) in together.iter().zip(&alone).enumerate() {
            assert!((a - b * scale).abs() < 1e-4, "blend {blend}, at {n}: {a} and {b}");
        }
    }
}

#[test]
fn serums_pan_keeps_its_middle_copy_whole_and_leans_the_rest() {
    // Three copies not detuned at no spread: every copy whole in both channels; one copy alone is
    // as it is at any spread.
    let (alone, _) = played(WavetableOscillator::ratio(one_sine(), 1.0), 2000);
    let whole = 0.5 * 10f32.powf(-3.0 / 80.0);
    let (middle, rest) = (0.957_95 * 0.997_85, 0.957_95 * 0.044_37);
    let (left, right) = played(
        WavetableOscillator {
            detune: 0.0,
            blend: 0.0,
            spread: 0.0,
            serum_blend: true,
            ..WavetableOscillator::ratio(one_sine(), 1.0).copies(3)
        },
        2000,
    );
    let scale = whole * (middle + 2.0 * rest);
    for (n, ((a, b), c)) in left.iter().zip(&right).zip(&alone).enumerate() {
        assert!((a - c * scale).abs() < 1e-4 && (b - c * scale).abs() < 1e-4, "at {n}: {a} {b} and {c}");
    }
    for spread in [0.0f32, 0.5, 1.0] {
        let (one, _) = played(
            WavetableOscillator { spread, serum_blend: true, ..WavetableOscillator::ratio(one_sine(), 1.0) },
            2000,
        );
        for (n, (a, c)) in one.iter().zip(&alone).enumerate() {
            assert!((a - c).abs() < 1e-5, "spread {spread}, at {n}: {a} and {c}");
        }
    }
}

/// The level of the component at `frequency` in so many samples at 48 kHz.
fn level_at(samples: &[f32], frequency: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (n, &sample) in samples.iter().enumerate() {
        let angle = TAU * frequency * n as f64 / CONFIG.sample_rate;
        re += f64::from(sample) * libm::cos(angle);
        im += f64::from(sample) * libm::sin(angle);
    }
    2.0 * libm::sqrt(re * re + im * im) / samples.len() as f64
}

#[test]
fn detuned_copies_sound_where_they_should() {
    // Three copies a semitone out: the middle one in both channels, the sharp one on the left
    // and the flat one on the right, as the first detuned pair is.
    let (left, right) =
        played(WavetableOscillator { detune: 1.0, ..WavetableOscillator::ratio(one_sine(), 1.0).copies(3) }, 48_000);
    let (middle, rest) = gains(0.8, 2);
    let (sharp, flat) = (440.0 * 2f64.powf(1.0 / 12.0), 440.0 / 2f64.powf(1.0 / 12.0));
    let near = |a: f64, b: f32| (a - f64::from(b)).abs() < 0.02;
    for (side, (samples, here, there)) in [(&left, sharp, flat), (&right, flat, sharp)].into_iter().enumerate() {
        let (at_note, at_here, at_there) =
            (level_at(samples, 440.0), level_at(samples, here), level_at(samples, there));
        assert!(near(at_note, middle), "side {side}: {at_note} at the note");
        assert!(near(at_here, rest), "side {side}: {at_here} where its copy is");
        assert!(at_there < 0.02, "side {side}: {at_there} where the other's is");
    }
}

#[test]
fn serums_detune_laws_place_the_copies_as_serum_does() {
    // Five copies 2 semitones out by Serum's exp: the inner pair at a quarter of the way, 0.5
    // semitones, and the outer at 2; Serum's sides go from the outermost pair in, its sharp copy
    // on the left and the inner pair's flat one, as measured on its renders. Two by
    // Serum's random: the left 0.7305 of the way up and the right 0.262 down, as measured.
    let at = |semitones: f64| 440.0 * 2f64.powf(semitones / 12.0);
    for (law, copies, left_at, right_at) in
        [(2, 5, vec![-0.5, 2.0], vec![0.5, -2.0]), (4, 2, vec![0.7305 * 2.0], vec![-0.262 * 2.0])]
    {
        let (left, right) = played(
            WavetableOscillator {
                detune: 2.0,
                detune_law: law,
                ..WavetableOscillator::ratio(one_sine(), 1.0).copies(copies)
            },
            48_000,
        );
        for (samples, here, there) in [(&left, &left_at, &right_at), (&right, &right_at, &left_at)] {
            for &s in here {
                assert!(level_at(samples, at(s)) > 0.2, "law {law}: nothing at {s} semitones where a copy is");
            }
            for &s in there {
                assert!(level_at(samples, at(s)) < 0.02, "law {law}: a copy at {s} semitones on the wrong side");
            }
        }
    }
}

#[test]
fn no_spread_makes_the_two_channels_the_same() {
    let (left, right) = played(
        WavetableOscillator { detune: 1.0, spread: 0.0, ..WavetableOscillator::ratio(one_sine(), 1.0).copies(4) },
        4000,
    );
    assert!(left.iter().any(|sample| sample.abs() > 0.1));
    for (n, (a, b)) in left.iter().zip(&right).enumerate() {
        assert_eq!(a.to_bits(), b.to_bits(), "at {n}: {a} and {b}");
    }
}

/// How much of a lane stays on its side and how much crosses, at a width w of the field: equal
/// power, sin and cos of pi (1 + w) / 4.
fn panned(width: f64) -> (f64, f64) {
    let angle = std::f64::consts::PI * (1.0 + width) / 4.0;
    (libm::sin(angle), libm::cos(angle))
}

#[test]
fn spaced_copies_sound_at_their_places() {
    // Five copies, the detune not curved: the middle at the note, the first pair half a semitone
    // out at half the spread, its left sharp, and the second a semitone out at the whole of it,
    // its left flat (Rory, 5 October 2026).
    for spread in [1.0f32, 0.5] {
        let (left, right) = played(
            WavetableOscillator {
                detune: 1.0,
                detune_power: 0.0,
                spread,
                spread_mode: SpreadMode::Spaced,
                ..WavetableOscillator::ratio(one_sine(), 1.0).copies(5)
            },
            48_000,
        );
        let (middle, rest) = gains(0.8, 3);
        let (middle, rest) = (f64::from(middle), f64::from(rest));
        let semitones = |s: f64| 440.0 * 2f64.powf(s / 12.0);
        let spread = f64::from(spread);
        let (inner, outer) = (panned(0.5 * spread), panned(spread));
        // The middle copy is the same in both lanes, so each side has both.
        let centre = panned(spread);
        let expected = [
            (semitones(0.0), middle * (centre.0 + centre.1), middle * (centre.0 + centre.1)),
            (semitones(0.5), rest * inner.0, rest * inner.1),
            (semitones(-0.5), rest * inner.1, rest * inner.0),
            (semitones(-1.0), rest * outer.0, rest * outer.1),
            (semitones(1.0), rest * outer.1, rest * outer.0),
        ];
        for (frequency, on_left, on_right) in expected {
            let (l, r) = (level_at(&left, frequency), level_at(&right, frequency));
            assert!(
                (l - on_left).abs() < 0.02 && (r - on_right).abs() < 0.02,
                "spread {spread}, {frequency} Hz: {l} and {r}, not {on_left} and {on_right}"
            );
        }
    }
}

#[test]
fn spaced_and_sides_are_the_same_up_to_three_copies_and_with_no_spread() {
    let with = |copies, spread, spread_mode| {
        played(
            WavetableOscillator {
                detune: 0.7,
                spread,
                spread_mode,
                random_phase: 1.0,
                ..WavetableOscillator::ratio(test_table(), 1.0).copies(copies)
            },
            4000,
        )
    };
    for copies in [1, 2, 3] {
        assert_eq!(with(copies, 0.6, SpreadMode::Sides), with(copies, 0.6, SpreadMode::Spaced), "{copies} copies");
    }
    for copies in [4, 7, 16] {
        let (sides, spaced) = (with(copies, 0.0, SpreadMode::Sides), with(copies, 0.0, SpreadMode::Spaced));
        for (a, b) in sides.0.iter().chain(&sides.1).zip(spaced.0.iter().chain(&spaced.1)) {
            assert!((a - b).abs() < 1e-5, "{copies} copies: {a} and {b}");
        }
        assert_ne!(with(copies, 1.0, SpreadMode::Sides), with(copies, 1.0, SpreadMode::Spaced));
    }
}

#[test]
fn a_synced_spaced_unison_with_no_spread_is_the_synced_sides() {
    // The sync's smoothing of each reset crosses between the sides as the lanes do.
    let synced = |spread_mode| {
        let mut patch = Document::new();
        let leader = patch.add(WavetableOscillator::ratio(one_sine(), 1.0));
        let follower = patch.add(WavetableOscillator {
            detune: 0.4,
            spread: 0.0,
            spread_mode,
            random_phase: 1.0,
            sync: SyncMode::Hard,
            ..WavetableOscillator::ratio(test_table(), 1.7).copies(6)
        });
        let output = patch.output();
        patch.connect(leader.port(WavetableOscillator::PHASE_OUT), follower.port(WavetableOscillator::SYNC)).unwrap();
        patch.connect(follower.port(0), output.port(0)).unwrap();
        let rendered = render(&patch, CONFIG, &[4000], &A_HELD);
        (rendered.left, rendered.right)
    };
    let (sides, spaced) = (synced(SpreadMode::Sides), synced(SpreadMode::Spaced));
    assert!(sides.0.iter().any(|sample| sample.abs() > 0.1));
    for (a, b) in sides.0.iter().chain(&sides.1).zip(spaced.0.iter().chain(&spaced.1)) {
        assert!((a - b).abs() < 1e-5, "{a} and {b}");
    }
}

#[test]
fn random_phases_take_copies_apart() {
    // Two copies at no detune are one on each side, alike unless their phases are drawn.
    let pair = |random_phase| {
        played(
            WavetableOscillator { detune: 0.0, random_phase, ..WavetableOscillator::ratio(one_sine(), 1.0).copies(2) },
            2000,
        )
    };
    let (left, right) = pair(0.0);
    assert_eq!(left, right);
    let (left, right) = pair(1.0);
    let apart = left.iter().zip(&right).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(apart > 0.01, "the two sides are {apart} apart at most");
}

#[test]
fn the_sharpest_copy_folds_nothing_back() {
    // A saw at 5.5 kHz, three copies two semitones out. Built for the middle copy, the wave
    // would keep four harmonics, and the sharp copy's fourth, at 24.7 kHz, would fold back to
    // 23.3 kHz; built for the sharpest, it keeps three.
    let sharp = 5500.0 * 2f64.powf(2.0 / 12.0);
    let (left, _) = alone(
        WavetableOscillator { frame: 0.5, detune: 2.0, ..WavetableOscillator::hertz(test_table(), 5500.0).copies(3) },
        48_000,
    );
    let at_sharp = level_at(&left, sharp);
    assert!(at_sharp > 0.1, "the sharp copy is at {at_sharp}");
    let folded = level_at(&left, CONFIG.sample_rate - 4.0 * sharp);
    assert!(folded < 1e-4, "{folded} folded back");
}

#[test]
fn sync_at_twice_plays_a_sine_an_octave_up() {
    // At 0.625 sync reads twice as fast, at frac(2u - 0.5): a sine an octave up, turned over.
    let (synced, _) = alone(
        WavetableOscillator {
            warp_amount: 0.625,
            ..WavetableOscillator::hertz(one_sine(), 330.0).warped(PhaseWarp::Sync)
        },
        4800,
    );
    let (octave, _) = alone(Oscillator::hertz(660.0), 4800);
    for (n, (a, b)) in synced.iter().zip(&octave).enumerate() {
        assert!((a + b).abs() < 1e-4, "at {n}: {a} and {b}");
    }
}

#[test]
fn sync_builds_its_wave_for_the_speed_it_reads_at() {
    // A saw at 5 kHz, synced to twice: read at 10 kHz, its wave must keep two harmonics. With
    // four, the third and fourth would fold back to 18 and 8 kHz.
    let (synced, _) = alone(
        WavetableOscillator {
            frame: 0.5,
            warp_amount: 0.625,
            ..WavetableOscillator::hertz(test_table(), 5000.0).warped(PhaseWarp::Sync)
        },
        48_000,
    );
    let at_octave = level_at(&synced, 10_000.0);
    assert!(at_octave > 0.3, "the octave is at {at_octave}");
    for folded in [18_000.0, 8_000.0] {
        let level = level_at(&synced, folded);
        assert!(level < 1e-4, "{level} at {folded} Hz");
    }
}

#[test]
fn pulse_width_is_silent_between_its_pulses() {
    // At 0.75 the whole wave plays in the quarter of the cycle round its start: from an eighth
    // before to an eighth after. 120 Hz at 48 kHz is 400 samples a cycle.
    let (played, _) = alone(
        WavetableOscillator {
            warp_amount: 0.75,
            ..WavetableOscillator::hertz(one_sine(), 120.0).warped(PhaseWarp::PulseWidth)
        },
        4000,
    );
    for (n, &sample) in played.iter().enumerate() {
        let u = (n % 400) as f64 / 400.0;
        if (0.13..0.87).contains(&u) {
            assert_eq!(sample.abs(), 0.0, "at {n}, {u} of the cycle: {sample}");
        }
    }
    let pulse = played.iter().map(|sample| sample.abs()).fold(0.0f32, f32::max);
    assert!(pulse > 0.9, "the pulse reaches {pulse}");
}

#[test]
fn vocode_keeps_a_formant_where_it_is_in_hertz() {
    // A table whose only harmonic is its ninth, 388 Hz at the table's own fundamental. Played
    // at three times that fundamental, vocode reads harmonic 3 from the table's 9: the formant
    // stays at 388 Hz, where plain playing would put it at 1163.
    let ninth = Arc::new(Wavetable::from_harmonics(1, |_, h| if h == 9 { 1.0 } else { 0.0 }));
    let played = 3.0 * TABLE_FUNDAMENTAL;
    let (vocoded, _) = alone(WavetableOscillator::hertz(ninth, played).spectrally(SpectralWarp::Vocode), 48_000);
    let formant = level_at(&vocoded[4800..], 9.0 * TABLE_FUNDAMENTAL);
    assert!(formant > 0.5, "the formant is at {formant}");
    let where_plain_would_be = level_at(&vocoded[4800..], 9.0 * played);
    assert!(where_plain_would_be < 1e-2, "{where_plain_would_be} at the ninth of the note");
}

#[test]
fn a_jump_in_the_spectral_warp_is_heard() {
    // A saw at 110 Hz, low-passed to all at first and to its first two harmonics after a
    // square LFO's half cycle; the frame never moves, so only the amount can build a new wave.
    let mut patch = Document::new();
    let table = patch.add(WavetableOscillator {
        frame: 0.5,
        spectral: SpectralWarp::LowPass,
        spectral_amount: 0.0,
        ..WavetableOscillator::hertz(test_table(), 110.0)
    });
    let step = patch.add(Oscillator::hertz(1.0).shaped(Shape::Square));
    let output = patch.output();
    patch.connect(table.port(0), output.port(0)).unwrap();
    // The amount rests at nothing, and from its highest to its lowest the modulation runs from
    // 1 to 0.1: a cut at 3.
    patch.modulate(step.port(0), table.port(WavetableOscillator::SPECTRAL), 0.1, 1.0).unwrap();
    let played = render(&patch, CONFIG, &[48_000], &[]).left;
    let (before, after) = (&played[4800..24_000], &played[28_800..48_000]);
    assert!(level_at(before, 550.0) > 0.05, "the fifth harmonic before the jump");
    assert!(level_at(after, 550.0) < 1e-3, "the fifth harmonic after the jump");
    assert!(level_at(after, 110.0) > 0.3, "the fundamental after the jump");
}

#[test]
fn quality_in_steps_keeps_the_count_of_harmonics_at_the_step_below() {
    // A saw at 237.5 Hz has room for 101 harmonics below 24 kHz. Exactly, it keeps them all;
    // in eighths of an octave, the steps round it are floor(2^(53/8)) = 98 and 107, so it keeps
    // 98, and the 100th, at 23750 Hz, is gone. 19200 samples hold exactly 95 cycles.
    let saw = |steps_an_octave| WavetableOscillator {
        frame: 0.5,
        steps_an_octave,
        ..WavetableOscillator::hertz(test_table(), 237.5)
    };
    let (exact, _) = alone(saw(0), 19_200);
    let (stepped, _) = alone(saw(8), 19_200);
    let at_100 = (level_at(&exact, 23_750.0), level_at(&stepped, 23_750.0));
    assert!(at_100.0 > 0.004, "exactly, the 100th harmonic is at {}", at_100.0);
    assert!(at_100.1 < 0.000_4, "in steps, the 100th harmonic is at {}", at_100.1);
    let at_98 = (level_at(&exact, 98.0 * 237.5), level_at(&stepped, 98.0 * 237.5));
    assert!((at_98.0 - at_98.1).abs() < 1e-4, "the 98th harmonic is kept in both: {at_98:?}");
}

/// A wavetable oscillator at a fixed frequency, with its interpolation.
fn between(table: Arc<Wavetable>, hertz: f64, frame: f32, how: FrameInterpolation) -> WavetableOscillator {
    WavetableOscillator { frame, interpolation: how, ..WavetableOscillator::hertz(table, hertz) }
}

#[test]
fn a_smoothed_step_plays_the_nearer_frame_alone() {
    // The test table's frames are a sine, a saw, and a square: 0.2 is nearer the sine, and 0.3
    // nearer the saw.
    for (frame, nearest) in [(0.2, 0.0), (0.3, 0.5), (0.9, 1.0)] {
        let (stepped, _) = alone(between(test_table(), 110.0, frame, FrameInterpolation::SmoothedStep), 2000);
        let (plain, _) = alone(between(test_table(), 110.0, nearest, FrameInterpolation::Crossfade), 2000);
        assert!(stepped.iter().zip(&plain).all(|(a, b)| a.to_bits() == b.to_bits()), "at {frame}");
    }
}

#[test]
fn an_instant_step_goes_to_its_new_frame_at_once() {
    // As a_jump_in_the_frame_is_faded_over_from_the_next_wave, with no fade: as soon as the
    // frame is past the saw, the square is played. The LFO's jump at 24000 is smoothed over a
    // sample either side, where the frame passes the saw, the nearest frame to a half.
    let every = 336;
    let mut patch = Document::new();
    let table = patch.add(between(test_table(), 110.0, 0.0, FrameInterpolation::InstantStep));
    let step = patch.add(Oscillator::hertz(1.0).shaped(Shape::Square));
    let output = patch.output();
    patch.connect(table.port(0), output.port(0)).unwrap();
    patch.modulate(step.port(0), table.port(WavetableOscillator::FRAME), 1.0, 0.0).unwrap();
    let rendered = render(&patch, CONFIG, &[30_000], &[]).left;
    let (sine, _) = alone(between(test_table(), 110.0, 0.0, FrameInterpolation::Crossfade), 30_000);
    let (square, _) = alone(between(test_table(), 110.0, 1.0, FrameInterpolation::Crossfade), 30_000);
    for n in 2 * every..30_000 {
        let expected = match n {
            ..23_999 => sine[n],
            23_999..24_002 => continue,
            _ => square[n],
        };
        assert_eq!(rendered[n].to_bits(), (0.0 + expected).to_bits(), "at {n}");
    }
}

#[test]
fn spectral_interpolation_keeps_a_harmonic_whose_phase_turns_over() {
    // The same sine in both frames, the second turned over: crossfaded, the two cancel halfway;
    // spectrally, the sine turns a quarter of the way round and stays as loud.
    let table = Arc::new(Wavetable::from_harmonics(2, |frame, h| match (frame, h) {
        (0, 1) => 1.0,
        (1, 1) => -1.0,
        _ => 0.0,
    }));
    let (faded, _) = alone(between(Arc::clone(&table), 480.0, 0.5, FrameInterpolation::Crossfade), 4800);
    let (turned, _) = alone(between(table, 480.0, 0.5, FrameInterpolation::Spectral), 4800);
    let loudest = faded.iter().fold(0.0f32, |most, x| most.max(x.abs()));
    assert!(loudest < 1e-5, "crossfaded, the sine is at {loudest}");
    let level = level(&turned, 48);
    assert!((level - 1.0).abs() < 1e-3, "spectrally, the sine is at {level}");
}

#[test]
fn a_sweep_takes_the_low_harmonics_over_first_or_last() {
    // The first frame has the first and the 32nd harmonics, five octaves apart; the second has
    // nothing. At a sweep of 1, each harmonic steps over at its octave's tenth of the way, the
    // first at once and the 32nd halfway; at -1, the 32nd halfway and the first at the end.
    let table =
        Arc::new(Wavetable::from_harmonics(2, |frame, h| if frame == 0 && (h == 1 || h == 32) { 1.0 } else { 0.0 }));
    let swept = |frame: f32, sweep: f32| {
        let (played, _) = alone(
            WavetableOscillator { sweep, ..between(Arc::clone(&table), 100.0, frame, FrameInterpolation::Sweep) },
            4800,
        );
        (level(&played, 10), level(&played, 320))
    };
    let (first, last) = swept(0.25, 1.0);
    assert!(first < 1e-4 && (last - 1.0).abs() < 1e-3, "lows first: {first} and {last}");
    let (first, last) = swept(0.75, -1.0);
    assert!((first - 1.0).abs() < 1e-3 && last < 1e-4, "highs first: {first} and {last}");
    // At 0 it is a crossfade.
    let (first, last) = swept(0.25, 0.0);
    assert!((first - 0.75).abs() < 1e-3 && (last - 0.75).abs() < 1e-3, "{first} and {last}");
}

#[test]
fn aliased_quality_keeps_what_folds_back() {
    // The saw at 5 kHz, as a_saw_near_half_the_sample_rate_folds_back_almost_nothing has it, but
    // with every harmonic: the fifth, at 25 kHz, folds back to 23 kHz, bin 2300 of 4800.
    let saw = WavetableOscillator {
        frame: 0.5,
        steps_an_octave: ALIASED,
        ..WavetableOscillator::hertz(test_table(), 5000.0)
    };
    let (played, _) = alone(saw, 4800 + 4800);
    let folded = level(&played[4800..], 2300);
    let expected = 2.0 / (std::f64::consts::PI * 5.0);
    // The 43rd folds to the same place, so the level is only near the fifth's.
    assert!((folded - expected).abs() < 0.01, "the fifth harmonic folded is at {folded}");
}

/// A table of a sine and then silence: between them, the sine at 1 minus the frame.
fn sine_to_silence() -> Arc<Wavetable> {
    Arc::new(Wavetable::from_harmonics(2, |frame, h| if frame == 0 && h == 1 { 1.0 } else { 0.0 }))
}

/// `spec` at 1 kHz on [`sine_to_silence`], its frame moved from 0 to 1 by a sine at `hertz`, a
/// second of it after the first tenth.
fn frame_moved(spec: WavetableOscillator, hertz: f64) -> Vec<f32> {
    let mut patch = Document::new();
    let table = patch.add(spec);
    let mover = patch.add(Oscillator::hertz(hertz));
    let output = patch.output();
    patch.connect(table.port(0), output.port(0)).unwrap();
    patch.modulate(mover.port(0), table.port(WavetableOscillator::FRAME), 0.0, 1.0).unwrap();
    render(&patch, CONFIG, &[52_800], &[]).left[4800..].to_vec()
}

/// sin(pi x) / (pi x).
fn sinc(x: f64) -> f64 {
    libm::sin(std::f64::consts::PI * x) / (std::f64::consts::PI * x)
}

#[test]
fn the_audio_rate_crossfade_follows_a_frame_moved_at_150_hz() {
    // The sine at 1 kHz times 1 - (0.5 + 0.5 sin 150 Hz): the carrier at a half and sidebands at
    // 850 and 1150 Hz, a quarter each, and nothing folded back to 950 or 1050.
    let played = frame_moved(between(sine_to_silence(), 1000.0, 0.0, FrameInterpolation::AudioRateCrossfade), 150.0);
    let carrier = level(&played, 1000);
    assert!((carrier - 0.5).abs() < 1e-3, "the carrier at {carrier}");
    for side in [850, 1150] {
        let heard = level(&played, side);
        assert!((heard - 0.25).abs() < 1e-3, "{side} Hz at {heard}");
    }
    for folded in [950, 1050] {
        let heard = level(&played, folded);
        assert!(heard < 1e-4, "{folded} Hz at {heard}");
    }
}

#[test]
fn a_frame_moved_past_half_the_rebuild_rate_folds_back() {
    // Rebuilt every 5 ms, the frame is looked at 200 times a second and faded between looks in
    // straight lines, which passes a movement at f by sinc^2(f / 200) and folds 150 Hz to 50:
    // sidebands at 950 and 1050 Hz of a quarter times sinc^2(1/4), 0.2026, and what is left at
    // 850 and 1150 a quarter times sinc^2(3/4), 0.0225.
    let played = frame_moved(
        WavetableOscillator {
            rebuild_milliseconds: 5.0,
            ..between(sine_to_silence(), 1000.0, 0.0, FrameInterpolation::Crossfade)
        },
        150.0,
    );
    for (sides, expected) in [([950, 1050], 0.25 * sinc(0.25).powi(2)), ([850, 1150], 0.25 * sinc(0.75).powi(2))] {
        for side in sides {
            let heard = level(&played, side);
            assert!((heard - expected).abs() < 0.01 * expected, "{side} Hz at {heard}, where {expected} was expected");
        }
    }
}

#[test]
fn a_rebuild_time_of_1_ms_follows_a_frame_moved_at_200_hz() {
    // Looked at 1000 times a second, 200 Hz comes through at sinc^2(1/5), 0.875 of its depth.
    // The looks also leave images of the movement at 1000 k +- 200 Hz, at sinc^2 of their own
    // frequency over 1000, and those at 1800 and 2200 Hz fall on the sidebands from the far side
    // of 0 (1000 - 1800 = -800): measured, 800 Hz at 0.2162, which is 0.2188 less
    // 0.25 sinc^2(1.8) = 0.0027.
    let played = frame_moved(
        WavetableOscillator {
            rebuild_milliseconds: 1.0,
            ..between(sine_to_silence(), 1000.0, 0.0, FrameInterpolation::Crossfade)
        },
        200.0,
    );
    let expected = 0.25 * sinc(0.2).powi(2);
    let images = 0.25 * sinc(1.8).powi(2);
    for side in [800, 1200] {
        let heard = level(&played, side);
        assert!((heard - expected).abs() < images + 1e-4, "{side} Hz at {heard}, where {expected} was expected");
    }
}

#[test]
fn the_audio_rate_crossfade_on_a_still_frame_plays_as_the_crossfade_does() {
    // Between the sine and the saw. Low, the mipmaps are a whole frame long, as a built wave is,
    // and differ only by rounding; at 2 kHz the saw's 11 harmonics are kept in 256 samples, and
    // the cubic's error is under a thousandth of the highest.
    for (hertz, bound) in [(110.0, 1e-5), (2000.0, 2e-4)] {
        let (mipmapped, _) = alone(between(test_table(), hertz, 0.3, FrameInterpolation::AudioRateCrossfade), 9600);
        let (built, _) = alone(between(test_table(), hertz, 0.3, FrameInterpolation::Crossfade), 9600);
        let apart = mipmapped.iter().zip(&built).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(apart < bound, "at {hertz} Hz they are {apart} apart");
    }
}

#[test]
fn the_audio_rate_crossfade_folds_back_almost_nothing() {
    // As a_saw_near_half_the_sample_rate_folds_back_almost_nothing, from the mipmaps.
    let (played, _) = alone(between(test_table(), 5000.0, 0.5, FrameInterpolation::AudioRateCrossfade), 4800 + 4800);
    let played = &played[4800..];
    assert!(level(played, 500) > 0.5);
    for bin in (50..2400).step_by(50).filter(|bin| bin % 500 != 0) {
        let folded = level(played, bin);
        assert!(folded < 1e-4, "{folded} at bin {bin}");
    }
}

#[test]
fn the_audio_rate_crossfade_has_no_spectral_warp() {
    let play = |spectral| {
        alone(
            WavetableOscillator {
                spectral,
                spectral_amount: 0.0,
                ..between(test_table(), 220.0, 0.4, FrameInterpolation::AudioRateCrossfade)
            },
            4800,
        )
        .0
    };
    let (plain, warped) = (play(SpectralWarp::None), play(SpectralWarp::LowPass));
    assert!(plain.iter().zip(&warped).all(|(a, b)| a.to_bits() == b.to_bits()));
    let spec = between(test_table(), 220.0, 0.4, FrameInterpolation::AudioRateCrossfade);
    let warp = spec.inputs().into_iter().find(|input| input.name == "spectral warp").unwrap();
    assert!(!warp.used, "the spectral warp input is shown as not used");
}

#[test]
fn the_rebuild_time_is_any_time_above_nothing() {
    use calmsynth_engine::settings::SettingChange;
    let spec = WavetableOscillator::hertz(test_table(), 220.0);
    for refused in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(spec.with_setting("rebuild time", &SettingChange::Number(refused)).is_err(), "{refused}");
    }
    for taken in [1e-6, 0.25, 7.0, 1000.0] {
        let changed = spec.with_setting("rebuild time", &SettingChange::Number(taken)).unwrap();
        let shown = changed.settings().into_iter().find(|setting| setting.name == "rebuild time").unwrap();
        assert_eq!(
            shown.value,
            calmsynth_engine::settings::SettingValue::Number { value: taken, unit: "milliseconds" }
        );
    }
}

/// What a module at the output gives from its output `port`, left, with nothing played.
fn alone_from(spec: impl ModuleSpec + 'static, port: usize, samples: usize) -> Vec<f32> {
    let mut patch = Document::new();
    let module = patch.add(spec);
    let output = patch.output();
    patch.connect(module.port(port), output.port(0)).unwrap();
    render(&patch, CONFIG, &[samples], &[]).left
}

#[test]
fn the_phase_output_rises_through_0_at_the_start_of_each_cycle() {
    // At 480 Hz a cycle is 100 samples.
    let phase = alone_from(WavetableOscillator::hertz(one_sine(), 480.0), WavetableOscillator::PHASE_OUT, 1000);
    for (n, &at) in phase.iter().enumerate() {
        let u = (n % 100) as f32 / 100.0;
        let expected = if u < 0.5 { u } else { u - 1.0 };
        assert!((at - expected).abs() < 1e-6, "at {n}: {at} and {expected}");
    }
}

/// A saw at `hertz`, synced as `mode` and `smoothing` have it to a sine oscillator's phase at
/// `master` hertz, left, over so many samples.
fn synced(hertz: f64, master: f64, mode: SyncMode, smoothing: SyncSmoothing, window: f32, samples: usize) -> Vec<f32> {
    let mut patch = Document::new();
    let leader = patch.add(WavetableOscillator::hertz(one_sine(), master));
    let follower = patch.add(WavetableOscillator {
        frame: 0.5,
        sync: mode,
        sync_smoothing: smoothing,
        sync_window: window,
        ..WavetableOscillator::hertz(test_table(), hertz)
    });
    let output = patch.output();
    patch.connect(leader.port(WavetableOscillator::PHASE_OUT), follower.port(WavetableOscillator::SYNC)).unwrap();
    patch.connect(follower.port(0), output.port(0)).unwrap();
    render(&patch, CONFIG, &[samples], &[]).left
}

#[test]
fn hard_sync_repeats_at_the_leaders_period() {
    // The leader at 300 Hz, 160 samples a cycle; the saw at 1234.5 Hz, 4.115 cycles in 160.
    let hard = synced(1234.5, 300.0, SyncMode::Hard, SyncSmoothing::None, 0.5, 4000);
    let free = synced(1234.5, 300.0, SyncMode::Off, SyncSmoothing::None, 0.5, 4000);
    let apart =
        |played: &[f32], by: usize| (1000..3500).map(|n| (played[n] - played[n + by]).abs()).fold(0.0f32, f32::max);
    assert!(apart(&hard, 160) < 1e-5, "synced, {} apart", apart(&hard, 160));
    assert!(apart(&free, 160) > 0.1, "free, {} apart", apart(&free, 160));
}

#[test]
fn reverse_sync_repeats_at_twice_the_leaders_period() {
    let reverse = synced(1234.5, 300.0, SyncMode::Reverse, SyncSmoothing::None, 0.5, 4000);
    let apart = |by: usize| (1000..3500).map(|n| (reverse[n] - reverse[n + by]).abs()).fold(0.0f32, f32::max);
    assert!(apart(320) < 1e-5, "{} apart at two cycles", apart(320));
    assert!(apart(160) > 0.1, "{} apart at one", apart(160));
}

#[test]
fn a_window_of_0_never_syncs_and_of_1_always_does() {
    let same = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits());
    let at = |mode, window| synced(1234.5, 300.0, mode, SyncSmoothing::None, window, 4000);
    assert!(same(&at(SyncMode::Window, 0.0), &at(SyncMode::Off, 0.0)));
    assert!(same(&at(SyncMode::Window, 1.0), &at(SyncMode::Hard, 0.0)));
    assert!(!same(&at(SyncMode::Window, 0.5), &at(SyncMode::Hard, 0.0)));
}

#[test]
fn smoothing_a_reset_folds_back_less() {
    // The leader at 1010 Hz, so the synced saw's harmonics fall on every 101st bin of 4800
    // samples, ten hertz a bin; whatever falls between them folded back. Below 2 kHz, where
    // folding back is heard most, smoothing takes it down by 20 dB and more.
    let folded = |smoothing, top: usize| {
        let played = synced(2700.0, 1010.0, SyncMode::Hard, smoothing, 0.5, 9600);
        let played = &played[4800..];
        (1..top).filter(|bin| bin % 101 != 0).map(|bin| level(played, bin).powi(2)).sum::<f64>()
    };
    for (top, by) in [(200, 100.0), (1200, 30.0), (2400, 3.0)] {
        let (raw, smooth) = (folded(SyncSmoothing::None, top), folded(SyncSmoothing::Smooth, top));
        assert!(smooth * by < raw, "to bin {top}: raw {raw:e}, smoothed {smooth:e}");
    }
}

#[test]
fn smoothing_is_on_time_and_changes_nothing_without_a_reset() {
    let smooth = synced(1234.5, 0.0, SyncMode::Hard, SyncSmoothing::Smooth, 0.5, 1000);
    let raw = synced(1234.5, 0.0, SyncMode::Hard, SyncSmoothing::None, 0.5, 1000);
    let free = synced(1234.5, 0.0, SyncMode::Off, SyncSmoothing::None, 0.5, 1000);
    let same = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits());
    assert!(same(&smooth, &raw) && same(&raw, &free));
}

#[test]
fn reverse_sync_is_smoothed_where_it_turns() {
    // Turning round bends the slope and does not jump, nor change how the wave curves, so even
    // unsmoothed it folds back little, about -68 dB below 2 kHz here; smoothing the bend takes
    // off about 2 dB more.
    let folded = |smoothing| {
        let played = synced(2700.0, 1010.0, SyncMode::Reverse, smoothing, 0.5, 14_400);
        // Reversing, the wave repeats every two cycles of the leader, at 505 Hz: in 9600
        // samples, five hertz a bin, every 101st bin. Below 2 kHz.
        let played = &played[4800..];
        (1..400).filter(|bin| bin % 101 != 0).map(|bin| level(played, bin).powi(2)).sum::<f64>()
    };
    let (raw, smooth) = (folded(SyncSmoothing::None), folded(SyncSmoothing::Smooth));
    assert!(raw < 1e-6 && smooth < 0.8 * raw, "raw {raw:e}, smoothed {smooth:e}");
}

#[test]
fn a_newly_chosen_spectral_warp_starts_at_its_neutral_amount_whatever_rest_the_patch_kept() {
    // A patch saved and loaded keeps every rest, the warp's 0 among them.
    let mut patch = Document::new();
    let table = patch.add(WavetableOscillator::hertz(test_table(), 220.0));
    let warp = table.port(WavetableOscillator::SPECTRAL);
    patch.set_rest(warp, 0.0).unwrap();
    let choose = |patch: &mut Document, chosen: u32| {
        calmsynth_editing::edit(
            patch,
            calmsynth_protocol::Command::SetSetting {
                module: table.number(),
                setting: "spectral warp mode".into(),
                value: calmsynth_protocol::SettingChange::Choice { chosen },
            },
        )
        .unwrap();
    };
    choose(&mut patch, 1);
    assert_eq!(patch.rest(warp), Some(SpectralWarp::Vocode.neutral()));
    // The same mode chosen again keeps the amount the player gave it.
    patch.set_rest(warp, 0.8).unwrap();
    choose(&mut patch, 1);
    assert_eq!(patch.rest(warp), Some(0.8));
}

/// A carrier and a source, the source's copies into the carrier's copy FM at `depth`, the
/// carrier heard; or, `by_phase`, the source's sound into the carrier's phase instead.
fn copy_fm(
    carrier: WavetableOscillator,
    source: WavetableOscillator,
    depth: f32,
    by_phase: bool,
) -> (Vec<f32>, Vec<f32>) {
    let mut patch = Document::new();
    let source = patch.add(source);
    let carrier = patch.add(carrier);
    let output = patch.output();
    if by_phase {
        patch.connect(source.port(WavetableOscillator::AUDIO_OUT), carrier.port(WavetableOscillator::PHASE)).unwrap();
    } else {
        patch
            .connect(source.port(WavetableOscillator::COPIES_OUT), carrier.port(WavetableOscillator::COPY_FM))
            .unwrap();
    }
    patch.set_rest(carrier.port(WavetableOscillator::COPY_FM_DEPTH), depth).unwrap();
    patch.connect(carrier.port(0), output.port(0)).unwrap();
    let rendered = render(&patch, CONFIG, &[9600], &A_HELD);
    (rendered.left, rendered.right)
}

#[test]
fn copy_fm_from_one_copy_is_the_phase_moved_by_its_sound_on_every_copy() {
    // A lone source copy at unit level is its sound, so at a depth of 1 every carrier copy, one
    // or four, hears what the phase input would: the same bits.
    let source = WavetableOscillator::ratio(one_sine(), 1.5);
    for copies in [1, 4] {
        let carrier = WavetableOscillator { detune: 0.5, ..WavetableOscillator::ratio(one_sine(), 1.0).copies(copies) };
        let (left, right) = copy_fm(carrier.clone(), source.clone(), 1.0, false);
        let (phase_left, phase_right) = copy_fm(carrier, source.clone(), 1.0, true);
        calmsynth_testing::assert_same_bits(&left, &phase_left);
        calmsynth_testing::assert_same_bits(&right, &phase_right);
    }
}

#[test]
fn copy_fm_pairs_each_copy_with_the_source_s_of_the_same_rank() {
    // Two copies a semitone either way, both sides: the flat carrier hears the flat source and
    // the sharp the sharp, so the first upper sidebands are at twice each copy's pitch, and
    // nothing at twice the note, where a flat copy heard by a sharp one would be.
    let pair = || WavetableOscillator { detune: 1.0, ..WavetableOscillator::ratio(one_sine(), 1.0).copies(2) };
    let (left, right) = copy_fm(pair(), pair(), 0.05, false);
    let both: Vec<f32> = left.iter().zip(&right).map(|(l, r)| l + r).collect();
    let r = 2f64.powf(1.0 / 12.0);
    let (flat, sharp, note) = (level_at(&both, 880.0 / r), level_at(&both, 880.0 * r), level_at(&both, 880.0));
    assert!(flat > 0.05 && sharp > 0.05, "{flat} {sharp}");
    assert!(note < 0.1 * flat.min(sharp), "{note} against {flat} {sharp}");
    // A lone carrier copy hears the source's flattest copy alone.
    let lone = WavetableOscillator::ratio(one_sine(), 1.0);
    let (left, _) = copy_fm(lone, pair(), 0.05, false);
    let (with_flat, with_sharp) = (level_at(&left, 440.0 + 440.0 / r), level_at(&left, 440.0 + 440.0 * r));
    assert!(with_flat > 0.05 && with_sharp < 0.1 * with_flat, "{with_flat} {with_sharp}");
}

#[test]
fn an_oscillator_s_copies_join_only_copy_fm() {
    let mut patch = Document::new();
    let source = patch.add(WavetableOscillator::ratio(one_sine(), 1.0));
    let carrier = patch.add(WavetableOscillator::ratio(one_sine(), 1.0));
    let output = patch.output();
    let copies = source.port(WavetableOscillator::COPIES_OUT);
    assert_eq!(patch.connect(copies, output.port(0)).err(), Some(EditError::Copies));
    assert_eq!(patch.connect(copies, carrier.port(WavetableOscillator::PHASE)).err(), Some(EditError::Copies));
    assert_eq!(
        patch.connect(source.port(0), carrier.port(WavetableOscillator::COPY_FM)).err(),
        Some(EditError::Copies)
    );
    assert_eq!(
        patch.modulate(copies, carrier.port(WavetableOscillator::FRAME), 0.0, 1.0).err(),
        Some(EditError::Copies)
    );
    assert!(patch.connect(copies, carrier.port(WavetableOscillator::COPY_FM)).is_ok());
    // Its own copies into itself close a cycle, made delayed.
    assert!(patch.connect(copies, source.port(WavetableOscillator::COPY_FM)).unwrap().delayed);
}

#[test]
fn copy_fm_is_the_same_in_any_blocks_and_as_the_reference_has_it() {
    // Copies carried channel for channel, each copy its own: a source of three copies into a
    // carrier of five, and the carrier's copies back into the source, delayed.
    let mut patch = Document::new();
    let source =
        patch.add(WavetableOscillator { detune: 0.7, ..WavetableOscillator::ratio(one_sine(), 1.5).copies(3) });
    let carrier =
        patch.add(WavetableOscillator { detune: 0.4, ..WavetableOscillator::ratio(one_sine(), 1.0).copies(5) });
    let output = patch.output();
    patch.connect(source.port(WavetableOscillator::COPIES_OUT), carrier.port(WavetableOscillator::COPY_FM)).unwrap();
    patch.connect(carrier.port(WavetableOscillator::COPIES_OUT), source.port(WavetableOscillator::COPY_FM)).unwrap();
    patch.set_rest(source.port(WavetableOscillator::COPY_FM_DEPTH), 0.1).unwrap();
    patch.connect(carrier.port(0), output.port(0)).unwrap();
    patch.connect(source.port(0), output.port(0)).unwrap();
    let whole = render(&patch, CONFIG, &[4800], &A_HELD).both();
    let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 700, 4003], &A_HELD).both();
    calmsynth_testing::assert_same_bits(&whole, &cut);
    let reference = calmsynth_testing::reference::render_one_sample_at_a_time(&patch, CONFIG, 4800, &A_HELD).concat();
    calmsynth_testing::assert_same_bits(&whole, &reference);
}

/// Two frames, a sine and its octave.
fn sine_then_octave() -> Arc<Wavetable> {
    Arc::new(Wavetable::from_harmonics(2, |frame, h| if h == frame + 1 { 1.0 } else { 0.0 }))
}

/// The A held through `spec` with its warp spread and frame spread at their rests.
fn spread(spec: WavetableOscillator, warp_spread: f32, frame_spread: f32) -> (Vec<f32>, Vec<f32>) {
    let mut patch = Document::new();
    let module = patch.add(spec);
    let output = patch.output();
    patch.set_rest(module.port(WavetableOscillator::WARP_SPREAD), warp_spread).unwrap();
    patch.set_rest(module.port(WavetableOscillator::FRAME_SPREAD), frame_spread).unwrap();
    patch.connect(module.port(0), output.port(0)).unwrap();
    let rendered = render(&patch, CONFIG, &[48_000], &A_HELD);
    (rendered.left, rendered.right)
}

#[test]
fn a_frame_spread_by_place_plays_each_copy_at_a_frame_of_its_own() {
    // Two copies a semitone either way at frame 0.5, spread 0.5: the flat copy, on the left, at
    // frame 0, the sine; the sharp, on the right, at frame 1, the octave.
    let (left, right) = spread(
        WavetableOscillator {
            detune: 1.0,
            frame: 0.5,
            interpolation: FrameInterpolation::AudioRateCrossfade,
            ..WavetableOscillator::ratio(sine_then_octave(), 1.0).copies(2)
        },
        0.0,
        0.5,
    );
    let r = 2f64.powf(1.0 / 12.0);
    let (flat, sharp) = (440.0 / r, 440.0 * r);
    assert!(
        level_at(&left, flat) > 0.95 && level_at(&left, 2.0 * flat) < 0.02,
        "{} {}",
        level_at(&left, flat),
        level_at(&left, 2.0 * flat)
    );
    assert!(
        level_at(&right, 2.0 * sharp) > 0.95 && level_at(&right, sharp) < 0.02,
        "{} {}",
        level_at(&right, 2.0 * sharp),
        level_at(&right, sharp)
    );
}

#[test]
fn serums_spread_law_keeps_the_flattest_copy_and_moves_the_next_half_the_spread() {
    // Frame 1, spread 1: the flattest copy keeps frame 1, the octave; the next, Serum's rank 1,
    // goes half the spread down for the frame, to 0.5, the two frames half each.
    let (left, right) = spread(
        WavetableOscillator {
            detune: 1.0,
            frame: 1.0,
            serum_spread: true,
            interpolation: FrameInterpolation::AudioRateCrossfade,
            ..WavetableOscillator::ratio(sine_then_octave(), 1.0).copies(2)
        },
        0.0,
        1.0,
    );
    let r = 2f64.powf(1.0 / 12.0);
    let (flat, sharp) = (440.0 / r, 440.0 * r);
    assert!(level_at(&left, 2.0 * flat) > 0.95 && level_at(&left, flat) < 0.02);
    for h in [1.0, 2.0] {
        let at = level_at(&right, h * sharp);
        assert!((at - 0.5).abs() < 0.03, "{h}: {at}");
    }
}

#[test]
fn a_warp_spread_by_place_warps_each_copy_by_its_own_amount() {
    // Bend at 0.5 spread by 0.3: the flat copy bent at 0.2 and the sharp at 0.8, each as a lone
    // oscillator at its pitch and amount plays it.
    let bent = |copies: usize, ratio: f64, amount: f32| WavetableOscillator {
        detune: 1.0,
        warp_amount: amount,
        ..WavetableOscillator::ratio(one_sine(), ratio).warped(PhaseWarp::Bend).copies(copies)
    };
    let (left, right) = spread(bent(2, 1.0, 0.5), 0.3, 0.0);
    let r = 2f64.powf(1.0 / 12.0);
    let (flat, _) = spread(bent(1, 1.0 / r, 0.2), 0.0, 0.0);
    let (sharp, _) = spread(bent(1, r, 0.8), 0.0, 0.0);
    for (side, (heard, alone)) in [(&left, &flat), (&right, &sharp)].into_iter().enumerate() {
        let worst = heard[..4800].iter().zip(&alone[..4800]).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(worst < 2e-3, "side {side}: {worst}");
    }
    let (unspread, _) = spread(bent(2, 1.0, 0.5), 0.0, 0.0);
    assert!(unspread[..4800].iter().zip(&left[..4800]).any(|(a, b)| (a - b).abs() > 0.05));
}

#[test]
fn spreads_are_the_same_in_any_blocks_and_as_the_reference_has_it() {
    // Both spreads swung by a slow sine, each law, five copies bent and read at audio rate.
    for serum_spread in [false, true] {
        let mut patch = Document::new();
        let module = patch.add(WavetableOscillator {
            detune: 0.6,
            frame: 0.5,
            warp_amount: 0.5,
            serum_spread,
            interpolation: FrameInterpolation::AudioRateCrossfade,
            ..WavetableOscillator::ratio(sine_then_octave(), 1.0).warped(PhaseWarp::Bend).copies(5)
        });
        let swing = patch.add(Oscillator::hertz(3.0));
        let output = patch.output();
        patch.connect(swing.port(0), module.port(WavetableOscillator::WARP_SPREAD)).unwrap();
        patch.connect(swing.port(0), module.port(WavetableOscillator::FRAME_SPREAD)).unwrap();
        patch.connect(module.port(0), output.port(0)).unwrap();
        let whole = render(&patch, CONFIG, &[4800], &A_HELD).both();
        let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 700, 4003], &A_HELD).both();
        calmsynth_testing::assert_same_bits(&whole, &cut);
        let reference =
            calmsynth_testing::reference::render_one_sample_at_a_time(&patch, CONFIG, 4800, &A_HELD).concat();
        calmsynth_testing::assert_same_bits(&whole, &reference);
    }
}

#[test]
fn the_audio_rate_step_plays_the_nearest_frame_as_the_instant_step_does() {
    for (frame, octave) in [(0.4, false), (0.6, true)] {
        let made = |interpolation| WavetableOscillator {
            frame,
            interpolation,
            ..WavetableOscillator::ratio(sine_then_octave(), 1.0)
        };
        let (audio_rate, _) = spread(made(FrameInterpolation::AudioRateStep), 0.0, 0.0);
        let (instant, _) = spread(made(FrameInterpolation::InstantStep), 0.0, 0.0);
        let worst = audio_rate[..9600].iter().zip(&instant[..9600]).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(worst < 1e-3, "{frame}: {worst}");
        let (note, above) = (level_at(&audio_rate, 440.0), level_at(&audio_rate, 880.0));
        assert!(
            if octave { above > 0.95 && note < 0.01 } else { note > 0.95 && above < 0.01 },
            "{frame}: {note} {above}"
        );
    }
}

/// The A held through a sine remapped by `points` with `warp` at `amount`.
fn remapped(warp: PhaseWarp, amount: f32, points: Vec<MsegPoint>) -> Vec<f32> {
    let spec = WavetableOscillator {
        warp_amount: amount,
        remap: points.into(),
        ..WavetableOscillator::ratio(one_sine(), 1.0).warped(warp)
    };
    spread(spec, 0.0, 0.0).0
}

#[test]
fn a_straight_remap_twice_plays_an_octave_up_at_any_amount_and_once_plays_the_wave() {
    let straight = || vec![MsegPoint::new(0.0, 1.0), MsegPoint::new(1.0, 0.0)];
    for amount in [1.0, 0.3] {
        let twice = remapped(PhaseWarp::Remap(2), amount, straight());
        assert!(
            level_at(&twice, 880.0) > 0.95 && level_at(&twice, 440.0) < 0.01,
            "{} {}",
            level_at(&twice, 880.0),
            level_at(&twice, 440.0)
        );
    }
    // Once, a drawn curve at no amount is the wave as it is.
    let none = remapped(PhaseWarp::Remap(1), 0.0, vec![MsegPoint::new(0.3, 1.0), MsegPoint::new(0.9, 0.0)]);
    let (plain, _) = spread(WavetableOscillator::ratio(one_sine(), 1.0), 0.0, 0.0);
    let worst = none.iter().zip(&plain).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1e-5, "{worst}");
}

#[test]
fn a_remap_reads_the_wave_where_its_curve_says() {
    // A flat curve at a half reads the sine at its middle, 0, all the time.
    let flat = remapped(PhaseWarp::Remap(1), 1.0, vec![MsegPoint::new(0.5, 1.0), MsegPoint::new(0.5, 0.0)]);
    assert!(flat.iter().all(|s| s.abs() < 1e-3));
    // Two straight segments, the first three times as wide, make one straight line again.
    let bent = remapped(
        PhaseWarp::Remap(1),
        1.0,
        vec![MsegPoint::new(0.0, 3.0), MsegPoint::new(0.75, 1.0), MsegPoint::new(1.0, 0.0)],
    );
    assert!(level_at(&bent, 440.0) > 0.95 && level_at(&bent, 880.0) < 0.01);
}

#[test]
fn a_remap_point_is_split_and_removed_as_an_mseg_s_is() {
    let mut patch = Document::new();
    let module = patch.add(WavetableOscillator::ratio(one_sine(), 1.0).warped(PhaseWarp::Remap(1)));
    patch.set_rest(module.port(WavetableOscillator::REMAP_FIRST + 3), 0.8).unwrap();
    gestures::reshape(&mut patch, module, Reshape::Split(0)).unwrap();
    let spec = patch.module(module).unwrap();
    let names: Vec<_> = spec.inputs().iter().map(|input| input.name).collect();
    assert!(names.contains(&"remap point 3 start"));
    // The second point's start, set to 0.8, is now the third's; the new one is halfway, 0.4.
    assert_eq!(patch.rest(module.port(WavetableOscillator::REMAP_FIRST + 6)), Some(0.8));
    assert!((patch.rest(module.port(WavetableOscillator::REMAP_FIRST + 3)).unwrap() - 0.4).abs() < 1e-6);
    gestures::reshape(&mut patch, module, Reshape::Remove(1)).unwrap();
    assert_eq!(
        patch.module(module).unwrap().inputs().iter().filter(|input| input.name.starts_with("remap point")).count(),
        6
    );
}

#[test]
fn a_remap_is_the_same_in_any_blocks_and_as_the_reference_has_it() {
    // Its second point's start swung by a sine, so that its curve is worked out again every sample.
    let mut patch = Document::new();
    let module = patch.add(WavetableOscillator {
        warp_amount: 0.7,
        remap: vec![MsegPoint::new(0.0, 1.0), MsegPoint::new(0.6, 1.0), MsegPoint::new(1.0, 0.0)].into(),
        ..WavetableOscillator::ratio(one_sine(), 1.0).warped(PhaseWarp::Remap(3)).copies(3)
    });
    let swing = patch.add(Oscillator::hertz(5.0));
    let output = patch.output();
    patch.connect(swing.port(0), module.port(WavetableOscillator::REMAP_FIRST + 3)).unwrap();
    patch.connect(module.port(0), output.port(0)).unwrap();
    let whole = render(&patch, CONFIG, &[4800], &A_HELD).both();
    let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 700, 4003], &A_HELD).both();
    calmsynth_testing::assert_same_bits(&whole, &cut);
    let reference = calmsynth_testing::reference::render_one_sample_at_a_time(&patch, CONFIG, 4800, &A_HELD).concat();
    calmsynth_testing::assert_same_bits(&whole, &reference);
}

#[test]
fn a_plain_oscillator_plays_what_the_whole_loop_plays() {
    // One copy plays by a loop of its own where nothing asks for more; its copies heard, by copy
    // FM at no depth into a second, it plays by the loop that does everything. The two the same
    // to the bit, still, with its pitch alone swung, its phase or frame, and with its detune
    // too, at each way of moving between frames that builds its waves.
    use WavetableOscillator as W;
    let swings: [&[usize]; 4] = [&[], &[W::PITCH], &[W::PHASE, W::FRAME], &[W::PITCH, W::PHASE, W::FRAME, W::DETUNE]];
    for interpolation in
        [FrameInterpolation::InstantStep, FrameInterpolation::Crossfade, FrameInterpolation::SmoothedStep]
    {
        for swung in swings {
            let rendered = |heard: bool, blocks: &[usize]| {
                let mut patch = Document::new();
                let plain = patch.add(WavetableOscillator {
                    frame: 0.3,
                    interpolation,
                    ..WavetableOscillator::ratio(sine_then_octave(), 1.0)
                });
                let other = patch.add(WavetableOscillator::ratio(one_sine(), 1.5));
                let output = patch.output();
                let swing = patch.add(Oscillator::hertz(7.0));
                for &port in swung {
                    patch.connect(swing.port(0), plain.port(port)).unwrap();
                }
                if heard {
                    patch
                        .connect(plain.port(WavetableOscillator::COPIES_OUT), other.port(WavetableOscillator::COPY_FM))
                        .unwrap();
                    patch.set_rest(other.port(WavetableOscillator::COPY_FM_DEPTH), 0.0).unwrap();
                }
                patch.connect(plain.port(0), output.port(0)).unwrap();
                patch.connect(other.port(0), output.port(0)).unwrap();
                render(&patch, CONFIG, blocks, &A_HELD).both()
            };
            let whole = rendered(true, &[9600]);
            calmsynth_testing::assert_same_bits(&whole, &rendered(false, &[9600]));
            calmsynth_testing::assert_same_bits(&whole, &rendered(false, &[1, 31, 32, 33, 700, 8803]));
        }
    }
}

use calmsynth_engine::modules::Oversampling;

const OVERSAMPLINGS: [Oversampling; 4] =
    [Oversampling::One, Oversampling::Two, Oversampling::Four, Oversampling::Eight];

/// The power between the bins of `kept`, below `top`, over the power at them: what has folded
/// back, where every component that belongs falls on a bin of `kept`.
fn folded_share(played: &[f32], top: usize, kept: impl Fn(usize) -> bool) -> f64 {
    let (mut folded, mut whole) = (0.0, 0.0);
    for bin in 1..top {
        let power = level(played, bin).powi(2);
        if kept(bin) {
            whole += power;
        } else {
            folded += power;
        }
    }
    10.0 * (folded / whole).log10()
}

#[test]
fn oversampling_takes_out_what_a_warp_folds_back() {
    // A sine at 2500 Hz bent as far as the bend warp goes: its slope breaks once a cycle, so its
    // harmonics fall only as 1 / k^2, far past half the rate. 4800 samples hold 250 cycles, so
    // each harmonic is on a multiple of 250 bins, and a harmonic folded back, 48000 - 2500 k, is
    // 50 bins from one. What folds back falls as the harmonics do, 12 dB for each doubling of the
    // rate. Measured, against the harmonics: -31.1 dB with none, -46.1 at 2 times, -58.9 at 4,
    // -71.1 at 8.
    let folded = OVERSAMPLINGS.map(|oversampling| {
        let (played, _) = alone(
            WavetableOscillator {
                warp_amount: 1.0,
                oversampling,
                ..WavetableOscillator::hertz(one_sine(), 2500.0).warped(PhaseWarp::Bend)
            },
            9600,
        );
        folded_share(&played[4800..], 2400, |bin| bin % 250 == 0)
    });
    println!("a bent sine folds back {folded:?} dB");
    assert!(folded[0] > -40.0, "with none, {} dB", folded[0]);
    assert!(folded[1] < folded[0] - 12.0, "at 2 times, {} dB", folded[1]);
    assert!(folded[2] < folded[0] - 24.0, "at 4 times, {} dB", folded[2]);
    assert!(folded[3] < folded[0] - 36.0, "at 8 times, {} dB", folded[3]);
}

#[test]
fn oversampling_takes_out_what_a_phase_modulation_folds_back() {
    // A sine at 3000 Hz, its phase moved a cycle and a half either way by a sine at 2110 Hz at
    // the host's rate: sidebands at 3000 + 2110 k, heard to the fifteenth or so, the upper ones
    // past half the rate. Ten hertz a bin; what belongs is on |300 + 211 k|. Below 20 kHz, as a
    // sideband within 480 Hz of half the host's rate, here the tenth at 24.1 kHz, is in the last
    // halfband's transition and folds to as near below it at any factor, where it is not heard.
    // Measured, against the sidebands: -26.6 dB with none, -110.0 at 2 times, -111.3 at 4 and 8:
    // the sidebands end before one and a half times the rate, so 2 times has room for them all.
    let folded = OVERSAMPLINGS.map(|oversampling| {
        let mut patch = Document::new();
        let carrier = patch.add(WavetableOscillator { oversampling, ..WavetableOscillator::hertz(one_sine(), 3000.0) });
        let modulator = patch.add(Oscillator::hertz(2110.0));
        let output = patch.output();
        patch.modulate(modulator.port(0), carrier.port(WavetableOscillator::PHASE), -1.5, 1.5).unwrap();
        patch.connect(carrier.port(0), output.port(0)).unwrap();
        let played = render(&patch, CONFIG, &[9600], &[]).left;
        folded_share(&played[4800..], 2000, |bin| (-40i64..40).any(|k| (300 + 211 * k).unsigned_abs() as usize == bin))
    });
    println!("a phase modulation folds back {folded:?} dB");
    assert!(folded[0] > -40.0, "with none, {} dB", folded[0]);
    for (k, times) in [(1, 2), (2, 4), (3, 8)] {
        assert!(folded[k] < folded[0] - 70.0, "at {times} times, {} dB", folded[k]);
    }
}

#[test]
fn an_oversampled_plain_wave_is_the_wave_and_keeps_nothing_above_half_the_host_s_rate() {
    // A saw at 440 Hz: each harmonic to 18 kHz as loud, within a twentieth of a dB, as with none.
    let saw = |oversampling| {
        let spec = WavetableOscillator { frame: 0.5, oversampling, ..WavetableOscillator::hertz(test_table(), 440.0) };
        alone(spec, 48_000 + 4800).0[4800..].to_vec()
    };
    let plain = saw(Oversampling::One);
    for oversampling in [Oversampling::Two, Oversampling::Four, Oversampling::Eight] {
        let raised = saw(oversampling);
        for harmonic in [1, 2, 5, 11, 23, 40] {
            let hertz = 440.0 * f64::from(harmonic);
            let apart = 20.0 * (level_at(&raised, hertz) / level_at(&plain, hertz)).log10();
            assert!(apart.abs() < 0.05, "{oversampling:?}, harmonic {harmonic}: {apart} dB");
        }
    }
    // At 5 kHz the wave keeps four harmonics, as with none, and nothing folds back: a wave built
    // for half the rate it runs at would keep nine, and leave the halfbands to take five out.
    for oversampling in [Oversampling::Two, Oversampling::Four] {
        let spec = WavetableOscillator { frame: 0.5, oversampling, ..WavetableOscillator::hertz(test_table(), 5000.0) };
        let (played, _) = alone(spec, 9600);
        let played = &played[4800..];
        assert!(level(played, 500) > 0.5);
        for bin in (50..2400).step_by(50).filter(|bin| bin % 500 != 0) {
            let folded = level(played, bin);
            assert!(folded < 1e-4, "{oversampling:?}: {folded} at bin {bin}");
        }
    }
}

#[test]
fn an_oversampled_oscillator_s_phase_output_is_where_it_was() {
    // At 480 Hz a cycle is 100 samples: the phase at each of the host's samples, not late.
    for oversampling in OVERSAMPLINGS {
        let spec = WavetableOscillator { oversampling, ..WavetableOscillator::hertz(one_sine(), 480.0) };
        let phase = alone_from(spec, WavetableOscillator::PHASE_OUT, 1000);
        for (n, &at) in phase.iter().enumerate() {
            let u = (n % 100) as f32 / 100.0;
            let expected = if u < 0.5 { u } else { u - 1.0 };
            assert!((at - expected).abs() < 1e-5, "{oversampling:?} at {n}: {at} and {expected}");
        }
    }
}

/// As [`synced`], hard, the saw oversampled.
fn synced_oversampled(
    hertz: f64,
    master: f64,
    oversampling: Oversampling,
    smoothing: SyncSmoothing,
    samples: usize,
) -> Vec<f32> {
    let mut patch = Document::new();
    let leader = patch.add(WavetableOscillator::hertz(one_sine(), master));
    let follower = patch.add(WavetableOscillator {
        frame: 0.5,
        sync: SyncMode::Hard,
        sync_smoothing: smoothing,
        oversampling,
        ..WavetableOscillator::hertz(test_table(), hertz)
    });
    let output = patch.output();
    patch.connect(leader.port(WavetableOscillator::PHASE_OUT), follower.port(WavetableOscillator::SYNC)).unwrap();
    patch.connect(follower.port(0), output.port(0)).unwrap();
    render(&patch, CONFIG, &[samples], &[]).left
}

#[test]
fn an_oversampled_sync_resets_at_the_leader_s_moment() {
    // The leader at 300 Hz, 160 samples a cycle: the synced saw repeats every 160.
    let hard = synced_oversampled(1234.5, 300.0, Oversampling::Four, SyncSmoothing::None, 4000);
    let apart = (1000..3500).map(|n| (hard[n] - hard[n + 160]).abs()).fold(0.0f32, f32::max);
    assert!(apart < 1e-4, "{apart} apart");
    // The leader at 1010 Hz, whose cycle is no whole number of samples: each reset falls
    // between two samples, and is found there along the line the sync is raised by. A reset
    // moved to the nearest of the host's samples would fold back as much as with none. A raw
    // reset is a jump, whose harmonics fall only 6 dB an octave, so each doubling takes 6 to 8 dB
    // off what it folds below 2 kHz: 6.1e-5 with none, 1.0e-5 at 2 times, 2.2e-6 at 4, 5.4e-7 at
    // 8. The smoothing does more than that alone, 2.0e-7, and with it each doubling takes 24 dB
    // more: 5.9e-10, 2.3e-12, 1.2e-14.
    let folded = |oversampling, smoothing| {
        let played = synced_oversampled(2700.0, 1010.0, oversampling, smoothing, 9600);
        (1..200).filter(|bin| bin % 101 != 0).map(|bin| level(&played[4800..], bin).powi(2)).sum::<f64>()
    };
    let raw = OVERSAMPLINGS.map(|oversampling| folded(oversampling, SyncSmoothing::None));
    let smooth = OVERSAMPLINGS.map(|oversampling| folded(oversampling, SyncSmoothing::Smooth));
    println!("a reset folds back {raw:?} raw, {smooth:?} smoothed");
    for k in 1..4 {
        assert!(raw[k] * 3.0 < raw[k - 1], "raw: {raw:?}");
    }
    for k in 1..4 {
        assert!(smooth[k] * 30.0 < smooth[k - 1], "smoothed: {smooth:?}");
    }
}

#[test]
fn oversampling_is_the_same_in_any_blocks_and_as_the_reference_has_it() {
    // A carrier of three warped copies at 4 times, its phase moved by a sine's sound and by a
    // rest that is not nothing, its copies by a source's at 2 times, itself synced and with a
    // remap; the carrier's copies back into the source, delayed. Notes come and go, so voices
    // end and begin again.
    let mut patch = Document::new();
    let source = patch.add(WavetableOscillator {
        detune: 0.7,
        oversampling: Oversampling::Two,
        sync: SyncMode::Hard,
        ..WavetableOscillator::ratio(one_sine(), 1.5).copies(2).warped(PhaseWarp::Remap(2))
    });
    let carrier = patch.add(WavetableOscillator {
        detune: 0.4,
        warp_amount: 0.8,
        frame: 0.4,
        oversampling: Oversampling::Four,
        ..WavetableOscillator::ratio(test_table(), 1.0).copies(3).warped(PhaseWarp::Bend)
    });
    let eight = patch.add(WavetableOscillator {
        oversampling: Oversampling::Eight,
        interpolation: FrameInterpolation::AudioRateCrossfade,
        retrigger: calmsynth_engine::modules::Retrigger::Trigger,
        ..WavetableOscillator::ratio(test_table(), 0.5).copies(4)
    });
    let sine = patch.add(Oscillator::ratio(2.0));
    let slow = patch.add(Oscillator::hertz(310.0));
    let output = patch.output();
    patch.connect(source.port(WavetableOscillator::COPIES_OUT), carrier.port(WavetableOscillator::COPY_FM)).unwrap();
    patch.connect(carrier.port(WavetableOscillator::COPIES_OUT), source.port(WavetableOscillator::COPY_FM)).unwrap();
    patch.connect(sine.port(0), carrier.port(WavetableOscillator::PHASE)).unwrap();
    patch.set_rest(carrier.port(WavetableOscillator::PHASE), 0.3).unwrap();
    patch.connect(carrier.port(WavetableOscillator::PHASE_OUT), source.port(WavetableOscillator::SYNC)).unwrap();
    patch.connect(slow.port(0), eight.port(WavetableOscillator::FRAME)).unwrap();
    patch.connect(slow.port(0), eight.port(WavetableOscillator::TRIGGER)).unwrap();
    patch.connect(source.port(0), eight.port(WavetableOscillator::PHASE)).unwrap();
    for module in [source, carrier, eight] {
        patch.connect(module.port(0), output.port(0)).unwrap();
    }
    let pressed = |at, key| Event { at, played: Played::Pressed { key, velocity: 0.8 } };
    let events = [
        pressed(0, 69),
        pressed(500, 72),
        Event { at: 2000, played: Played::Released { key: 69 } },
        pressed(3000, 60),
        Event { at: 3100, played: Played::Released { key: 72 } },
        pressed(4000, 76),
    ];
    let whole = render(&patch, CONFIG, &[4800], &events).both();
    assert!(whole.iter().any(|&sample| sample.abs() > 0.1));
    let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 700, 4003], &events).both();
    calmsynth_testing::assert_same_bits(&whole, &cut);
    let reference = calmsynth_testing::reference::render_one_sample_at_a_time(&patch, CONFIG, 4800, &events).concat();
    calmsynth_testing::assert_same_bits(&whole, &reference);
}

#[test]
fn oversampling_is_saved_and_a_patch_from_before_it_has_none() {
    let mut patch = Document::new();
    let module = patch
        .add(WavetableOscillator { oversampling: Oversampling::Four, ..WavetableOscillator::ratio(test_table(), 1.0) });
    let output = patch.output();
    patch.connect(module.port(0), output.port(0)).unwrap();
    let text = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&patch, None));
    let chosen = |document: &Document| {
        let (_, spec) = document.modules().find(|(_, spec)| spec.name() == "wavetable").unwrap();
        spec.settings().into_iter().find(|setting| setting.name == "oversampling").map(|setting| setting.value)
    };
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&text).unwrap()).unwrap();
    assert_eq!(chosen(&loaded), chosen(&patch));
    assert_eq!(calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&loaded, None)), text);
    // Without the setting, as a patch saved before there was one: none.
    let before: String = text.lines().filter(|line| !line.contains("\"oversampling\"")).collect::<Vec<_>>().join("\n");
    assert_ne!(before, text, "the saved oscillator has its oversampling");
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&before).unwrap()).unwrap();
    let mut none = Document::new();
    none.add(WavetableOscillator::ratio(test_table(), 1.0));
    assert_eq!(chosen(&loaded), chosen(&none));
}

//! The wavetable oscillator: what it plays, what it leaves out, and how it moves between frames.

use std::f64::consts::TAU;
use std::sync::Arc;

use calmsynth_dsp::spectral::{SpectralWarp, TABLE_FUNDAMENTAL};
use calmsynth_dsp::warp::PhaseWarp;
use calmsynth_dsp::wavetable::Wavetable;
use calmsynth_engine::modules::{Oscillator, Shape, WavetableOscillator};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleSpec, Played};
use calmsynth_render::render;
use calmsynth_testing::test_table;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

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
    let sine = Arc::new(Wavetable::from_harmonics(
        1,
        |_, h| if h == 1 { 1.0 } else { 0.0 },
    ));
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
    let saw = WavetableOscillator {
        frame: 0.5,
        ..WavetableOscillator::hertz(test_table(), 5000.0)
    };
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
        assert!(
            folded < 1e-4,
            "harmonic {harmonic}, folded to bin {bin}, at {folded}"
        );
    }
}

#[test]
fn sweeping_the_frame_never_jumps_more_than_the_frames_themselves() {
    let steepest = |samples: &[f32]| {
        samples
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .fold(0.0f32, f32::max)
    };
    let frames = [0.0, 0.5, 1.0].map(|frame| {
        let (played, _) = alone(
            WavetableOscillator {
                frame,
                ..WavetableOscillator::hertz(test_table(), 110.0)
            },
            9600,
        );
        steepest(&played[1000..])
    });
    let bound = frames.iter().copied().fold(0.0, f32::max) * 1.05;

    // The frame swept from end to end and back twice a second.
    let mut patch = Document::new();
    let table = patch.add(WavetableOscillator {
        frame: 0.5,
        ..WavetableOscillator::hertz(test_table(), 110.0)
    });
    let sweep = patch.add(Oscillator::hertz(2.0));
    let output = patch.output();
    patch.connect(table.port(0), output.port(0)).unwrap();
    patch
        .modulate(
            sweep.port(0),
            table.port(WavetableOscillator::FRAME),
            -0.5,
            0.5,
        )
        .unwrap();
    let rendered = render(&patch, CONFIG, &[48_000], &[]);
    let swept = steepest(&rendered.left);
    assert!(swept <= bound, "{swept} beyond {bound}");
    // And it did move: the sound is not the middle frame's all through.
    let (middle, _) = alone(
        WavetableOscillator {
            frame: 0.5,
            ..WavetableOscillator::hertz(test_table(), 110.0)
        },
        48_000,
    );
    let apart = rendered
        .left
        .iter()
        .zip(&middle)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    assert!(apart > 0.1, "the sweep changed nothing: {apart}");
}

#[test]
fn a_jump_in_the_frame_is_faded_over_from_the_next_wave() {
    // A square LFO at 1 Hz holds the frame at 0, a sine, for its first half second and at 1, a
    // square, for its second: from its highest to its lowest, the modulation runs from 0 to 1.
    let every = 336; // 7 ms at 48 kHz.
    let mut patch = Document::new();
    let table = patch.add(WavetableOscillator::hertz(test_table(), 110.0));
    let step = patch.add(Oscillator::hertz(1.0).shaped(Shape::Square));
    let output = patch.output();
    patch.connect(table.port(0), output.port(0)).unwrap();
    patch
        .modulate(
            step.port(0),
            table.port(WavetableOscillator::FRAME),
            1.0,
            0.0,
        )
        .unwrap();
    let rendered = render(&patch, CONFIG, &[30_000], &[]).left;

    let at_frame = |frame: f32| {
        let (played, _) = alone(
            WavetableOscillator {
                frame,
                ..WavetableOscillator::hertz(test_table(), 110.0)
            },
            30_000,
        );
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
        assert_eq!(
            rendered[n].to_bits(),
            (0.0 + expected).to_bits(),
            "at {n}: {} and {expected}",
            rendered[n]
        );
    }
}

fn one_sine() -> Arc<Wavetable> {
    Arc::new(Wavetable::from_harmonics(
        1,
        |_, h| {
            if h == 1 { 1.0 } else { 0.0 }
        },
    ))
}

/// The A above middle C, from the start, held.
const A_HELD: [Event; 1] = [Event {
    at: 0,
    played: Played::Pressed {
        key: 69,
        velocity: 0.8,
    },
}];

fn played(spec: WavetableOscillator, samples: usize) -> (Vec<f32>, Vec<f32>) {
    let mut patch = Document::new();
    let module = patch.add(spec);
    let output = patch.output();
    patch.connect(module.port(0), output.port(0)).unwrap();
    let rendered = render(&patch, CONFIG, &[samples], &A_HELD);
    (rendered.left, rendered.right)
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
            WavetableOscillator {
                detune: 0.0,
                ..WavetableOscillator::ratio(one_sine(), 1.0).copies(copies)
            },
            2000,
        );
        let (middle, rest) = gains(0.8, copies.div_ceil(2));
        let scale = middle + rest * (copies.div_ceil(2) - 1) as f32;
        for (n, (a, b)) in together.iter().zip(&alone).enumerate() {
            assert!(
                (a - b * scale).abs() < 1e-5,
                "{copies} copies, at {n}: {a} and {b}"
            );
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
    let (left, right) = played(
        WavetableOscillator {
            detune: 1.0,
            ..WavetableOscillator::ratio(one_sine(), 1.0).copies(3)
        },
        48_000,
    );
    let (middle, rest) = gains(0.8, 2);
    let (sharp, flat) = (440.0 * 2f64.powf(1.0 / 12.0), 440.0 / 2f64.powf(1.0 / 12.0));
    let near = |a: f64, b: f32| (a - f64::from(b)).abs() < 0.02;
    for (side, (samples, here, there)) in [(&left, sharp, flat), (&right, flat, sharp)]
        .into_iter()
        .enumerate()
    {
        let (at_note, at_here, at_there) = (
            level_at(samples, 440.0),
            level_at(samples, here),
            level_at(samples, there),
        );
        assert!(near(at_note, middle), "side {side}: {at_note} at the note");
        assert!(
            near(at_here, rest),
            "side {side}: {at_here} where its copy is"
        );
        assert!(
            at_there < 0.02,
            "side {side}: {at_there} where the other's is"
        );
    }
}

#[test]
fn no_spread_makes_the_two_channels_the_same() {
    let (left, right) = played(
        WavetableOscillator {
            detune: 1.0,
            spread: 0.0,
            ..WavetableOscillator::ratio(one_sine(), 1.0).copies(4)
        },
        4000,
    );
    assert!(left.iter().any(|sample| sample.abs() > 0.1));
    for (n, (a, b)) in left.iter().zip(&right).enumerate() {
        assert_eq!(a.to_bits(), b.to_bits(), "at {n}: {a} and {b}");
    }
}

#[test]
fn random_phases_take_copies_apart() {
    // Two copies at no detune are one on each side, alike unless their phases are drawn.
    let pair = |random_phase| {
        played(
            WavetableOscillator {
                detune: 0.0,
                random_phase,
                ..WavetableOscillator::ratio(one_sine(), 1.0).copies(2)
            },
            2000,
        )
    };
    let (left, right) = pair(0.0);
    assert_eq!(left, right);
    let (left, right) = pair(1.0);
    let apart = left
        .iter()
        .zip(&right)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    assert!(apart > 0.01, "the two sides are {apart} apart at most");
}

#[test]
fn the_sharpest_copy_folds_nothing_back() {
    // A saw at 5.5 kHz, three copies two semitones out. Built for the middle copy, the wave
    // would keep four harmonics, and the sharp copy's fourth, at 24.7 kHz, would fold back to
    // 23.3 kHz; built for the sharpest, it keeps three.
    let sharp = 5500.0 * 2f64.powf(2.0 / 12.0);
    let (left, _) = alone(
        WavetableOscillator {
            frame: 0.5,
            detune: 2.0,
            ..WavetableOscillator::hertz(test_table(), 5500.0).copies(3)
        },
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
    let pulse = played
        .iter()
        .map(|sample| sample.abs())
        .fold(0.0f32, f32::max);
    assert!(pulse > 0.9, "the pulse reaches {pulse}");
}

#[test]
fn vocode_keeps_a_formant_where_it_is_in_hertz() {
    // A table whose only harmonic is its ninth, 388 Hz at the table's own fundamental. Played
    // at three times that fundamental, vocode reads harmonic 3 from the table's 9: the formant
    // stays at 388 Hz, where plain playing would put it at 1163.
    let ninth = Arc::new(Wavetable::from_harmonics(
        1,
        |_, h| if h == 9 { 1.0 } else { 0.0 },
    ));
    let played = 3.0 * TABLE_FUNDAMENTAL;
    let (vocoded, _) = alone(
        WavetableOscillator::hertz(ninth, played).spectrally(SpectralWarp::Vocode),
        48_000,
    );
    let formant = level_at(&vocoded[4800..], 9.0 * TABLE_FUNDAMENTAL);
    assert!(formant > 0.5, "the formant is at {formant}");
    let where_plain_would_be = level_at(&vocoded[4800..], 9.0 * played);
    assert!(
        where_plain_would_be < 1e-2,
        "{where_plain_would_be} at the ninth of the note"
    );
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
    patch
        .modulate(
            step.port(0),
            table.port(WavetableOscillator::SPECTRAL),
            0.1,
            1.0,
        )
        .unwrap();
    let played = render(&patch, CONFIG, &[48_000], &[]).left;
    let (before, after) = (&played[4800..24_000], &played[28_800..48_000]);
    assert!(
        level_at(before, 550.0) > 0.05,
        "the fifth harmonic before the jump"
    );
    assert!(
        level_at(after, 550.0) < 1e-3,
        "the fifth harmonic after the jump"
    );
    assert!(
        level_at(after, 110.0) > 0.3,
        "the fundamental after the jump"
    );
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

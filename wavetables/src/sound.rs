//! Cutting sound into frames: a recording, or a patch played for the purpose, becomes a table
//! whose frames are periods of it.
//!
//! A frame is one period of the sound, read at [`FRAME`] places evenly spaced through it. A
//! period is seldom a whole number of samples, so the places fall between samples, and what is
//! there is worked out by a sinc of 32 crossings either side under a Kaiser window of beta 12:
//! what the samples say the sound was between them, with what the window lets through of
//! anything else 118 dB down. The price of so deep a floor is its width: the top eighth of the
//! sound's band, above 21 kHz at 48 kHz, is read a little wrong. Where a period is longer than a
//! frame, the sinc is stretched to match, so that what the frame cannot hold is left out and
//! does not fold back.
//!
//! A frame need not start where a period does. Each sample of the frame is read where the
//! sound's phase, counted in periods from its start, is that sample's place in the cycle; so
//! every frame of a steady sound is the same wave in the same phase wherever it was cut from,
//! and the frames of a moving one line up as closely as the sound itself does.

use std::f64::consts::PI;
use std::sync::OnceLock;

use calmsynth_dsp::fft::{Complex, forward_real};
use calmsynth_dsp::wavetable::{BINS, FRAME};

/// How many crossings of the sinc are kept either side of a place.
const CROSSINGS: f64 = 32.0;

/// The Kaiser window's beta: 118 dB between what is kept and what is not.
const BETA: f64 = 12.0;

/// How many steps the window is kept at, from its middle to its edge.
const WINDOW_STEPS: usize = 4096;

/// The modified Bessel function of the first kind and order nothing, by its series: the sum of
/// the squares of (x / 2)^k / k!.
fn bessel(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..64 {
        term *= x / (2.0 * k as f64);
        sum += term * term;
        if term * term < sum * 1e-17 {
            break;
        }
    }
    sum
}

/// The Kaiser window from its middle, where it is 1, to its edge, at [`WINDOW_STEPS`] steps,
/// made once: between two steps it is read as a straight line, which is within a ten-millionth.
fn window() -> &'static [f64] {
    static WINDOW: OnceLock<Vec<f64>> = OnceLock::new();
    WINDOW.get_or_init(|| {
        let whole = bessel(BETA);
        (0..=WINDOW_STEPS + 1)
            .map(|step| {
                let u = (step as f64 / WINDOW_STEPS as f64).min(1.0);
                bessel(BETA * libm::sqrt(1.0 - u * u)) / whole
            })
            .collect()
    })
}

/// Sample `n` of the sound, or, past either end, what carries the sound on through its end
/// without a jump or a corner: the sound turned about its last sample, 2 x[end] - x[end - k]
/// for k samples past it. A sound seldom starts or stops at nothing, and silence past its ends
/// would be a step, which read between samples rings; the ring would be in the first frame and
/// the last as a click of every harmonic, 70 dB down.
fn beyond(samples: &[f32], n: i64) -> f64 {
    let last = samples.len() as i64 - 1;
    let at = |n: i64| f64::from(samples[n.clamp(0, last) as usize]);
    if last < 0 {
        0.0
    } else if n < 0 {
        2.0 * at(0) - at(-n)
    } else if n > last {
        2.0 * at(last) - at(2 * last - n)
    } else {
        at(n)
    }
}

/// The sound at `at`, a place in samples that may fall between two, keeping what lies below
/// `cutoff` of half the rate, from 0 to 1.
fn read(samples: &[f32], at: f64, cutoff: f64) -> f64 {
    let window = window();
    let half = CROSSINGS / cutoff;
    let first = libm::ceil(at - half) as i64;
    let last = libm::floor(at + half) as i64;
    // The sinc's sine goes round by the same angle from each sample to the next, so it is
    // turned by that angle rather than worked out afresh.
    let step = PI * cutoff;
    let t = first as f64 - at;
    let (mut sine, mut cosine) = (libm::sin(step * t), libm::cos(step * t));
    let (turn_sine, turn_cosine) = (libm::sin(step), libm::cos(step));
    let (mut sum, mut weights) = (0.0, 0.0);
    for n in first..=last {
        let t = n as f64 - at;
        let angle = step * t;
        let sinc = if angle.abs() < 1e-9 { 1.0 } else { sine / angle };
        let along = (t.abs() / half).min(1.0) * WINDOW_STEPS as f64;
        let below = along as usize;
        let shaped = window[below] + (window[below + 1] - window[below]) * (along - below as f64);
        let weight = sinc * shaped;
        weights += weight;
        sum += weight * beyond(samples, n);
        (sine, cosine) = (
            sine * turn_cosine + cosine * turn_sine,
            cosine * turn_cosine - sine * turn_sine,
        );
    }
    if weights.abs() > 1e-12 {
        sum / weights
    } else {
        0.0
    }
}

/// A frame for each of `starts`, places in samples, from the sound of a period of `period`
/// samples: each the period that begins there, as the module's documentation has it.
pub fn frames_from_sound(samples: &[f32], period: f64, starts: &[f64]) -> Vec<Vec<Complex>> {
    let cutoff = (FRAME as f64 / period).min(1.0);
    // Harmonics above half the sound's rate were never in it.
    let top = ((period / 2.0) as usize).min(BINS - 1);
    starts
        .iter()
        .map(|&start| {
            let turns = start / period;
            let frame: Vec<f32> = (0..FRAME)
                .map(|n| {
                    let through = n as f64 / FRAME as f64 - turns;
                    let at = start + (through - libm::floor(through)) * period;
                    read(samples, at, cutoff) as f32
                })
                .collect();
            let mut spectrum = forward_real(&frame);
            for bin in spectrum.iter_mut().skip(top + 1) {
                *bin = Complex::ZERO;
            }
            spectrum
        })
        .collect()
}

/// `frames` frames of a sound played at a rate where its period is exactly a frame: frame n is
/// samples `n * FRAME` to `(n + 1) * FRAME`, taken as they are, as Serum's resampling takes
/// them. Short of samples, the rest are silence.
pub fn frames_in_order(samples: &[f32], frames: usize) -> Vec<Vec<Complex>> {
    (0..frames)
        .map(|frame| {
            let wave: Vec<f32> = (0..FRAME)
                .map(|n| samples.get(frame * FRAME + n).copied().unwrap_or(0.0))
                .collect();
            forward_real(&wave)
        })
        .collect()
}

/// Where the frames of a sound `length` samples long start, for `frames` of them evenly spaced
/// from its first period to its last. A sound shorter than a period gives one frame, from its
/// start.
pub fn evenly_spaced(length: f64, period: f64, frames: usize) -> Vec<f64> {
    let room = (length - period).max(0.0);
    if frames <= 1 || room == 0.0 {
        return vec![0.0];
    }
    (0..frames)
        .map(|frame| frame as f64 * room / (frames - 1) as f64)
        .collect()
}

/// Where the frames of a sound start for a frame to every whole period, one after another; or,
/// where there are more periods than `most`, for `most` frames evenly spaced.
pub fn every_period(length: f64, period: f64, most: usize) -> Vec<f64> {
    let periods = (length / period) as usize;
    if periods <= most {
        (0..periods.max(1)).map(|n| n as f64 * period).collect()
    } else {
        evenly_spaced(length, period, most)
    }
}

/// The period of a sound in samples, between those of `highest` and `lowest`, in hertz, by the
/// YIN method of de Cheveigne and Kawahara on the middle of the sound: the lag at which the
/// sound least differs from itself, the difference at each lag taken over the mean of those
/// before it, the first dip below 0.15 or failing one the deepest, and between lags by a
/// parabola through the dip. None where the sound is too short, or repeats so little that its
/// deepest dip is above a half.
pub fn find_period(samples: &[f32], rate: f64, lowest: f64, highest: f64) -> Option<f64> {
    let longest = ((rate / lowest) as usize).min(samples.len() / 3);
    let shortest = ((rate / highest) as usize).max(2);
    if longest <= shortest + 2 {
        return None;
    }
    let window = longest;
    let start = (samples.len() - window - longest) / 2;
    let sound = &samples[start..start + window + longest];
    let mut normalized = vec![1.0f64; longest + 1];
    let mut running = 0.0;
    for lag in 1..=longest {
        let difference: f64 = (0..window)
            .map(|n| {
                let d = f64::from(sound[n]) - f64::from(sound[n + lag]);
                d * d
            })
            .sum();
        running += difference;
        normalized[lag] = if running > 0.0 {
            difference * lag as f64 / running
        } else {
            1.0
        };
    }
    let dips = |lag: usize| {
        lag > shortest
            && lag < longest
            && normalized[lag] <= normalized[lag - 1]
            && normalized[lag] <= normalized[lag + 1]
    };
    let found = (shortest..longest)
        .find(|&lag| dips(lag) && normalized[lag] < 0.15)
        .or_else(|| {
            (shortest + 1..longest)
                .min_by(|&a, &b| normalized[a].total_cmp(&normalized[b]))
                .filter(|&lag| normalized[lag] < 0.5)
        })?;
    let (before, at, after) = (
        normalized[found - 1],
        normalized[found],
        normalized[found + 1],
    );
    let bend = before - 2.0 * at + after;
    let nudge = if bend.abs() > 1e-12 {
        0.5 * (before - after) / bend
    } else {
        0.0
    };
    Some(found as f64 + nudge.clamp(-0.5, 0.5))
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;
    use crate::Table;

    /// A sound of harmonics 1, 2, and 5 at amplitudes 0.5, 0.25, and 0.125, the second a
    /// cosine, at `period` samples.
    fn sound(period: f64, length: usize) -> Vec<f32> {
        (0..length)
            .map(|n| {
                let x = n as f64 / period;
                (0.5 * libm::sin(TAU * x)
                    + 0.25 * libm::cos(TAU * 2.0 * x)
                    + 0.125 * libm::sin(TAU * 5.0 * x)) as f32
            })
            .collect()
    }

    fn check(table: &Table, frame: usize, within: f64) {
        for (harmonic, amplitude, phase) in [(1, 0.5, 0.0), (2, 0.25, 0.25), (5, 0.125, 0.0)] {
            let (heard, turned) = table.harmonic(frame, harmonic);
            let turned = if turned > 0.5 { turned - 1.0 } else { turned };
            assert!(
                (heard - amplitude).abs() < within && (turned - phase).abs() < within,
                "frame {frame} harmonic {harmonic}: {heard} at {turned}"
            );
        }
        assert!(table.harmonic(frame, 3).0 < within && table.harmonic(frame, 4).0 < within);
    }

    #[test]
    fn every_frame_of_a_steady_sound_is_its_period_in_the_same_phase() {
        // A period that is no whole number of samples, shorter than a frame.
        let period = 436.3636;
        let samples = sound(period, 48_000);
        let starts = evenly_spaced(40_000.0, period, 16);
        let starts: Vec<f64> = starts.into_iter().map(|start| start + 1000.0).collect();
        let table = Table::from_spectra(frames_from_sound(&samples, period, &starts));
        assert_eq!(table.frames(), 16);
        for frame in 0..16 {
            check(&table, frame, 2e-5);
        }
    }

    #[test]
    fn the_frames_at_a_sound_s_two_ends_are_as_clean_as_the_rest() {
        // The sound begins and ends in the middle of things, its octave's cosine at a quarter:
        // the first frame starts at its first sample, and the last ends at its last.
        let period = 436.3636;
        let samples = sound(period, 48_000);
        let starts = evenly_spaced(48_000.0, period, 3);
        let table = Table::from_spectra(frames_from_sound(&samples, period, &starts));
        for frame in 0..3 {
            check(&table, frame, 2e-5);
            for harmonic in 6..=200 {
                assert!(
                    table.harmonic(frame, harmonic).0 < 1e-5,
                    "frame {frame} harmonic {harmonic}: {}",
                    table.harmonic(frame, harmonic).0
                );
            }
        }
    }

    #[test]
    fn a_period_longer_than_a_frame_keeps_what_the_frame_can_hold() {
        let period = 5000.0;
        let samples = sound(period, 30_000);
        let table = Table::from_spectra(frames_from_sound(&samples, period, &[10_000.0, 12_345.6]));
        check(&table, 0, 5e-4);
        check(&table, 1, 5e-4);
    }

    #[test]
    fn frames_start_at_every_period_or_evenly_spaced() {
        assert_eq!(every_period(1000.0, 300.0, 256), [0.0, 300.0, 600.0]);
        assert_eq!(every_period(1000.0, 100.0, 4), [0.0, 300.0, 600.0, 900.0]);
        assert_eq!(every_period(100.0, 300.0, 4), [0.0]);
        assert_eq!(evenly_spaced(1000.0, 200.0, 5), [0.0, 200.0, 400.0, 600.0, 800.0]);
        assert_eq!(evenly_spaced(1000.0, 200.0, 1), [0.0]);
    }

    #[test]
    fn a_period_is_found_between_samples() {
        let period = 436.3636;
        let samples = sound(period, 24_000);
        let found = find_period(&samples, 48_000.0, 20.0, 2000.0).unwrap();
        assert!((found - period).abs() < 0.05, "{found}");
        // Noise repeats nowhere.
        let mut state = 12345u64;
        let noise: Vec<f32> = (0..24_000)
            .map(|_| {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                ((state >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
            })
            .collect();
        assert_eq!(find_period(&noise, 48_000.0, 20.0, 2000.0), None);
        assert_eq!(find_period(&samples[..4], 48_000.0, 20.0, 2000.0), None);
    }
}

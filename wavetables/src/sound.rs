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

use calmsynth_dsp::fft::{Complex, ComplexFft, Direction, forward_real};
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
        (sine, cosine) = (sine * turn_cosine + cosine * turn_sine, cosine * turn_cosine - sine * turn_sine);
    }
    if weights.abs() > 1e-12 { sum / weights } else { 0.0 }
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
            let wave: Vec<f32> = (0..FRAME).map(|n| samples.get(frame * FRAME + n).copied().unwrap_or(0.0)).collect();
            forward_real(&wave)
        })
        .collect()
}

/// How long the envelopes' lifter keeps, in seconds: what changes faster across the spectrum
/// than a quefrency of 2 ms, a voice's harmonics up to 500 Hz, is smoothed away.
pub const LIFTER_SECONDS: f64 = 0.002;

/// The spectral envelope of `frames` slices of a sound at `rate`, evenly spaced from a frame
/// after its start to a frame before its end (from end to end where it is under four frames), each a frame whose harmonic h is the envelope at h rate / 2048, the frequency a
/// frame of 2048 samples of it would put there, with no phase (a sine). Each slice is 4096
/// samples under a Hann window, centred on its place; its log spectrum is smoothed by the
/// cepstrum, the transform of the log spectrum kept below [`LIFTER_SECONDS`] of quefrency with a
/// half-cosine taper, so that the harmonics of a voice are smoothed into the formants they sit
/// on and the voice's pitch is gone (Oppenheim and Schafer; the "cepstral smoothing" of speech
/// coding).
///
/// `upper` takes the true envelope instead (Röbel and Rodet, "Efficient spectral envelope
/// estimation and its application to pitch shifting and envelope preservation", DAFx 2005): the
/// log spectrum, wherever it is below its smoothed curve, lifted to it, and smoothed again, until
/// the curve is within 2 dB of every peak. The plain smoothing averages a voice's harmonics with
/// the gaps between them, so its formants are washed a little and its level falls the further
/// apart the harmonics are; the true envelope rests on the harmonics' peaks, so its formants are
/// as sharp as the voice's and its level the same at any pitch. A harmonic's amplitude is the envelope's, as a sine of full scale the window turns
/// into 1024, so a table of them is near the sound's own level; a filter table brings it to 0 dB.
pub fn envelopes(samples: &[f32], rate: f64, frames: usize, upper: bool, window: usize) -> Vec<Vec<Complex>> {
    const SIZE: usize = 2 * FRAME;
    let window = window.clamp(256, SIZE);
    let forward = ComplexFft::new(SIZE.trailing_zeros(), Direction::Forward);
    let inverse = ComplexFft::new(SIZE.trailing_zeros(), Direction::Inverse);
    // The Hann window, `window` long, in the middle of the transform, zeros either side.
    let hann: Vec<f32> = (0..SIZE)
        .map(|n| {
            let at = n as isize - (SIZE - window) as isize / 2;
            if at < 0 || at >= window as isize {
                0.0
            } else {
                (0.5 - 0.5 * (2.0 * PI * at as f64 / window as f64).cos()) as f32
            }
        })
        .collect();
    let plain_keep = ((LIFTER_SECONDS * rate) as usize).clamp(4, SIZE / 2 - 1);
    let frames = frames.max(1);
    let length = samples.len();
    let mut work = vec![Complex::ZERO; SIZE];
    // A log spectrum smoothed by the cepstrum: into it, kept below `keep` samples of quefrency
    // under a half-cosine taper, and back.
    let mut smooth = |log: &[f32], into: &mut [f32], keep: usize| {
        for (bin, &l) in work.iter_mut().zip(log) {
            *bin = Complex::new(l, 0.0);
        }
        inverse.run(&mut work);
        for (n, bin) in work.iter_mut().enumerate() {
            let quefrency = n.min(SIZE - n);
            let taper =
                if quefrency >= keep { 0.0 } else { (0.5 + 0.5 * (PI * quefrency as f64 / keep as f64).cos()) as f32 };
            *bin = Complex::new(bin.re * taper / SIZE as f32, 0.0);
        }
        forward.run(&mut work);
        for (out, bin) in into.iter_mut().zip(&work) {
            *out = bin.re;
        }
    };
    let (mut log, mut lifted, mut smoothed) = (vec![0.0f32; SIZE], vec![0.0f32; SIZE], vec![0.0f32; SIZE]);
    let mut spectrum_in = vec![Complex::ZERO; SIZE];
    // A sine of amplitude a under the window is a bin of a window / 4.
    let scale = window as f32 / 4.0;
    slice_centres(length, frames, window)
        .into_iter()
        .map(|centre| {
            for (n, bin) in spectrum_in.iter_mut().enumerate() {
                let at = (centre + n).checked_sub(SIZE / 2);
                let x = at.and_then(|at| samples.get(at)).copied().unwrap_or(0.0);
                *bin = Complex::new(x * hann[n], 0.0);
            }
            forward.run(&mut spectrum_in);
            for (l, bin) in log.iter_mut().zip(&spectrum_in) {
                *l = (bin.abs() + 1e-9).ln();
            }
            if !upper {
                smooth(&log, &mut smoothed, plain_keep);
            } else {
                // The slice's own period, where it has one: the lifter half of it and the fill
                // half the gap between its harmonics, as Röbel and Rodet set them; a slice
                // without one, noise or a consonant, as the plain smoothing has them.
                let slice: Vec<f32> = (0..SIZE)
                    .map(|n| (centre + n).checked_sub(SIZE / 2).and_then(|at| samples.get(at)).copied().unwrap_or(0.0))
                    .collect();
                let period = find_period(&slice, rate, 60.0, 1000.0);
                let keep = period.map_or(plain_keep, |p| ((p / 2.0) as usize).clamp(4, SIZE / 2 - 1));
                let gap = period.map_or(TRUE_ENVELOPE_FILL, |p| rate / p / 2.0);
                // Begun from the spectrum with its valleys filled to the peaks either side,
                // smoothed: near the peaks already, where from the plain smoothing it takes
                // hundreds of passes to climb out of a low voice's deep gaps between harmonics.
                let reach = (gap * SIZE as f64 / rate).round() as usize;
                for (k, l) in lifted.iter_mut().enumerate() {
                    *l = (k.saturating_sub(reach)..=(k + reach).min(SIZE - 1)).map(|j| log[j]).fold(f32::MIN, f32::max);
                }
                smooth(&lifted, &mut smoothed, keep);
                // The true envelope: the spectrum lifted to the smoothed curve wherever it is
                // below, and smoothed again, until the curve is within 2 dB of every peak.
                for _ in 0..TRUE_ENVELOPE_PASSES {
                    let mut gap = 0.0f32;
                    for ((l, &original), &s) in lifted.iter_mut().zip(&log).zip(&smoothed) {
                        gap = gap.max(original - s);
                        // Overshot by the step where the curve is under a peak, so it climbs in a
                        // few passes rather than hundreds.
                        *l = if original > s { s + TRUE_ENVELOPE_STEP * (original - s) } else { s };
                    }
                    if gap < TRUE_ENVELOPE_GAP {
                        break;
                    }
                    smooth(&lifted, &mut smoothed, keep);
                }
            }
            let mut spectrum = vec![Complex::ZERO; BINS];
            for (h, bin) in spectrum.iter_mut().enumerate().skip(1) {
                let amplitude = (smoothed[2 * h].exp() / scale).min(1e3);
                // A sine of amplitude a is the bin -i a N / 2.
                *bin = Complex::new(0.0, -amplitude * FRAME as f32 / 2.0);
            }
            spectrum
        })
        .collect()
}

/// Where `frames` slices of a sound `length` samples long are centred, evenly spaced from half a
/// `window` after its start to half one before its end, so that no window hangs over the edge of
/// the file, whose step is a click across every harmonic; from end to end where the sound is
/// under two windows.
pub fn slice_centres(length: usize, frames: usize, window: usize) -> Vec<usize> {
    let frames = frames.max(1);
    let (first, last) = if length > 2 * window { (window / 2, length - window / 2) } else { (0, length) };
    (0..frames)
        .map(|frame| {
            if frames == 1 {
                (first + last) / 2
            } else {
                first + (frame as f64 * (last - first) as f64 / (frames - 1) as f64) as usize
            }
        })
        .collect()
}

/// Each slice's voicing ([`voicing`]), centred at `centres`, read over `window` samples or 2048,
/// whichever is longer, so that a voice down to 60 Hz has its three periods.
pub fn voicings(samples: &[f32], rate: f64, centres: &[usize], window: usize) -> Vec<f64> {
    let reach = window.max(FRAME) / 2;
    centres
        .iter()
        .map(|&centre| {
            let slice: Vec<f32> = (0..2 * reach)
                .map(|n| (centre + n).checked_sub(reach).and_then(|at| samples.get(at)).copied().unwrap_or(0.0))
                .collect();
            voicing(&slice, rate)
        })
        .collect()
}

/// The most passes the true envelope takes, and how near every peak it stops: 2 dB, in the
/// natural log's units.
const TRUE_ENVELOPE_PASSES: usize = 80;
const TRUE_ENVELOPE_GAP: f32 = 2.0 / 8.685_89;
/// How far past a peak the true envelope aims, as times its shortfall under it: at 16 a voice's
/// envelope converges in a pass or two and lies within half a dB of its peaks and of the dips
/// between its formants (measured on a voice at "ee": 300 Hz, 1 kHz, 2.25, 3, and 5 kHz), where
/// at 1, the plain lifting, it climbs 0.03 dB a pass, stops 4 dB short after 80, and fills the
/// dips 13 dB.
const TRUE_ENVELOPE_STEP: f32 = 16.0;
/// How far either side the true envelope's start fills a valley from, in hertz, where a slice
/// has no pitch: half the gap between the harmonics of a voice at 300 Hz.
const TRUE_ENVELOPE_FILL: f64 = 150.0;

/// Where the frames of a sound `length` samples long start, for `frames` of them evenly spaced
/// from its first period to its last. A sound shorter than a period gives one frame, from its
/// start.
pub fn evenly_spaced(length: f64, period: f64, frames: usize) -> Vec<f64> {
    let room = (length - period).max(0.0);
    if frames <= 1 || room == 0.0 {
        return vec![0.0];
    }
    (0..frames).map(|frame| frame as f64 * room / (frames - 1) as f64).collect()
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
    let (lag, depth) = yin(samples, rate, lowest, highest)?;
    (depth < 0.5).then_some(lag)
}

/// YIN's best lag in samples, between parabolic neighbours, and how deep its dip is, the sound's
/// difference from itself there over the mean of those before it: near 0 for a clear period, near
/// 1 for noise. The first dip below 0.15, or failing one the deepest. None where the sound is too
/// short for a period between `highest` and `lowest`, or silent.
fn yin(samples: &[f32], rate: f64, lowest: f64, highest: f64) -> Option<(f64, f64)> {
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
        normalized[lag] = if running > 0.0 { difference * lag as f64 / running } else { 1.0 };
    }
    if running <= 0.0 {
        return None;
    }
    let dips = |lag: usize| {
        lag > shortest
            && lag < longest
            && normalized[lag] <= normalized[lag - 1]
            && normalized[lag] <= normalized[lag + 1]
    };
    let found = (shortest..longest)
        .find(|&lag| dips(lag) && normalized[lag] < 0.15)
        .or_else(|| (shortest + 1..longest).min_by(|&a, &b| normalized[a].total_cmp(&normalized[b])))?;
    let (before, at, after) = (normalized[found - 1], normalized[found], normalized[found + 1]);
    let bend = before - 2.0 * at + after;
    let nudge = if bend.abs() > 1e-12 { 0.5 * (before - after) / bend } else { 0.0 };
    Some((found as f64 + nudge.clamp(-0.5, 0.5), at))
}

/// How clearly a sound has a pitch, from 0 to 1: 1 less twice the depth of YIN's best dip, held
/// to 0 at a depth of a half, so a clear vowel is near 1 and a consonant, a breath, or noise near
/// 0. Silence is 0.
pub fn voicing(samples: &[f32], rate: f64) -> f64 {
    yin(samples, rate, 60.0, 1000.0).map_or(0.0, |(_, depth)| (1.0 - 2.0 * depth).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {

    /// A second at 48 kHz of a voice at `pitch`: its harmonics shaped by one formant at 1 kHz,
    /// 200 Hz wide, over a floor a tenth as loud.
    fn voice(pitch: f64) -> Vec<f32> {
        let formant = |f: f64| 0.1 + 1.0 / (1.0 + ((f - 1000.0) / 100.0).powi(2));
        (0..48_000)
            .map(|n| {
                let t = n as f64 / 48_000.0;
                (1..(20_000.0 / pitch) as usize)
                    .map(|h| formant(h as f64 * pitch) * (2.0 * PI * h as f64 * pitch * t).sin())
                    .sum::<f64>() as f32
                    * 0.05
            })
            .collect()
    }

    /// The envelope's level in dB at `hertz`, harmonic hertz / (48000 / 2048).
    fn level(spectrum: &[Complex], hertz: f64) -> f64 {
        let h = (hertz / (48_000.0 / FRAME as f64)).round() as usize;
        20.0 * f64::from(spectrum[h].abs()).log10()
    }

    #[test]
    fn an_envelope_has_the_formant_and_not_the_voices_pitch() {
        for pitch in [120.0, 180.0] {
            let frames = envelopes(&voice(pitch), 48_000.0, 3, false, 2 * FRAME);
            let middle = &frames[1];
            let peak = level(middle, 1000.0);
            assert!(peak - level(middle, 4000.0) > 12.0, "{pitch}: the formant stands out");
            // Between two harmonics as on one: the harmonics are smoothed away.
            let between = level(middle, 1000.0 + pitch / 2.0);
            assert!((peak - between).abs() < 3.0, "{pitch}: {peak} against {between}");
        }
        // Two pitches, one formant: the same envelope there, within 3 dB.
        let (low, high) = (
            envelopes(&voice(120.0), 48_000.0, 3, false, 2 * FRAME),
            envelopes(&voice(180.0), 48_000.0, 3, false, 2 * FRAME),
        );
        let difference =
            (level(&low[1], 1000.0) - level(&low[1], 3000.0)) - (level(&high[1], 1000.0) - level(&high[1], 3000.0));
        assert!(difference.abs() < 3.0, "{difference}");
    }

    #[test]
    fn a_vowel_is_voiced_and_noise_and_silence_are_not() {
        let vowel = voice(150.0);
        let mut seed = 1u32;
        let noise: Vec<f32> = (0..48_000)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed as f32 / u32::MAX as f32 - 0.5
            })
            .collect();
        let at = |sound: &[f32]| voicings(sound, 48_000.0, &slice_centres(sound.len(), 3, 2048), 2048);
        assert!(at(&vowel).iter().all(|&v| v > 0.9), "{:?}", at(&vowel));
        assert!(at(&noise).iter().all(|&v| v < 0.2), "{:?}", at(&noise));
        assert_eq!(at(&vec![0.0; 48_000]), vec![0.0; 3]);
    }

    #[test]
    fn the_true_envelope_rests_on_the_peaks_at_any_pitch() {
        // At the formant the voice's loudest harmonics are within a dB or two of 0.05 * 1.1 of
        // full scale, a bin of 0.055 * 1024 as a frame keeps them, +35.0 dB. The plain smoothing
        // averages the gaps between them in, 30 dB and more under, and lower the further apart
        // they are; the true envelope, on them, is near them at either pitch.
        let peak = 20.0 * (0.055f64 * 1024.0).log10();
        let at = |pitch: f64, upper: bool, hertz: f64| {
            level(&envelopes(&voice(pitch), 48_000.0, 3, upper, 2 * FRAME)[1], hertz)
        };
        for pitch in [120.0, 180.0] {
            let (plain, upper) = (at(pitch, false, 1000.0), at(pitch, true, 1000.0));
            assert!(peak - upper < 10.0, "{pitch}: the true envelope at {upper}, the peaks at {peak}");
            assert!(peak - plain > 30.0, "{pitch}: the plain envelope at {plain}");
            // The formant still stands out.
            assert!(upper - at(pitch, true, 4000.0) > 10.0, "{pitch}");
        }
        let apart = |upper: bool| (at(120.0, upper, 1000.0) - at(180.0, upper, 1000.0)).abs();
        assert!(apart(true) < 3.0 && apart(false) > 6.0, "{} against {}", apart(true), apart(false));
    }
    use std::f64::consts::TAU;

    use super::*;
    use crate::Table;

    /// A sound of harmonics 1, 2, and 5 at amplitudes 0.5, 0.25, and 0.125, the second a
    /// cosine, at `period` samples.
    fn sound(period: f64, length: usize) -> Vec<f32> {
        (0..length)
            .map(|n| {
                let x = n as f64 / period;
                (0.5 * libm::sin(TAU * x) + 0.25 * libm::cos(TAU * 2.0 * x) + 0.125 * libm::sin(TAU * 5.0 * x)) as f32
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

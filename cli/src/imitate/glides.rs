//! What moves in a recording, followed one tone at a time and taken out of it: a blaster's dive,
//! a chirp, a zap. Each is a single oscillator's pitch, level, and phase through time, and what
//! is left when they are gone is for another engine to play (docs/cli/imitate.md, section 6.2).
//!
//! A tone is looked for in short windows bent back straight: against sines that glide at each of
//! a few slopes, so that one falling octaves in a tenth of a second is still one sharp line and
//! not a smear. The likeliest path through those is the tone's; it is measured along that path,
//! taken out as an oscillator would play it, and the next looked for in what is left.

use std::f64::consts::{LN_2, TAU};

/// The window a tone is looked for in, in seconds: a glide is near enough a straight line in it.
const WINDOW: f64 = 0.024;
/// The lowest pitch looked for, and the steps up from it: half a semitone each, to 8.9 kHz.
const LOWEST: f64 = 100.0;
const STEP: f64 = 0.5;
const PITCHES: usize = 156;
/// The slopes a window is bent back by, in octaves a second.
const SLOPES: [f64; 11] = [-60.0, -40.0, -25.0, -15.0, -8.0, -4.0, 0.0, 4.0, 8.0, 15.0, 30.0];
/// The furthest a tone moves between two moments, in steps.
const FURTHEST: usize = 12;
/// How much a step off the slope heard costs a path, in dB.
const STRAY: f64 = 3.0;
/// A tone's level is averaged over this, in seconds, three times over.
const WIDTH: f64 = 0.005;

/// One tone that moves, at moments evenly spaced over the whole recording.
#[derive(Clone, Debug)]
pub struct Glide {
    pub hertz: Vec<f64>,
    pub levels: Vec<f64>,
    /// Its phase beside its pitch's own, in cycles, as a sine's.
    pub phases: Vec<f64>,
    /// The share of the recording's energy that went with it.
    pub share: f64,
}

impl Glide {
    /// Its pitch as its table is rooted at: the middle of where it is, in octaves.
    pub fn root(&self) -> f64 {
        (self.hertz.iter().map(|h| h.log2()).sum::<f64>() / self.hertz.len().max(1) as f64).exp2()
    }

    /// Where it is heard to begin and to end: its pitch at the first and last moments it is
    /// within 20 dB of its loudest.
    pub fn ends(&self) -> (f64, f64) {
        let loudest = self.levels.iter().copied().fold(0.0, f64::max);
        let heard = |v: &&f64| **v > 0.1 * loudest;
        let first = self.levels.iter().position(|v| heard(&v)).unwrap_or(0);
        let last = self.levels.iter().rposition(|v| heard(&v)).unwrap_or(0);
        (self.hertz[first], self.hertz[last])
    }
}

/// The path of the strongest tone in `x`, its hertz at each of `moments`.
fn path(x: &[f64], rate: f64, moments: usize) -> Vec<f64> {
    // Every other sample is enough for tones under 9 kHz, each the mean of two.
    let halved: Vec<f32>;
    let (x, rate): (&[f32], f64) = {
        let by = if rate >= 40_000.0 { 2 } else { 1 };
        halved = x.chunks(by).map(|c| (c.iter().sum::<f64>() / c.len() as f64) as f32).collect();
        (&halved, rate / by as f64)
    };
    let length = ((WINDOW * rate) as usize).max(8);
    let window: Vec<f64> = (0..length).map(|n| 0.5 - 0.5 * (TAU * (n as f64 + 0.5) / length as f64).cos()).collect();
    let whole: f64 = window.iter().sum();
    let hertz: Vec<f64> = (0..PITCHES).map(|k| LOWEST * (k as f64 * STEP / 12.0).exp2()).collect();
    // The gliding sines, windowed, a slope after another.
    let sines: Vec<(Vec<f32>, Vec<f32>)> = SLOPES
        .iter()
        .flat_map(|&slope| hertz.iter().map(move |&f| (slope, f)))
        .map(|(slope, f)| {
            (0..length)
                .map(|n| {
                    let t = (n as f64 - 0.5 * length as f64) / rate;
                    let bend = slope * LN_2;
                    let turned = if bend == 0.0 { t } else { ((bend * t).exp() - 1.0) / bend };
                    let (s, c) = (TAU * f * turned).sin_cos();
                    ((window[n] * c / whole) as f32, (window[n] * s / whole) as f32)
                })
                .unzip()
        })
        .collect();
    let spacing = x.len() as f64 / (moments - 1).max(1) as f64;
    // Each moment's levels in dB and the slope each pitch was loudest at.
    let heard: Vec<(Vec<f64>, Vec<f64>)> = crate::fit::in_parallel(moments, |m| {
        let from = (m as f64 * spacing) as isize - length as isize / 2;
        let piece: Vec<f32> = (0..length as isize)
            .map(|n| usize::try_from(from + n).ok().and_then(|n| x.get(n)).copied().unwrap_or(0.0))
            .collect();
        let mut levels = vec![0.0f64; PITCHES];
        let mut slopes = vec![0.0f64; PITCHES];
        for (i, (cosine, sine)) in sines.iter().enumerate() {
            let k = i % PITCHES;
            if hertz[k] > 0.45 * rate {
                continue;
            }
            // In lanes of eight, which the compiler makes one instruction each.
            let (mut re, mut im) = ([0.0f32; 8], [0.0f32; 8]);
            for ((p, c), s) in piece.chunks_exact(8).zip(cosine.chunks_exact(8)).zip(sine.chunks_exact(8)) {
                for l in 0..8 {
                    re[l] += p[l] * c[l];
                    im[l] += p[l] * s[l];
                }
            }
            let (re, im) = (f64::from(re.iter().sum::<f32>()), f64::from(im.iter().sum::<f32>()));
            let level = 2.0 * (re * re + im * im).sqrt();
            if level > levels[k] {
                levels[k] = level;
                slopes[k] = SLOPES[i / PITCHES];
            }
        }
        (levels.into_iter().map(|a| 20.0 * (a + 1e-5).log10()).collect(), slopes)
    });
    let loudest = heard.iter().flat_map(|h| h.0.iter().copied()).fold(f64::NEG_INFINITY, f64::max);
    // How much a pitch stands out of its moment, and how loud it is in the whole.
    let worth: Vec<Vec<f64>> = heard
        .iter()
        .map(|(levels, _)| {
            let mut sorted = levels.clone();
            sorted.sort_by(f64::total_cmp);
            let middle = sorted[PITCHES / 2];
            levels.iter().map(|l| (l - middle).clamp(0.0, 30.0) + 0.5 * (l - loudest)).collect()
        })
        .collect();
    // Steps a moment for each octave a second.
    let steps = 12.0 / STEP * spacing / rate;
    let mut score = worth[0].clone();
    let mut back: Vec<Vec<usize>> = Vec::with_capacity(moments);
    for m in 1..moments {
        let (mut next, mut from) = (vec![f64::NEG_INFINITY; PITCHES], vec![0; PITCHES]);
        for a in 0..PITCHES {
            let expected = heard[m - 1].1[a] * steps;
            for b in a.saturating_sub(FURTHEST)..(a + FURTHEST + 1).min(PITCHES) {
                let v = score[a] - STRAY * (b as f64 - a as f64 - expected).abs();
                if v > next[b] {
                    next[b] = v;
                    from[b] = a;
                }
            }
        }
        for (n, w) in next.iter_mut().zip(&worth[m]) {
            *n += w;
        }
        score = next;
        back.push(from);
    }
    let mut at = (0..PITCHES).max_by(|&a, &b| score[a].total_cmp(&score[b])).unwrap_or(0);
    let mut places = vec![at as f64; moments];
    for m in (0..moments - 1).rev() {
        at = back[m][at];
        places[m] = at as f64;
    }
    // Smoothed over seven moments: a path goes by whole steps.
    const SMOOTH: [f64; 7] = [0.036_612, 0.125, 0.213_388, 0.25, 0.213_388, 0.125, 0.036_612];
    (0..moments)
        .map(|m| {
            let place: f64 = SMOOTH
                .iter()
                .enumerate()
                .map(|(i, w)| w * places[(m + i).saturating_sub(3).min(moments - 1)])
                .sum();
            LOWEST * (place * STEP / 12.0).exp2()
        })
        .collect()
}

/// A line through `values`, one at each moment, at the share `along` of the way through them.
fn line(values: &[f64], along: f64) -> f64 {
    let at = (along * (values.len() - 1) as f64).clamp(0.0, (values.len() - 1) as f64);
    let below = (at as usize).min(values.len() - 1);
    let above = (below + 1).min(values.len() - 1);
    values[below] + (values[above] - values[below]) * (at - below as f64)
}

/// The tones that move in `x`, at most `most`, the strongest first, each with what is left of the
/// recording once it and those before it are gone. It stops at one that takes less than a
/// fortieth of the recording's energy with it.
pub fn split(x: &[f64], rate: f64, moments: usize, most: usize) -> Vec<(Glide, Vec<f64>)> {
    let energy = |v: &[f64]| v.iter().map(|s| s * s).sum::<f64>();
    let whole = energy(x);
    let mut found: Vec<(Glide, Vec<f64>)> = Vec::new();
    if whole <= 0.0 || moments < 2 || (x.len() as f64) < 2.0 * WINDOW * rate {
        return found;
    }
    let seconds = x.len() as f64 / rate;
    let mut left = x.to_vec();
    while found.len() < most {
        let hertz = path(&left, rate, moments);
        let octaves: Vec<f64> = hertz.iter().map(|h| h.log2()).collect();
        let per_sample: Vec<f64> = (0..left.len()).map(|n| line(&octaves, n as f64 / left.len() as f64).exp2()).collect();
        let cycles = super::track::cycles_of(&per_sample, rate);
        let (levels, phases) = super::track::harmonic(&left, &cycles, 1, (WIDTH * rate) as usize, rate);
        let (levels, phases) =
            (super::framed(&levels, seconds, moments), super::framed_phase(&levels, &phases, seconds, moments));
        // Taken out as its oscillator plays it, a line from moment to moment.
        let after: Vec<f64> = left
            .iter()
            .enumerate()
            .map(|(n, s)| {
                let along = n as f64 / left.len() as f64;
                s - line(&levels, along) * (TAU * (cycles[n] + line(&phases, along)).fract()).sin()
            })
            .collect();
        let share = (energy(&left) - energy(&after)) / whole;
        if share < 0.025 {
            break;
        }
        left = after;
        found.push((Glide { hertz, levels, phases, share }, left.clone()));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dive_through_noise_is_followed_and_taken_out() {
        let rate = 44_100.0;
        let mut seed = 7u32;
        // From 3500 Hz to 500 in a fifth of a second, and there after, with noise 20 dB under it.
        let pitch = |t: f64| if t < 0.2 { 3500.0 * (500.0f64 / 3500.0).powf(t / 0.2) } else { 500.0 };
        let mut phase = 0.0;
        let x: Vec<f64> = (0..(0.6 * rate) as usize)
            .map(|n| {
                let t = n as f64 / rate;
                phase += pitch(t) / rate;
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let hiss = f64::from(seed >> 8) / f64::from(1u32 << 24) - 0.5;
                (-3.0 * t).exp() * 0.5 * (TAU * phase).sin() + 0.08 * hiss
            })
            .collect();
        let found = split(&x, rate, 201, 4);
        assert!(!found.is_empty());
        let (glide, _) = &found[0];
        assert!(glide.share > 0.9, "it took {:.2} of the energy", glide.share);
        for (m, hertz) in glide.hertz.iter().enumerate().skip(8).take(180) {
            let t = m as f64 * 0.003;
            let cents = 1200.0 * (hertz / pitch(t)).log2();
            assert!(cents.abs() < 120.0, "{hertz:.0} Hz at {t:.3} s is {cents:.0} cents off");
        }
        let (from, to) = glide.ends();
        assert!(from > 2800.0 && to < 540.0, "from {from:.0} to {to:.0}");
        // What is left is the noise: no more tones worth an oscillator.
        assert!(found.len() <= 2, "{} tones", found.len());
    }

    #[test]
    fn silence_and_a_click_have_no_tones() {
        assert!(split(&vec![0.0; 44_100], 44_100.0, 201, 4).is_empty());
        assert!(split(&[1.0, 0.5, 0.0], 44_100.0, 201, 4).is_empty());
    }
}

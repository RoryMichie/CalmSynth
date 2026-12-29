//! Designs for the synthesizers, worked out from the recording's harmonics through time rather
//! than found by playing patch after patch: where a fit by ear starts decides most of where it
//! ends, and a blind start lands FM and analog patches in harsh corners they never leave.
//!
//! FM: phase modulation of a sine at ratio c by one at ratio m, index I, is the sum over n of
//! J_n(I) sin((c + n m) w t), a component at a negative frequency folded back with its sign
//! turned. So for each modulator ratio the index that gives each moment's harmonics their shape
//! is found from the Bessel functions alone; the ratio whose indices fit best is kept, and the
//! index through time is drawn as a level and a sweep falling on an envelope. The second stack
//! takes what the first leaves: a carrier on the harmonic it lacks most.
//!
//! Analog: a saw's harmonics fall as 1/k, a square's odd ones as 1/k, a triangle's odd ones as
//! 1/k squared, through the core filter's low pass of two poles; each moment's cutoff is the one
//! whose shape fits best, the wave whose cutoffs fit best is kept, and the cutoff through time
//! is drawn as a base and an opening falling on the filter's envelope.
//!
//! Tested in cli/src/imitate.rs: an FM tone of known ratio and index, and a saw through a known
//! low pass, are designed back.

use super::spectrum;

/// How many harmonics are measured, at most.
pub const COUNT: usize = 24;

/// The recording's harmonics of `f0` every `hop` seconds over `frames`: each the loudest the
/// spectrum has within a twentieth of the pitch of where the harmonic falls, over at least four
/// periods or 40 ms.
pub fn harmonics(x: &[f64], rate: f64, f0: f64, hop: f64, frames: usize) -> Vec<Vec<f64>> {
    let count = ((0.45 * rate / f0) as usize).clamp(1, COUNT);
    let window = ((0.04f64.max(4.0 / f0)) * rate) as usize;
    (0..frames)
        .map(|j| {
            let from = ((j as f64 * hop * rate) as usize).saturating_sub(window / 2);
            let (m, bin) = spectrum(x, from, window, rate);
            (1..=count)
                .map(|k| {
                    let centre = k as f64 * f0 / bin;
                    let reach = (0.2 * f0 / bin).max(1.0);
                    let lo = ((centre - reach).max(0.0) as usize).min(m.len() - 1);
                    let hi = ((centre + reach).ceil() as usize).clamp(lo + 1, m.len());
                    m[lo..hi].iter().copied().fold(0.0, f64::max)
                })
                .collect()
        })
        .collect()
}

/// J_n(x) for n from 0 to [`ORDERS`] and x from 0 to [`MOST_INDEX`], in steps of [`STEP`]: the
/// integral of cos(n t - x sin t) over half a turn, by the midpoint rule.
pub struct Bessel {
    values: Vec<f64>,
}

const ORDERS: usize = 64;
pub const MOST_INDEX: f64 = 12.0;
const STEP: f64 = 0.05;

impl Bessel {
    pub fn new() -> Self {
        let points = 256;
        let steps = (MOST_INDEX / STEP) as usize + 1;
        let mut values = vec![0.0; steps * (ORDERS + 1)];
        for s in 0..steps {
            let x = s as f64 * STEP;
            for n in 0..=ORDERS {
                let mut sum = 0.0;
                for p in 0..points {
                    let t = (p as f64 + 0.5) * std::f64::consts::PI / points as f64;
                    sum += (n as f64 * t - x * t.sin()).cos();
                }
                values[s * (ORDERS + 1) + n] = sum / points as f64;
            }
        }
        Self { values }
    }

    /// J_n(x), n of either sign, x on the grid's nearest step.
    pub fn j(&self, n: i64, x: f64) -> f64 {
        let order = n.unsigned_abs() as usize;
        if order > ORDERS {
            return 0.0;
        }
        let s = ((x / STEP).round() as usize).min((MOST_INDEX / STEP) as usize);
        let v = self.values[s * (ORDERS + 1) + order];
        // J_-n = (-1)^n J_n.
        if n < 0 && order % 2 == 1 { -v } else { v }
    }
}

/// The harmonics 1 to `count` a carrier at whole ratio `c` makes, modulated at whole ratio `m`
/// by index `index`, its amplitude 1.
pub fn fm_spectrum(bessel: &Bessel, c: i64, m: i64, index: f64, count: usize) -> Vec<f64> {
    let mut out = vec![0.0; count];
    for n in -(ORDERS as i64)..=(ORDERS as i64) {
        let k = c + n * m;
        let (place, sign) = if k > 0 { (k, 1.0) } else { (-k, -1.0) };
        if place >= 1 && (place as usize) <= count {
            out[place as usize - 1] += sign * bessel.j(n, index);
        }
    }
    out.iter_mut().for_each(|v| *v = v.abs());
    out
}

/// How far a shape is from a moment's harmonics, in dB squared, weighed by how loud each is,
/// both floored 50 dB under their loudest and their levels matched; and the gain that matches
/// them, as a ratio.
pub fn shape_apart(target: &[f64], made: &[f64]) -> (f64, f64) {
    let top_t = target.iter().copied().fold(0.0, f64::max).max(1e-12);
    let top_m = made.iter().copied().fold(0.0, f64::max).max(1e-12);
    let db = |v: f64, top: f64| 20.0 * (v / top).max(10f64.powf(-50.0 / 20.0)).log10();
    let weights: Vec<f64> = target.iter().map(|&t| (t / top_t).powi(2) + 0.01).collect();
    let total: f64 = weights.iter().sum();
    let offset = target
        .iter()
        .zip(made)
        .zip(&weights)
        .map(|((&t, &m), &w)| w * (db(t, top_t) - db(m, top_m)))
        .sum::<f64>()
        / total;
    let apart = target
        .iter()
        .zip(made)
        .zip(&weights)
        .map(|((&t, &m), &w)| w * (db(t, top_t) - db(m, top_m) - offset).powi(2))
        .sum::<f64>()
        / total;
    (apart, top_t / top_m * 10f64.powf(offset / 20.0))
}

/// A curve through time drawn as a level and a sweep falling 60 dB in `decay` seconds: the
/// level, the sweep, and the decay nearest the curve, weighed by `weights`.
pub fn falling(values: &[f64], times: &[f64], weights: &[f64]) -> (f64, f64, f64) {
    let mut best = (f64::INFINITY, values.iter().sum::<f64>() / values.len().max(1) as f64, 0.0, 1.0);
    for step in 0..48 {
        let decay = 0.005 * 1.25f64.powi(step);
        let e: Vec<f64> = times.iter().map(|&t| 10f64.powf(-3.0 * t / decay)).collect();
        // Least squares for level + sweep e(t), weighed.
        let (mut sw, mut se, mut see, mut sv, mut sev) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for i in 0..values.len() {
            let w = weights[i];
            sw += w;
            se += w * e[i];
            see += w * e[i] * e[i];
            sv += w * values[i];
            sev += w * e[i] * values[i];
        }
        let det = sw * see - se * se;
        let (mut level, mut sweep) = if det.abs() > 1e-12 {
            ((sv * see - se * sev) / det, (sw * sev - se * sv) / det)
        } else {
            (sv / sw.max(1e-12), 0.0)
        };
        if sweep < 0.0 {
            sweep = 0.0;
            level = sv / sw.max(1e-12);
        }
        level = level.max(0.0);
        let error: f64 = (0..values.len()).map(|i| weights[i] * (values[i] - level - sweep * e[i]).powi(2)).sum();
        if error < best.0 {
            best = (error, level, sweep, decay);
        }
    }
    (best.1, best.2, best.3)
}

/// An FM design for the two stacks of the classic FM kit.
#[derive(Clone, Copy, Debug)]
pub struct Fm {
    pub ratio: f64,
    pub index: f64,
    pub sweep: f64,
    pub index_decay: f64,
    /// The second stack: its carrier's ratio, its modulator's, its index, and its level
    /// against the first.
    pub carrier: f64,
    pub ratio_4: f64,
    pub index_4: f64,
    pub level_3: f64,
    /// How far the design is from the harmonics, in dB, its weighed root mean square.
    #[allow(dead_code)]
    pub apart: f64,
}

/// The FM design nearest a harmonic sound's harmonics through time; `weights` how much each
/// moment counts, its loudness.
pub fn design_fm(bessel: &Bessel, harmonics: &[Vec<f64>], times: &[f64], weights: &[f64]) -> Option<Fm> {
    let count = harmonics.first()?.len();
    let indices: Vec<f64> = (0..=(MOST_INDEX / 0.1) as usize).map(|i| i as f64 * 0.1).collect();
    let total: f64 = weights.iter().sum::<f64>().max(1e-12);
    let mut best: Option<(f64, i64, Vec<f64>)> = None;
    for m in 1..=6i64 {
        let shapes: Vec<Vec<f64>> = indices.iter().map(|&i| fm_spectrum(bessel, 1, m, i, count)).collect();
        let mut error = 0.0;
        let mut chosen = Vec::with_capacity(harmonics.len());
        for (frame, h) in harmonics.iter().enumerate() {
            let (e, i) = shapes
                .iter()
                .enumerate()
                .map(|(k, s)| (shape_apart(h, s).0, indices[k]))
                .fold((f64::INFINITY, 0.0), |a, b| if b.0 < a.0 { b } else { a });
            error += weights[frame] * e;
            chosen.push(i);
        }
        if best.as_ref().is_none_or(|b| error < b.0) {
            best = Some((error, m, chosen));
        }
    }
    let (error, m, chosen) = best?;
    let (index, sweep, index_decay) = falling(&chosen, times, weights);
    // What the first stack leaves, summed over the sound: the harmonic it lacks most.
    let mut lack = vec![0.0; count];
    let mut first = 0.0;
    for (frame, h) in harmonics.iter().enumerate() {
        let i = index + sweep * 10f64.powf(-3.0 * times[frame] / index_decay);
        let made = fm_spectrum(bessel, 1, m, i.min(MOST_INDEX), count);
        let (_, gain) = shape_apart(h, &made);
        for k in 0..count {
            let (t, y) = (h[k], gain * made[k]);
            lack[k] += weights[frame] * (t * t - y * y).max(0.0);
            first += weights[frame] * y * y;
        }
    }
    let (most, &most_lack) = lack.iter().enumerate().skip(1).max_by(|a, b| a.1.total_cmp(b.1)).unwrap_or((1, &0.0));
    let level_3 = (most_lack / first.max(1e-30)).sqrt().min(1.0);
    Some(Fm {
        ratio: m as f64,
        index,
        sweep,
        index_decay,
        carrier: (most + 1) as f64,
        ratio_4: 1.0,
        index_4: 0.3,
        level_3: if level_3 > 0.1 { level_3 } else { 0.0 },
        apart: (error / total).sqrt(),
    })
}

/// The basic waves, as the analog engine names them, and their harmonics' amplitudes.
pub fn wave(shape: &str, k: usize) -> f64 {
    let k = k as f64;
    match shape {
        "saw" => 1.0 / k,
        "square" => {
            if k as usize % 2 == 1 {
                1.0 / k
            } else {
                0.0
            }
        }
        "triangle" => {
            if k as usize % 2 == 1 {
                1.0 / (k * k)
            } else {
                0.0
            }
        }
        _ => {
            if k == 1.0 {
                1.0
            } else {
                0.0
            }
        }
    }
}

/// A low pass of two poles at `cutoff` with `q`, at `f`: its gain.
pub fn low_pass(f: f64, cutoff: f64, q: f64) -> f64 {
    let r = f / cutoff.max(1.0);
    1.0 / ((1.0 - r * r).powi(2) + (r / q).powi(2)).sqrt()
}

/// An analog design: the wave, and the cutoff through time as a base and an opening falling 60
/// dB in the filter's decay, both in hertz.
#[derive(Clone, Copy, Debug)]
pub struct Analog {
    pub shape: &'static str,
    pub cutoff: f64,
    pub opening: f64,
    pub filter_decay: f64,
    pub q: f64,
    #[allow(dead_code)]
    pub apart: f64,
}

/// The analog design nearest a harmonic sound's harmonics of `f0` through time.
pub fn design_analog(harmonics: &[Vec<f64>], times: &[f64], weights: &[f64], f0: f64) -> Option<Analog> {
    let count = harmonics.first()?.len();
    let cutoffs: Vec<f64> = (0..64).map(|i| f0 * 0.5 * 1.12f64.powi(i)).filter(|&c| c < 20_000.0).collect();
    let total: f64 = weights.iter().sum::<f64>().max(1e-12);
    let mut best: Option<(f64, &'static str, f64, Vec<f64>)> = None;
    for shape in ["saw", "square", "triangle", "sine"] {
        for q in [0.7, 1.4, 3.0] {
            let shapes: Vec<Vec<f64>> = cutoffs
                .iter()
                .map(|&c| (1..=count).map(|k| wave(shape, k) * low_pass(k as f64 * f0, c, q)).collect())
                .collect();
            let mut error = 0.0;
            let mut chosen = Vec::with_capacity(harmonics.len());
            for (frame, h) in harmonics.iter().enumerate() {
                let (e, c) = shapes
                    .iter()
                    .enumerate()
                    .map(|(i, s)| (shape_apart(h, s).0, cutoffs[i]))
                    .fold((f64::INFINITY, 0.0), |a, b| if b.0 < a.0 { b } else { a });
                error += weights[frame] * e;
                chosen.push(c);
            }
            if best.as_ref().is_none_or(|b| error < b.0) {
                best = Some((error, shape, q, chosen));
            }
        }
    }
    let (error, shape, q, chosen) = best?;
    let (cutoff, opening, filter_decay) = falling(&chosen, times, weights);
    Some(Analog { shape, cutoff: cutoff.max(0.5 * f0), opening, filter_decay, q, apart: (error / total).sqrt() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn an_fm_tone_is_designed_back_to_its_ratio_and_index() {
        // A carrier at 200 Hz modulated at twice that, its index falling from 4 to 1.
        let rate = 44_100.0;
        let f0 = 200.0;
        let x: Vec<f64> = (0..(rate as usize))
            .map(|n| {
                let t = n as f64 / rate;
                let index = 1.0 + 3.0 * 10f64.powf(-3.0 * t / 0.5);
                0.5 * (TAU * f0 * t + index * (TAU * 2.0 * f0 * t).sin()).sin()
            })
            .collect();
        let (hop, frames) = (0.01, 90);
        let measured = harmonics(&x, rate, f0, hop, frames);
        let times: Vec<f64> = (0..frames).map(|j| j as f64 * hop).collect();
        let weights = vec![1.0; frames];
        let d = design_fm(&Bessel::new(), &measured, &times, &weights).unwrap();
        assert_eq!(d.ratio, 2.0, "{d:?}");
        assert!((d.index - 1.0).abs() < 0.35, "{d:?}");
        assert!((d.index + d.sweep - 4.0).abs() < 0.8, "{d:?}");
        assert!(d.index_decay > 0.25 && d.index_decay < 1.0, "{d:?}");
    }

    #[test]
    fn a_saw_through_a_low_pass_is_designed_back_to_its_wave_and_cutoff() {
        // A saw at 110 Hz, its harmonics through a low pass at 1 kHz, Q 0.7, held.
        let f0 = 110.0;
        let frames = 40;
        let shape: Vec<f64> = (1..=COUNT).map(|k| wave("saw", k) * low_pass(k as f64 * f0, 1000.0, 0.7)).collect();
        let measured = vec![shape; frames];
        let times: Vec<f64> = (0..frames).map(|j| j as f64 * 0.01).collect();
        let d = design_analog(&measured, &times, &vec![1.0; frames], f0).unwrap();
        assert_eq!(d.shape, "saw", "{d:?}");
        assert!((d.cutoff + d.opening * 0.5 - 1000.0).abs() < 150.0, "{d:?}");
    }
}

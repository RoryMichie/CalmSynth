//! A recording's pitch through time, for a voice or anything else whose pitch moves: YIN (de
//! Cheveigné and Kawahara, 2002) every [`HOP`] seconds over the whole recording at once, its
//! octave mistakes undone by the path through every moment's likely periods that moves least
//! (Viterbi), and each harmonic then followed along that pitch.
//!
//! Each moment looks at `W` samples about it, `W` the longest period searched or 20 ms, whichever
//! is longer:
//!
//! ```text
//! d(tau)  = sum over j < W of (x[j] - x[j + tau])^2
//! d'(tau) = d(tau) * tau / sum over k = 1 .. tau of d(k)
//! ```
//!
//! the cross term of d worked out by a transform. Every dip of d' between the highest and lowest
//! period is a likely period, placed between samples by a parabola. The path costs each moment's
//! d' at the period chosen, a tenth for every octave below the moment's shortest likely period,
//! and 1.5 for every octave it moves from one moment to the next; or, for a moment taken as
//! unvoiced, 0.4, and 0.15 to go into or out of one. A moment more than 45 dB below the loudest
//! is unvoiced.
//!
//! How voiced a moment is: (0.45 - d') / 0.25 at its period, from 0 to 1, a mean of it and its
//! neighbours. An unvoiced moment's pitch is the line in octaves between the voiced ones either
//! side of it, or the nearest one's.

use std::f64::consts::TAU;

use super::fft;

/// Seconds between the moments the pitch is found at.
pub const HOP: f64 = 0.005;
/// The lowest and highest pitch looked for, in hertz.
const LOWEST: f64 = 50.0;
const HIGHEST: f64 = 1100.0;
/// The most likely periods a moment keeps.
const LIKELY: usize = 8;
const UNVOICED: f64 = 0.4;
const VOICING: f64 = 0.15;
const LEAP: f64 = 1.5;
const LOWER: f64 = 0.1;

/// A recording's pitch every [`HOP`] seconds, and how voiced it is then, from 0 to 1; and how
/// loud it is then, as the power of its samples.
#[derive(Clone, Debug)]
pub struct Track {
    pub hertz: Vec<f64>,
    pub voiced: Vec<f64>,
    pub power: Vec<f64>,
}

impl Track {
    /// The pitch at every sample of a recording `length` long, in a line in octaves between
    /// moments.
    pub fn per_sample(&self, rate: f64, length: usize) -> Vec<f64> {
        let hop = HOP * rate;
        let logs: Vec<f64> = self.hertz.iter().map(|h| h.log2()).collect();
        (0..length)
            .map(|n| {
                let along = n as f64 / hop;
                let below = (along.floor() as usize).min(logs.len() - 1);
                let above = (below + 1).min(logs.len() - 1);
                let share = (along - below as f64).clamp(0.0, 1.0);
                (logs[below] + (logs[above] - logs[below]) * share).exp2()
            })
            .collect()
    }

    /// How voiced it is at `seconds`, in a line between moments.
    pub fn voiced_at(&self, seconds: f64) -> f64 {
        let along = seconds / HOP;
        let below = (along.floor().max(0.0) as usize).min(self.voiced.len() - 1);
        let above = (below + 1).min(self.voiced.len() - 1);
        let share = (along - below as f64).clamp(0.0, 1.0);
        self.voiced[below] + (self.voiced[above] - self.voiced[below]) * share
    }

    /// The pitch at `seconds`, in a line in octaves between moments.
    pub fn hertz_at(&self, seconds: f64) -> f64 {
        let along = seconds / HOP;
        let below = (along.floor().max(0.0) as usize).min(self.hertz.len() - 1);
        let above = (below + 1).min(self.hertz.len() - 1);
        let share = (along - below as f64).clamp(0.0, 1.0);
        (self.hertz[below].log2() + (self.hertz[above].log2() - self.hertz[below].log2()) * share).exp2()
    }

    /// The share of its power that is voiced.
    pub fn voiced_share(&self) -> f64 {
        let total: f64 = self.power.iter().sum();
        if total <= 0.0 {
            return 0.0;
        }
        self.power.iter().zip(&self.voiced).map(|(p, v)| p * v).sum::<f64>() / total
    }

    /// The pitch at the given share of the voiced moments, weighed by their power, from 0 for
    /// the lowest to 1 for the highest.
    pub fn quantile(&self, share: f64) -> f64 {
        let mut points: Vec<(f64, f64)> = self
            .hertz
            .iter()
            .zip(&self.voiced)
            .zip(&self.power)
            .filter(|((_, v), _)| **v > 0.5)
            .map(|((h, v), p)| (*h, v * p))
            .collect();
        if points.is_empty() {
            return self.hertz.first().copied().unwrap_or(440.0);
        }
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        let total: f64 = points.iter().map(|p| p.1).sum();
        let mut sum = 0.0;
        for &(h, w) in &points {
            sum += w;
            if sum >= share * total {
                return h;
            }
        }
        points[points.len() - 1].0
    }

    /// How far the voiced pitch moves, in octaves: between a tenth and nine tenths of it, by
    /// power.
    pub fn spread(&self) -> f64 {
        (self.quantile(0.9) / self.quantile(0.1)).log2()
    }
}

/// The pitch of `x` through time.
pub fn track(x: &[f64], rate: f64) -> Track {
    let longest = (rate / LOWEST).ceil() as usize;
    let shortest = ((rate / HIGHEST).floor() as usize).max(2);
    let window = longest.max((0.02 * rate) as usize);
    let hop = HOP * rate;
    let moments = ((x.len() as f64 / hop).ceil() as usize).max(1);
    let size = (2 * window + longest).next_power_of_two();
    // The squares' running sums, for each window's power.
    let mut squares = vec![0.0; x.len() + 1];
    for (k, v) in x.iter().enumerate() {
        squares[k + 1] = squares[k] + v * v;
    }
    let sample = |k: isize| if k < 0 || k as usize >= x.len() { 0.0 } else { x[k as usize] };
    let power_of = |from: isize, length: usize| {
        let a = from.clamp(0, x.len() as isize) as usize;
        let b = (from + length as isize).clamp(0, x.len() as isize) as usize;
        squares[b] - squares[a]
    };
    // Each moment's likely periods, as (hertz, d'), and its power.
    let found: Vec<(Vec<(f64, f64)>, f64)> = crate::fit::in_parallel(moments, |m| {
        let centre = (m as f64 * hop) as isize;
        let from = centre - ((window + longest) / 2) as isize;
        let mut are = vec![0.0; size];
        let mut aim = vec![0.0; size];
        let mut bre = vec![0.0; size];
        let mut bim = vec![0.0; size];
        for j in 0..window {
            are[j] = sample(from + j as isize);
        }
        for j in 0..window + longest {
            bre[j] = sample(from + j as isize);
        }
        fft(&mut are, &mut aim);
        fft(&mut bre, &mut bim);
        // conj(A) B, then the inverse by the conjugate's transform.
        let mut cre = vec![0.0; size];
        let mut cim = vec![0.0; size];
        for k in 0..size {
            cre[k] = are[k] * bre[k] + aim[k] * bim[k];
            cim[k] = -(are[k] * bim[k] - aim[k] * bre[k]);
        }
        fft(&mut cre, &mut cim);
        let cross = |tau: usize| cre[tau] / size as f64;
        let first = power_of(from, window);
        let mut d = vec![0.0; longest + 2];
        for (tau, v) in d.iter_mut().enumerate() {
            *v = (first + power_of(from + tau as isize, window) - 2.0 * cross(tau)).max(0.0);
        }
        let mut normal = vec![1.0; d.len()];
        let mut sum = 0.0;
        for tau in 1..d.len() {
            sum += d[tau];
            normal[tau] = if sum > 0.0 { d[tau] * tau as f64 / sum } else { 1.0 };
        }
        let mut likely: Vec<(f64, f64)> = Vec::new();
        for tau in shortest.max(1)..longest {
            if normal[tau] < normal[tau - 1] && normal[tau] <= normal[tau + 1] {
                let (a, b, c) = (normal[tau - 1], normal[tau], normal[tau + 1]);
                let bend = a - 2.0 * b + c;
                let off = if bend > 0.0 { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) } else { 0.0 };
                let value = b - 0.25 * (a - c) * off;
                likely.push((rate / (tau as f64 + off), value.max(0.0)));
            }
        }
        likely.sort_by(|a, b| a.1.total_cmp(&b.1));
        likely.truncate(LIKELY);
        (likely, first / window as f64)
    });
    let loudest = found.iter().map(|f| f.1).fold(0.0, f64::max);
    let quiet = loudest * 10f64.powf(-4.5);
    // The path: state 0 unvoiced, state i the (i - 1)th likely period.
    let local = |m: usize, state: usize| -> f64 {
        let (likely, power) = &found[m];
        if state == 0 {
            return UNVOICED;
        }
        let (hertz, value) = likely[state - 1];
        let top = likely.iter().map(|l| l.0).fold(0.0, f64::max);
        value + LOWER * (top / hertz).log2() + if *power < quiet { 1.0 } else { 0.0 }
    };
    let mut costs: Vec<Vec<f64>> = Vec::with_capacity(moments);
    let mut from: Vec<Vec<usize>> = Vec::with_capacity(moments);
    for m in 0..moments {
        let states = found[m].0.len() + 1;
        let mut here = vec![0.0; states];
        let mut back = vec![0; states];
        for s in 0..states {
            let own = local(m, s);
            if m == 0 {
                here[s] = own;
                continue;
            }
            let (mut best, mut at) = (f64::INFINITY, 0);
            for (p, &before) in costs[m - 1].iter().enumerate() {
                let step = match (p, s) {
                    (0, 0) => 0.0,
                    (0, _) | (_, 0) => VOICING,
                    (p, s) => LEAP * (found[m - 1].0[p - 1].0 / found[m].0[s - 1].0).log2().abs(),
                };
                if before + step < best {
                    best = before + step;
                    at = p;
                }
            }
            here[s] = best + own;
            back[s] = at;
        }
        costs.push(here);
        from.push(back);
    }
    let mut path = vec![0; moments];
    let last = &costs[moments - 1];
    path[moments - 1] = (0..last.len()).min_by(|&a, &b| last[a].total_cmp(&last[b])).unwrap_or(0);
    for m in (1..moments).rev() {
        path[m - 1] = from[m][path[m]];
    }
    let mut hertz = vec![0.0; moments];
    let mut voiced = vec![0.0; moments];
    for m in 0..moments {
        if path[m] > 0 {
            let (h, value) = found[m].0[path[m] - 1];
            hertz[m] = h;
            voiced[m] = ((0.45 - value) / 0.25).clamp(0.0, 1.0);
        }
    }
    // A mean of each and its neighbours, only where there was a pitch at all.
    let smoothed: Vec<f64> = (0..moments)
        .map(|m| {
            if path[m] == 0 {
                return 0.0;
            }
            let (a, b) = (m.saturating_sub(1), (m + 1).min(moments - 1));
            (voiced[a] + voiced[m] + voiced[b]) / 3.0
        })
        .collect();
    // Unvoiced moments' pitch, between the voiced either side.
    let known: Vec<usize> = (0..moments).filter(|&m| path[m] > 0).collect();
    if known.is_empty() {
        hertz.iter_mut().for_each(|h| *h = 440.0);
    } else {
        for m in 0..moments {
            if path[m] > 0 {
                continue;
            }
            let after = known.partition_point(|&k| k < m);
            hertz[m] = match (after.checked_sub(1).map(|i| known[i]), known.get(after)) {
                (Some(a), Some(&b)) => {
                    let share = (m - a) as f64 / (b - a) as f64;
                    (hertz[a].log2() + (hertz[b].log2() - hertz[a].log2()) * share).exp2()
                }
                (Some(a), None) => hertz[a],
                (None, Some(&b)) => hertz[b],
                (None, None) => 440.0,
            };
        }
    }
    let power = found.iter().map(|f| f.1).collect();
    Track { hertz, voiced: smoothed, power }
}

/// Harmonic `k` of a pitch that moves, `cycles` the pitch's own cycles from the first sample at
/// every sample: what of `x` is about k times it, turned down by it and averaged three times over
/// `width` samples, every [`super::HOP_SECONDS`]; twice its magnitude, and its phase in cycles
/// unwrapped, as a sine's, sin(tau (k cycles + phase)).
pub fn harmonic(x: &[f64], cycles: &[f64], k: usize, width: usize, rate: f64) -> (Vec<f64>, Vec<f64>) {
    let n = x.len().min(cycles.len());
    let mut re = vec![0.0; n];
    let mut im = vec![0.0; n];
    for j in 0..n {
        let turned = (k as f64 * cycles[j]).fract();
        let (s, c) = (-TAU * turned).sin_cos();
        re[j] = x[j] * c;
        im[j] = x[j] * s;
    }
    let width = width.max(2).min(n.max(2));
    for _ in 0..3 {
        super::boxed(&mut re, width);
        super::boxed(&mut im, width);
    }
    let hop = ((super::HOP_SECONDS * rate) as usize).max(1);
    let levels = (0..n).step_by(hop).map(|j| 2.0 * (re[j] * re[j] + im[j] * im[j]).sqrt()).collect();
    let mut phases: Vec<f64> = Vec::with_capacity(n / hop + 1);
    for j in (0..n).step_by(hop) {
        let mut phase = im[j].atan2(re[j]) / TAU + 0.25;
        if let Some(&before) = phases.last() {
            phase += (before - phase + 0.5f64).floor();
        }
        phases.push(phase);
    }
    (levels, phases)
}

/// The pitch's cycles from the first sample at every sample, from its hertz at every sample.
pub fn cycles_of(hertz: &[f64], rate: f64) -> Vec<f64> {
    let mut sum = 0.0;
    hertz
        .iter()
        .map(|h| {
            let at = sum;
            sum += h / rate;
            at
        })
        .collect()
}

//! Electra X's filters, as measured (docs/electra.md, section 5.3): each type a few sections of
//! one kind, fitted to Electra's response to white noise across its cutoff and resonance.
//!
//! Every type is one of a handful of shapes, its sections at the cutoff times `kw`:
//!
//! * one state-variable section: low, band, or high pass of resonance `q1` (LP, BP, HP 12 dB);
//! * that and a one-pole at `kw2` times it, low or high pass (18 dB; the band pass's one-pole is a
//!   low pass);
//! * two sections, the second at `kw2` times the first, of `q1` and `q2` (24 dB, and Tone2's low
//!   pass, whose first section is all but fixed);
//! * two alike of `q1` (the digital low pass);
//! * the sound less a low pass of `q1` (the digital high pass);
//! * four one-poles in a loop of feedback `fb` (the ladder and the Butterworth).
//!
//! Each is scaled by `g`, which for most falls as the resonance rises, as Electra's do: 1 - r / 2
//! for the analog types, and by [`super::filter_levels`]'s correction, which brings each type's level
//! on noise to Electra's. The six numbers come from [`super::filter_tables`] by the cutoff control
//! and the resonance, each 0 to 1, between the points measured.
//!
//! The sections are Zavalishin's topology-preserving ones, so a moving cutoff stays stable.

use super::filter_levels::{LEVELS, LEVEL_CUTS, LEVEL_RESOS};
use super::filter_tables::{CUTS, RESOS, TABLES};

/// The most a ladder's feedback is let be.
const LADDER_MOST: f32 = 3.9;

/// What a type is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Single(Pass),
    WithOnePole(Pass),
    Pair(Pass),
    DoubleLow,
    LessLow,
    Ladder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    Low,
    Band,
    High,
}

/// The types ported, with Electra's index for each (FilType = index / 128) and its name.
pub const TYPES: &[(usize, &str, Shape)] = &[
    (2, "LP 12dB", Shape::Single(Pass::Low)),
    (3, "LP 18dB", Shape::WithOnePole(Pass::Low)),
    (4, "LP 24dB", Shape::Pair(Pass::Low)),
    (5, "LP Digital", Shape::DoubleLow),
    (7, "HP 12dB", Shape::Single(Pass::High)),
    (8, "HP 18dB", Shape::WithOnePole(Pass::High)),
    (9, "HP 24dB", Shape::Pair(Pass::High)),
    (10, "HP Digital", Shape::LessLow),
    (12, "BP 12dB", Shape::Single(Pass::Band)),
    (13, "BP 18dB", Shape::WithOnePole(Pass::Band)),
    (14, "BP 24dB", Shape::Pair(Pass::Band)),
    (15, "BP Digital", Shape::Pair(Pass::Band)),
    (30, "LP Ladder", Shape::Ladder),
    (50, "LP Butterworth", Shape::Ladder),
    (51, "LP Tone2", Shape::Pair(Pass::Low)),
];

/// The place in [`TYPES`] of Electra's type `index`, where it is ported.
pub fn ported(index: usize) -> Option<usize> {
    TYPES.iter().position(|&(i, _, _)| i == index)
}

/// A type's numbers at a cutoff control and resonance.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Numbers {
    pub kw: f32,
    pub q1: f32,
    pub q2: f32,
    pub kw2: f32,
    pub g: f32,
    pub fb: f32,
    /// The level correction, a gain on the output.
    pub level: f32,
}

/// Where `x` falls among `points`: the one below and the share of the way to the next.
fn place(points: &[f32], x: f32) -> (usize, f32) {
    let last = points.len() - 1;
    if x <= points[0] {
        return (0, 0.0);
    }
    if x >= points[last] {
        return (last - 1, 1.0);
    }
    let k = points.partition_point(|&p| p <= x).clamp(1, last) - 1;
    (k, (x - points[k]) / (points[k + 1] - points[k]))
}

/// A point's numbers with a pair's more resonant section first. Two sections in a row sound the
/// same in either order, and the fits put the resonant one first at some points and second at
/// others, so between two such points the sections' numbers, mixed as they stood, made a filter
/// neither point is, up to 10 dB off Electra; put in order, they mix smoothly.
fn canonical(x: [f32; 6], pair: bool) -> [f32; 6] {
    let [kw, q1, q2, kw2, g, fb] = x;
    if pair && q2 > q1 && kw2 > 0.0 { [kw * kw2, q2, q1, 1.0 / kw2, g, fb] } else { x }
}

/// Type `t`'s (its place in [`TYPES`]) numbers at cutoff control `cut` and resonance `reso`, each
/// 0 to 1, between the points measured; the resonances, which change fast near the top, between
/// their logarithms.
pub fn numbers(t: usize, cut: f32, reso: f32) -> Numbers {
    let table = &TABLES[t];
    let (ci, cs) = place(&CUTS, cut);
    let (ri, rs) = place(&RESOS, reso);
    let pair = matches!(TYPES[t].2, Shape::Pair(_));
    let at = |field: usize, log: bool| {
        let v = |c: usize, r: usize| {
            let x = canonical(table[c][r], pair)[field];
            if log { libm::logf(x.max(1e-4)) } else { x }
        };
        let low = v(ci, ri) + (v(ci, ri + 1) - v(ci, ri)) * rs;
        let high = v(ci + 1, ri) + (v(ci + 1, ri + 1) - v(ci + 1, ri)) * rs;
        let x = low + (high - low) * cs;
        if log { libm::expf(x) } else { x }
    };
    let level = {
        let (ci, cs) = place(&LEVEL_CUTS, cut);
        let (ri, rs) = place(&LEVEL_RESOS, reso);
        let l = &LEVELS[t];
        let low = l[ci][ri] + (l[ci][ri + 1] - l[ci][ri]) * rs;
        let high = l[ci + 1][ri] + (l[ci + 1][ri + 1] - l[ci + 1][ri]) * rs;
        libm::powf(10.0, (low + (high - low) * cs) / 20.0)
    };
    Numbers {
        kw: at(0, false),
        q1: at(1, true),
        q2: at(2, true),
        kw2: at(3, false),
        g: at(4, false),
        fb: at(5, false),
        level,
    }
}

/// A state-variable section.
#[derive(Clone, Copy, Debug, Default)]
struct Svf {
    s1: f32,
    s2: f32,
}

impl Svf {
    /// Low, band, and high pass of `x`, by the warped gain `g` and damping `r` (1 / q).
    #[inline]
    fn run(&mut self, x: f32, g: f32, r: f32) -> (f32, f32, f32) {
        let hp = (x - (r + g) * self.s1 - self.s2) / (1.0 + g * (r + g));
        let v1 = g * hp;
        let bp = v1 + self.s1;
        self.s1 = bp + v1;
        let v2 = g * bp;
        let lp = v2 + self.s2;
        self.s2 = lp + v2;
        (lp, bp, hp)
    }
}

/// One voice's filter.
#[derive(Clone, Debug)]
pub struct ElectraFilter {
    rate: f32,
    a: Svf,
    b: Svf,
    pole: f32,
    ladder: [f32; 4],
}

impl ElectraFilter {
    pub fn new(rate: f64) -> Self {
        Self { rate: rate as f32, a: Svf::default(), b: Svf::default(), pole: 0.0, ladder: [0.0; 4] }
    }

    pub fn reset(&mut self) {
        *self = Self::new(f64::from(self.rate));
    }

    /// The warped gain of a section at `hertz`, kept below Nyquist.
    #[inline]
    fn warp(&self, hertz: f32) -> f32 {
        let f = (hertz / self.rate).clamp(1e-6, 0.49);
        libm::tanf(core::f32::consts::PI * f)
    }

    /// The next sample of type `t` (its place in [`TYPES`]) at `hertz`, the cutoff Electra shows,
    /// by `n`, the type's numbers there.
    pub fn next(&mut self, t: usize, x: f32, hertz: f32, n: &Numbers) -> f32 {
        let pick = |pass: Pass, (lp, bp, hp): (f32, f32, f32)| match pass {
            Pass::Low => lp,
            Pass::Band => bp,
            Pass::High => hp,
        };
        let g1 = self.warp(hertz * n.kw);
        let y = match TYPES[t].2 {
            Shape::Single(pass) => pick(pass, self.a.run(n.g * x, g1, 1.0 / n.q1)),
            Shape::WithOnePole(pass) => {
                let first = pick(pass, self.a.run(n.g * x, g1, 1.0 / n.q1));
                let g2 = self.warp(hertz * n.kw * n.kw2);
                let gg = g2 / (1.0 + g2);
                let v = (first - self.pole) * gg;
                let lp = v + self.pole;
                self.pole = lp + v;
                if pass == Pass::High { first - lp } else { lp }
            }
            Shape::Pair(pass) => {
                let first = pick(pass, self.a.run(n.g * x, g1, 1.0 / n.q1));
                let g2 = self.warp(hertz * n.kw * n.kw2);
                pick(pass, self.b.run(first, g2, 1.0 / n.q2))
            }
            Shape::DoubleLow => {
                let first = self.a.run(n.g * x, g1, 1.0 / n.q1).0;
                self.b.run(first, g1, 1.0 / n.q1).0
            }
            Shape::LessLow => x - self.a.run(n.g * x, g1, 1.0 / n.q1).0,
            Shape::Ladder => {
                let gg = g1 / (1.0 + g1);
                let s: [f32; 4] = core::array::from_fn(|i| self.ladder[i] / (1.0 + g1));
                let sum = gg * gg * gg * s[0] + gg * gg * s[1] + gg * s[2] + s[3];
                let g4 = gg * gg * gg * gg;
                // Below 4, where a ladder rings on forever: Electra's does not run away, and the
                // fits reach 4.05 at full resonance.
                let fb = n.fb.min(LADDER_MOST);
                let y4 = (g4 * n.g * x + sum) / (1.0 + fb * g4);
                let mut u = n.g * x - fb * y4;
                for stage in &mut self.ladder {
                    let v = (u - *stage) * gg;
                    let lp = v + *stage;
                    *stage = lp + v;
                    u = lp;
                }
                u
            }
        };
        if y.is_finite() {
            y * n.level
        } else {
            self.reset();
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The filter's gain in dB at `hertz`, by a sine through it.
    fn gain(t: usize, cut: f32, reso: f32, hertz: f32) -> f32 {
        let rate = 48_000.0;
        let mut f = ElectraFilter::new(rate);
        let n = numbers(t, cut, reso);
        let fc = 50.0 * libm::powf(400.0, cut);
        let w = core::f32::consts::TAU * hertz / rate as f32;
        let (mut a, mut b) = (0.0f64, 0.0f64);
        for i in 0..96_000 {
            let x = libm::sinf(w * (i % 1_000_000) as f32);
            let y = f.next(t, x, fc, &n);
            if i >= 48_000 {
                a += f64::from(x * x);
                b += f64::from(y * y);
            }
        }
        (10.0 * (b / a).log10()) as f32
    }

    #[test]
    fn each_type_is_as_electra_measured_at_1_khz_of_cutoff() {
        // From Electra at cutoff 0.5 (1 kHz): a saw's harmonics against the bypassed saw's.
        let lp12 = ported(2).unwrap();
        assert!((gain(lp12, 0.5, 0.0, 131.0) - 0.0).abs() < 0.5);
        assert!((gain(lp12, 0.5, 0.0, 3990.0) + 23.4).abs() < 1.5);
        assert!((gain(lp12, 0.5, 0.5, 131.0) + 2.4).abs() < 0.5);
        let lp24 = ported(4).unwrap();
        assert!((gain(lp24, 0.5, 0.0, 2028.0) + 22.3).abs() < 1.5);
        let hpd = ported(10).unwrap();
        assert!((gain(hpd, 0.5, 0.0, 131.0) + 10.1).abs() < 1.5);
        let ladder = ported(30).unwrap();
        assert!((gain(ladder, 0.5, 0.5, 131.0) + 3.1).abs() < 0.7);
    }

    #[test]
    fn full_resonance_and_extremes_stay_finite() {
        for t in 0..TYPES.len() {
            let mut f = ElectraFilter::new(48_000.0);
            for &(cut, reso) in &[(0.0, 1.0), (1.0, 1.0), (0.5, 1.0), (1.0, 0.0)] {
                let n = numbers(t, cut, reso);
                for i in 0..20_000 {
                    let x = if i % 100 < 50 { 1.0 } else { -1.0 };
                    let y = f.next(t, x, 50.0 * libm::powf(400.0, cut), &n);
                    assert!(y.is_finite() && y.abs() < 1e4, "{} {cut} {reso}: {y}", TYPES[t].1);
                }
            }
        }
    }
}

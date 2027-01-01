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
use super::filter_rings::{RINGS, RING_CUTS, RING_RESOS, SILENT};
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
    /// The self-oscillation's peak, in the output's units, and its pitch as a share of the
    /// cutoff.
    pub ring: f32,
    pub ring_pitch: f32,
}

/// Electra's output in dB for a ring of peak 1 at the filter's output.
pub const RING_OUTPUT: f32 = -1.3;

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
    // Measured: Electra's resonance above 0.625, on a tone, is a lift over the fits' on noise,
    // which the noise's own level held down.
    let lift = 1.0 + sat(t).1 * ((reso - 0.625) / 0.125).clamp(0.0, 1.0);
    let level = {
        let (ci, cs) = place(&LEVEL_CUTS, cut);
        let (ri, rs) = place(&LEVEL_RESOS, reso);
        let l = &LEVELS[t];
        let low = l[ci][ri] + (l[ci][ri + 1] - l[ci][ri]) * rs;
        let high = l[ci + 1][ri] + (l[ci + 1][ri + 1] - l[ci + 1][ri]) * rs;
        libm::powf(10.0, (low + (high - low) * cs) / 20.0)
    };
    let (ring, ring_pitch) = {
        let (ci, cs) = place(&RING_CUTS, cut);
        let (ri, rs) = place(&RING_RESOS, reso);
        let l = &RINGS[t];
        // Between peaks, so a ring fades in from silence where it starts.
        let peak = |(db, _): (f32, f32)| if db <= SILENT { 0.0 } else { libm::powf(10.0, (db - RING_OUTPUT) / 20.0) };
        let mix = |f: &dyn Fn((f32, f32)) -> f32| {
            let low = f(l[ci][ri]) + (f(l[ci][ri + 1]) - f(l[ci][ri])) * rs;
            let high = f(l[ci + 1][ri]) + (f(l[ci + 1][ri + 1]) - f(l[ci + 1][ri])) * rs;
            low + (high - low) * cs
        };
        (core::f32::consts::SQRT_2 * mix(&peak), mix(&|(_, p): (f32, f32)| p))
    };
    Numbers {
        ring,
        ring_pitch,
        kw: at(0, false),
        q1: at(1, true) * lift,
        q2: at(2, true),
        kw2: at(3, false),
        g: at(4, false),
        fb: at(5, false) * if TYPES[t].2 == Shape::Ladder { lift } else { 1.0 },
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

/// Each type's resonance limit, as in [`TYPES`]: how much the resonant section's damping grows
/// with its band's level, followed over [`FOLLOW`] seconds, and the lift of its resonance over
/// the fits' from 0.625 to 0.75 and up. Measured on a tone at the cutoff, 30 dB of levels at
/// resonances 0.5 to 1 (work/electra sat3.py): Electra's peak grows by a few dB where a linear
/// filter's grows by 30; the digital types and the ladder are linear. The limits were refitted
/// with the rings' giving way ([`DUCKS`]) to a saw and to noise together: a saw, whose harmonics
/// fill the resonance, quiets Electra's ring and squeezes its peak harder than noise does, and
/// each type takes the place between the noise's fit and the saw's that misses both least
/// (work/electra blendfit.py).
const SATURATION: [(f32, f32); 15] = [
    (1.682, 1.5), // LP 12dB
    (0.707, 6.0), // LP 18dB
    (0.250, 3.0), // LP 24dB
    (0.000, 0.0), // LP Digital
    (4.757, 6.0), // HP 12dB
    (2.000, 6.0), // HP 18dB
    (0.707, 6.0), // HP 24dB
    (0.000, 0.0), // HP Digital
    (2.828, 6.0), // BP 12dB
    (1.414, 6.0), // BP 18dB
    (0.566, 6.0), // BP 24dB
    (0.000, 0.0), // BP Digital
    (0.000, 0.0), // LP Ladder
    (4.000, 0.0), // LP Butterworth
    (0.150, 6.0), // LP Tone2
];

/// How far each type's ring gives way to its band's level, as in [`TYPES`]: the ring times
/// r / (r + d env), r its level and env the band followed (fitted with the limits above to a saw
/// through each at cutoffs 0.3 to 0.7, resonances 0.8 and 1, and two levels, and to noise;
/// work/electra duckfit.py, satfit2.py, blendfit.py).
const DUCKS: [f32; 15] = [25.0, 7.5, 100.0, 0.0, 75.0, 30.0, 75.0, 0.0, 50.0, 22.5, 50.0, 0.0, 0.0, 100.0, 15.0];

/// How long the band's steadiness is followed over, in seconds, and the spread over its mean at
/// which it counts as wholly unsteady.
const STEADY: f32 = 0.06;
const UNSTEADY: f32 = 0.3;
/// The band's amplitude smoothed over this, in seconds, before its steadiness is taken.
const SMOOTH: f32 = 0.01;

/// The resonance limit's follower, in seconds.
const FOLLOW: f32 = 0.005;

/// Type `t`'s resonance limit.
fn sat(t: usize) -> (f32, f32) {
    SATURATION[t]
}

/// How far each type's ring gives way to the band's level.
fn duck(t: usize) -> f32 {
    DUCKS[t]
}

/// One voice's filter.
#[derive(Clone, Debug)]
pub struct ElectraFilter {
    rate: f32,
    a: Svf,
    b: Svf,
    pole: f32,
    ladder: [f32; 4],
    /// The ring's phase, in turns.
    phase: f32,
    /// The resonant section's band, followed.
    env: f32,
    /// The resonant section's amplitude (band and low pass together, steady for a tone at the
    /// cutoff), followed, and its square, for how steady it is.
    amp: [f32; 3],
}

impl ElectraFilter {
    pub fn new(rate: f64) -> Self {
        Self { rate: rate as f32, a: Svf::default(), b: Svf::default(), pole: 0.0, ladder: [0.0; 4], phase: 0.0, env: 0.0, amp: [0.0; 3] }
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
        let k = sat(t).0;
        let damp = 1.0 / n.q1 + k * self.env;
        let run_a = |a: &mut Svf, x: f32| {
            let out = a.run(x, g1, damp);
            out
        };
        let y = match TYPES[t].2 {
            Shape::Single(pass) => pick(pass, run_a(&mut self.a, n.g * x)),
            Shape::WithOnePole(pass) => {
                let first = pick(pass, run_a(&mut self.a, n.g * x));
                let g2 = self.warp(hertz * n.kw * n.kw2);
                let gg = g2 / (1.0 + g2);
                let v = (first - self.pole) * gg;
                let lp = v + self.pole;
                self.pole = lp + v;
                if pass == Pass::High { first - lp } else { lp }
            }
            Shape::Pair(pass) => {
                let first = pick(pass, run_a(&mut self.a, n.g * x));
                let g2 = self.warp(hertz * n.kw * n.kw2);
                pick(pass, self.b.run(first, g2, 1.0 / n.q2))
            }
            Shape::DoubleLow => {
                let first = run_a(&mut self.a, n.g * x).0;
                self.b.run(first, g1, damp).0
            }
            Shape::LessLow => x - run_a(&mut self.a, n.g * x).0,
            Shape::Ladder => {
                let gg = g1 / (1.0 + g1);
                let s: [f32; 4] = core::array::from_fn(|i| self.ladder[i] / (1.0 + g1));
                let sum = gg * gg * gg * s[0] + gg * gg * s[1] + gg * s[2] + s[3];
                let g4 = gg * gg * gg * gg;
                // Below 4, where a ladder rings on forever: Electra's does not run away, and the
                // fits reach 4.05 at full resonance.
                // Less feedback as the band gets louder, and the passband, which the feedback
                // lowers, kept where it was.
                let most = n.fb.min(LADDER_MOST);
                let fb = most / (1.0 + k * self.env);
                let keep = (1.0 + fb) / (1.0 + most);
                let y4 = (g4 * n.g * x + sum) / (1.0 + fb * g4);
                let mut u = n.g * x - fb * y4;
                for stage in &mut self.ladder {
                    let v = (u - *stage) * gg;
                    let lp = v + *stage;
                    *stage = lp + v;
                    u = lp;
                }
                u * keep
            }
        };
        if k > 0.0 || n.ring > 0.0 {
            let band = if TYPES[t].2 == Shape::Ladder { self.ladder[3] } else { self.a.s1 };
            self.env += (band.abs() - self.env) * (1.0 - libm::expf(-1.0 / (FOLLOW * self.rate)));
        }
        let ring = if n.ring > 0.0 {
            self.phase += (hertz * n.ring_pitch / self.rate).min(0.5);
            self.phase -= libm::floorf(self.phase);
            // The ring gives way to what passes the resonance: Electra's filter rings at its
            // limit, which the sound going through fills.
            // A tone fills it; noise, whose band comes and goes, much less: the giving way goes
            // by how steady the band is, its spread over its mean, which is about a half for
            // noise.
            let duck = duck(t);
            let ring = if duck > 0.0 {
                // Smoothed first, so that a chord's or a saw's harmonics beating in the band, at
                // the note's rate, count as steady, while noise's band wanders more slowly.
                let raw = libm::sqrtf(self.a.s1 * self.a.s1 + self.a.s2 * self.a.s2);
                self.amp[2] += (1.0 - libm::expf(-1.0 / (SMOOTH * self.rate))) * (raw - self.amp[2]);
                let a = self.amp[2];
                let k = 1.0 - libm::expf(-1.0 / (STEADY * self.rate));
                self.amp[0] += k * (a - self.amp[0]);
                self.amp[1] += k * (a * a - self.amp[1]);
                let spread = libm::sqrtf((self.amp[1] - self.amp[0] * self.amp[0]).max(0.0)) / self.amp[0].max(1e-9);
                let steady = (1.0 - spread / UNSTEADY).clamp(0.0, 1.0);
                n.ring * n.ring / (n.ring + steady * duck * self.env)
            } else {
                n.ring
            };
            ring * libm::sinf(core::f32::consts::TAU * self.phase)
        } else {
            0.0
        };
        if y.is_finite() {
            y * n.level + ring
        } else {
            self.reset();
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resonant_filter_rings_on_with_nothing_going_in() {
        // LP 12dB at a cutoff control of 0.45 (739 Hz) and full resonance: Electra's ring is a
        // sine at the cutoff, -24.2 dB at its output.
        let rate = 48_000.0;
        let mut f = ElectraFilter::new(rate);
        let t = ported(2).unwrap();
        let n = numbers(t, 0.45, 1.0);
        let hertz = 50.0 * libm::powf(400.0, 0.45);
        let y: Vec<f32> = (0..48_000).map(|_| f.next(t, 0.0, hertz, &n)).collect();
        let rms = (y.iter().map(|v| v * v).sum::<f32>() / y.len() as f32).sqrt();
        assert!((20.0 * rms.log10() - (-24.2 - RING_OUTPUT)).abs() < 0.3, "{}", 20.0 * rms.log10());
        let crossings = y.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32;
        assert!((crossings - hertz).abs() < hertz * 0.02, "{crossings} {hertz}");
        // Under a resonance of about 0.65 it does not ring.
        let quiet = numbers(t, 0.45, 0.5);
        let mut g = ElectraFilter::new(rate);
        assert!((0..4_800).all(|_| g.next(t, 0.0, hertz, &quiet) == 0.0));
    }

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

    /// The level in dB out of type `t` of a sine of peak `amp` at its cutoff, ring left out.
    fn at_cutoff(t: usize, cut: f32, reso: f32, amp: f32) -> f32 {
        let rate = 48_000.0;
        let mut f = ElectraFilter::new(rate);
        let n = Numbers { ring: 0.0, ..numbers(t, cut, reso) };
        let fc = 50.0 * libm::powf(400.0, cut);
        let w = core::f32::consts::TAU * fc / rate as f32;
        let mut b = 0.0f64;
        for i in 0..48_000 {
            let y = f.next(t, amp * libm::sinf(w * i as f32), fc, &n);
            if i >= 24_000 {
                b += f64::from(y * y);
            }
        }
        (10.0 * (b / 24_000.0).log10()) as f32
    }

    #[test]
    fn a_resonant_peak_grows_less_than_what_goes_in_but_the_ladder_s_does_not() {
        // Electra, a tone at the cutoff 30 dB louder: LP 12dB's peak at resonance 0.75 grows
        // 14 dB; its ladder's 30.
        let lp12 = ported(2).unwrap();
        let grew = at_cutoff(lp12, 0.3, 0.75, 1.0) - at_cutoff(lp12, 0.3, 0.75, 0.0316);
        assert!(grew > 8.0 && grew < 22.0, "{grew}");
        let ladder = ported(30).unwrap();
        let grew = at_cutoff(ladder, 0.3, 0.75, 1.0) - at_cutoff(ladder, 0.3, 0.75, 0.0316);
        assert!((grew - 30.0).abs() < 0.5, "{grew}");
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

//! What Surge XT's filter units share, ported from sst-filters (FilterCoefficientMaker_Impl.h,
//! QuadFilterUnit.h) and sst-basic-blocks (FastMath.h, Clippers.h): the way a filter's
//! coefficients are made once a block and slid across it, the block itself at twice the host's
//! rate, and the rational approximations of sine, cosine, tangent, tanh, and exp that the filters'
//! sounds are made with. The OB-Xd filters (obxd.rs), the warp filters (warp.rs), the tri-pole
//! (tripole.rs), and the Cytomic SVFs (cytomic.rs) are each a [`Unit`]; a [`Runner`] plays one as
//! Surge's scene does.
//!
//! Surge works out a filter's coefficients from its cutoff and resonance once a block, 64 samples
//! at twice the host's rate, and hands them to the unit not as they are but smoothed, so that a
//! step in a control is a slope across the block:
//!
//! ```text
//! the first block:   C = N, dC = 0
//! each block after:  target = 0.8 target + 0.2 N
//!                    dC = (target - C) / 64
//! each sample:       C += dC  (before or after the unit's arithmetic, as each unit has it)
//! ```
//!
//! so C reaches the smoothed target on the block's last sample, and the target itself follows N
//! as a one-pole of 0.2 a block. A [`Runner`] raises its input to twice the rate by the halfband
//! Surge's scene comes down by (crate::oversample), runs the unit there with the block counted
//! from its start, and brings it down, so that it is the same whatever the host's blocks.
//!
//! Where it differs from Surge: Surge's coefficient maker reads the cutoff as a note and turns it
//! into hertz, through the tuning where a tuning is in effect; here the cutoff is hertz, and the
//! tuning is not consulted. Surge's filters run in four voices at once in SSE; here one channel.
//!
//! Tested here: the coefficients slide to the smoothed target by the block's end, and the
//! approximations agree with the functions they stand for where the filters use them.

use crate::oversample::{Factor, Lowerer, Raiser};

use super::BLOCK_OS;

/// How many coefficients a unit has, Surge's n_cm_coeffs.
pub const COEFFICIENTS: usize = 8;

/// How far the target moves towards new coefficients each block, Surge's `smooth`.
const SMOOTH: f32 = 0.2;

/// A unit's coefficients as Surge's FilterCoefficientMaker and QuadFilterUnitState hold them:
/// where they are, how far they move each sample, and where they are going.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coefficients {
    pub c: [f32; COEFFICIENTS],
    dc: [f32; COEFFICIENTS],
    target: [f32; COEFFICIENTS],
    first: bool,
}

impl Default for Coefficients {
    fn default() -> Self {
        Self { c: [0.0; COEFFICIENTS], dc: [0.0; COEFFICIENTS], target: [0.0; COEFFICIENTS], first: true }
    }
}

impl Coefficients {
    /// A block's new coefficients, Surge's `FromDirect`: taken at once the first time, and after
    /// that smoothed and slid towards across the block.
    pub fn from_direct(&mut self, n: [f32; COEFFICIENTS]) {
        if self.first {
            self.c = n;
            self.target = n;
            self.dc = [0.0; COEFFICIENTS];
            self.first = false;
        } else {
            for i in 0..COEFFICIENTS {
                self.target[i] = (1.0 - SMOOTH) * self.target[i] + SMOOTH * n[i];
                self.dc[i] = (self.target[i] - self.c[i]) * (1.0 / BLOCK_OS as f32);
            }
        }
    }

    /// One sample's step along the block.
    #[inline(always)]
    pub fn advance(&mut self) {
        for i in 0..COEFFICIENTS {
            self.c[i] += self.dc[i];
        }
    }
}

/// What a unit's coefficients are made from at a block's start: the cutoff in hertz, the
/// resonance from 0 to 1, and the one more control some units have (Surge's `extra`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    pub hertz: f32,
    pub resonance: f32,
    pub extra: f32,
}

impl Controls {
    /// Each control as it is where it is finite; where not, the cutoff 440 Hz above and 5 Hz
    /// below, and the others 0.
    pub fn finite(self) -> Self {
        let hertz = if self.hertz.is_nan() {
            5.0
        } else if self.hertz.is_infinite() {
            if self.hertz > 0.0 { 1e9 } else { 5.0 }
        } else {
            self.hertz
        };
        let resonance = if self.resonance.is_finite() { self.resonance } else { 0.0 };
        let extra = if self.extra.is_finite() { self.extra } else { 0.0 };
        Self { hertz, resonance, extra }
    }
}

/// One of Surge's filter units: how its coefficients are made, and one sample of it.
pub trait Unit: Copy + Default {
    /// Its type and subtype, fixed while it plays.
    type Setup: Copy;

    /// The coefficients for a block, at `rate`, the rate the unit runs at (twice the host's).
    fn coefficients(setup: &Self::Setup, controls: Controls, rate: f32) -> [f32; COEFFICIENTS];

    /// One sample, the coefficients advanced where the unit advances them.
    fn step(&mut self, setup: &Self::Setup, c: &mut Coefficients, x: f32) -> f32;
}

/// A unit played as Surge's scene plays it: at twice the host's rate, its coefficients made at
/// the start of each block of 64 samples there, counted from its start.
#[derive(Clone, Copy, Debug)]
pub struct Runner<U: Unit> {
    unit: U,
    coefficients: Coefficients,
    raiser: Raiser,
    lowerer: Lowerer,
    /// Where in its block the next sample at twice the rate is.
    at: usize,
    rate: f32,
    /// What it raises and lowers by: twice, or what is left of it where the sound is already at
    /// a higher rate.
    factor: Factor,
}

impl<U: Unit> Runner<U> {
    /// A unit at rest, for a host at `sample_rate`.
    pub fn new(sample_rate: f64) -> Self {
        Self::within(sample_rate, Factor::One)
    }

    /// A unit at rest, for a host at `sample_rate` whose sound comes already raised by `done`:
    /// it raises by what is left of twice (`Factor::beyond`), and runs at the host's rate times
    /// both, so at twice it within a flow at 2x, once a sample, its blocks of 64 counted there.
    pub fn within(sample_rate: f64, done: Factor) -> Self {
        let factor = Factor::Two.beyond(done);
        Self {
            unit: U::default(),
            coefficients: Coefficients::default(),
            raiser: Raiser::default(),
            lowerer: Lowerer::default(),
            at: 0,
            rate: (sample_rate * (factor.times() * done.times()) as f64) as f32,
            factor,
        }
    }

    /// At rest again, as a new voice's unit is.
    pub fn reset(&mut self) {
        *self = Self { rate: self.rate, factor: self.factor, ..Self::new(0.0) };
    }

    /// One sample at the host's rate through the unit; `controls` are taken where a block begins.
    #[inline]
    pub fn next(&mut self, setup: &U::Setup, x: f32, controls: Controls) -> f32 {
        let mut high = [0.0f32; 2];
        self.raiser.raise(self.factor, x, &mut high);
        for sample in &mut high[..self.factor.times()] {
            if self.at == 0 {
                self.coefficients.from_direct(U::coefficients(setup, controls.finite(), self.rate));
            }
            let y = self.unit.step(setup, &mut self.coefficients, *sample);
            // A unit that has run away is begun again rather than left to poison what follows.
            *sample = if y.is_finite() {
                y
            } else {
                self.unit = U::default();
                0.0
            };
            self.at = (self.at + 1) % BLOCK_OS;
        }
        self.lowerer.lower(self.factor, &mut high)
    }
}

/// Surge's `fastsin`, a rational approximation good from -pi to pi.
#[inline]
pub fn fast_sin(x: f32) -> f32 {
    let x2 = x * x;
    let numerator = -x * (-11_511_339_840.0 + x2 * (1_640_635_920.0 + x2 * (-52_785_432.0 + x2 * 479_249.0)));
    let denominator = 11_511_339_840.0 + x2 * (277_920_720.0 + x2 * (3_177_720.0 + x2 * 18_361.0));
    numerator / denominator
}

/// Surge's `fastcos`, a rational approximation good from -pi to pi.
#[inline]
pub fn fast_cos(x: f32) -> f32 {
    let x2 = x * x;
    let numerator = -(-39_251_520.0 + x2 * (18_471_600.0 + x2 * (-1_075_032.0 + 14_615.0 * x2)));
    let denominator = 39_251_520.0 + x2 * (1_154_160.0 + x2 * (16_632.0 + x2 * 127.0));
    numerator / denominator
}

/// Surge's `fasttan`, a rational approximation of the tangent below pi / 2.
#[inline]
pub fn fast_tan(x: f32) -> f32 {
    let x2 = x * x;
    let numerator = x * (-135_135.0 + x2 * (17_325.0 + x2 * (-378.0 + x2)));
    let denominator = -135_135.0 + x2 * (62_370.0 + x2 * (-3_150.0 + 28.0 * x2));
    numerator / denominator
}

/// Surge's `fasttanhSSEclamped`: its rational tanh, the input held between -5 and 5.
#[inline]
pub fn fast_tanh_clamped(x: f32) -> f32 {
    let x = x.clamp(-5.0, 5.0);
    let x2 = x * x;
    let numerator = x * (135_135.0 + x2 * (17_325.0 + x2 * (378.0 + x2)));
    let denominator = 135_135.0 + x2 * (62_370.0 + x2 * (3_150.0 + 28.0 * x2));
    numerator / denominator
}

/// Surge's `fastexp`, a rational approximation good from -6 to 4.
#[inline]
pub fn fast_exp(x: f32) -> f32 {
    let numerator = 1680.0 + x * (840.0 + x * (180.0 + x * (20.0 + x)));
    let denominator = 1680.0 + x * (-840.0 + x * (180.0 + x * (-20.0 + x)));
    numerator / denominator
}

/// Surge's `softclip_ps`: x - 4/27 x^3, the input held between -1.5 and 1.5, so 1 at the most.
#[inline]
pub fn soft_clip(x: f32) -> f32 {
    let x = x.clamp(-1.5, 1.5);
    x + (-4.0 / 27.0) * x * x * x
}

#[cfg(test)]
pub(crate) mod testing {
    //! What the filters' tests share: a complex number, enough to work out a design's response,
    //! and the level of a sine through a unit.

    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Complex(pub f64, pub f64);

    impl Complex {
        pub fn abs(self) -> f64 {
            self.0.hypot(self.1)
        }
        pub fn recip(self) -> Self {
            let d = self.0 * self.0 + self.1 * self.1;
            Self(self.0 / d, -self.1 / d)
        }
        pub fn powi(self, n: u32) -> Self {
            (0..n).fold(Complex(1.0, 0.0), |a, _| a * self)
        }
    }

    impl std::ops::Add for Complex {
        type Output = Self;
        fn add(self, o: Self) -> Self {
            Self(self.0 + o.0, self.1 + o.1)
        }
    }

    impl std::ops::Sub for Complex {
        type Output = Self;
        fn sub(self, o: Self) -> Self {
            Self(self.0 - o.0, self.1 - o.1)
        }
    }

    impl std::ops::Mul for Complex {
        type Output = Self;
        fn mul(self, o: Self) -> Self {
            Self(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
        }
    }

    impl std::ops::Mul<f64> for Complex {
        type Output = Self;
        fn mul(self, o: f64) -> Self {
            Self(self.0 * o, self.1 * o)
        }
    }

    impl std::ops::Div for Complex {
        type Output = Self;
        fn div(self, o: Self) -> Self {
            self * o.recip()
        }
    }

    /// The rate the units are tested at: twice 48 kHz, as they run in a host at 48 kHz.
    pub const RATE: f32 = 96_000.0;

    /// s at `frequency` for a design prewarped to `cutoff` at [`RATE`], as the bilinear transform
    /// maps it: j tan(pi f / rate) / tan(pi fc / rate).
    pub fn s_at(frequency: f64, cutoff: f64) -> Complex {
        let w = |f: f64| (std::f64::consts::PI * f / f64::from(RATE)).tan();
        Complex(0.0, w(frequency) / w(cutoff))
    }

    /// The gain of a sine of `amplitude` at `frequency` through a unit with fixed coefficients, at
    /// [`RATE`], settled: its RMS over the second half against the sine's.
    pub fn gain<U: Unit>(setup: U::Setup, controls: Controls, frequency: f64, amplitude: f32) -> f64 {
        let mut unit = U::default();
        let mut c = Coefficients::default();
        c.from_direct(U::coefficients(&setup, controls, RATE));
        let n = 96_000;
        let mut power = 0.0;
        for k in 0..n {
            let x = amplitude * (std::f64::consts::TAU * frequency * k as f64 / f64::from(RATE)).sin() as f32;
            let y = unit.step(&setup, &mut c, x);
            if k >= n / 2 {
                power += f64::from(y).powi(2);
            }
        }
        (power / (n / 2) as f64 * 2.0).sqrt() / f64::from(amplitude)
    }

    pub fn db(gain: f64) -> f64 {
        20.0 * gain.log10()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coefficients_reach_their_smoothed_target_by_the_blocks_end() {
        let mut c = Coefficients::default();
        c.from_direct([1.0; COEFFICIENTS]);
        assert_eq!(c.c, [1.0; COEFFICIENTS]);
        c.from_direct([2.0; COEFFICIENTS]);
        for _ in 0..BLOCK_OS {
            c.advance();
        }
        // A fifth of the way: 1 + 0.2 (2 - 1).
        assert!((c.c[0] - 1.2).abs() < 1e-5, "{}", c.c[0]);
        c.from_direct([2.0; COEFFICIENTS]);
        for _ in 0..BLOCK_OS {
            c.advance();
        }
        assert!((c.c[0] - 1.36).abs() < 1e-5, "{}", c.c[0]);
    }

    #[test]
    fn the_approximations_agree_with_what_they_stand_for() {
        for k in 0..=100 {
            let x = -3.0 + 6.0 * k as f32 / 100.0;
            assert!((fast_sin(x) - x.sin()).abs() < 1e-3, "{x}");
            assert!((fast_cos(x) - x.cos()).abs() < 2e-3, "{x}");
            assert!((fast_tanh_clamped(x) - x.tanh()).abs() < 1e-3, "{x}");
            let small = x / 3.0 * 1.5;
            assert!((fast_tan(small) - small.tan()).abs() < 1e-3 * small.tan().abs().max(1.0), "{small}");
            let e = x * 1.3;
            assert!((fast_exp(e) - e.exp()).abs() < 0.02 * e.exp() + 2e-3, "{e}");
        }
        assert_eq!(soft_clip(2.0), 1.0);
        assert_eq!(soft_clip(-2.0), -1.0);
    }
}

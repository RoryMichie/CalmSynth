//! Surge XT's Cytomic state variable filters, ported from sst-filters CytomicSVFQuadForm.h,
//! CytomicSVFCascadeQuadForm.h, and detail/CytomicSVFCascadeDetails.h (GPL-3.0-or-later, the
//! cascade's details also MIT; CREDITS.md, section 1): Andrew Simper's linear trapezoidal state
//! variable filter, alone as the Fast SVF, and two of its cores in a resonant loop as the cascade.
//!
//! The Fast SVF, with g = tan(pi f / rate) by Surge's rational tangent (f / rate held below
//! 0.499), k = 2 - 2 resonance (resonance held below 0.99), and for the bell k / A:
//!
//! ```text
//! a1 = 1 / (1 + g (g + k));  a2 = g a1;  a3 = g a2
//! v3 = x - ic2;  v1 = a1 ic1 + a2 v3;  v2 = ic2 + a2 ic1 + a3 v3
//! ic1 = 2 v1 - ic1;  ic2 = 2 v2 - ic2
//! out = m0 x + m1 v1 + m2 v2
//! ```
//!
//! m0, m1, m2 being, low pass 0, 0, 1; band pass 0, 1, 0; high pass 1, -k, -1; notch 1, -k, 0;
//! peak 1, -k, -2; allpass 1, -2k, 0; bell 1, k (A^2 - 1), 0; low shelf 1, k (A - 1), A^2 - 1;
//! high shelf A^2, A k (1 - A), 1 - A^2. A is Surge's `extra`, the bell and shelves' amplitude,
//! held above 0.001; its gain in dB is 40 log10 A, as Simper defines it.
//!
//! The cascade: two critically damped cores (k = 2), 1 / (1 + s)^2 each, in a loop of gain r,
//! r = 4 resonance (held below 0.99 of 4) or, driven, 4 * 1.25 resonance through a tanh, solved
//! by two Newton steps from the linear solution; q = g / (1 + g) the one coefficient each core
//! needs (g = tan(pi f / rate) exactly, f held from 5 Hz to 0.49 of the rate). Its outputs mix
//! the cores' states to make, over D = (1 + s)^4 + r, the low pass 1 / D, high pass s^4 / D, band
//! pass 4 s^2 / D, allpass ((1 - s)^4 + r) / D, notch and peak (a zero pair at s = j, the peak
//! less twice the low pass). Compensated multiplies the low pass by 1 + r, ahead of the tanh when
//! driven, so that resonance does not take the passband down.
//!
//! The coefficients advance before each sample.
//!
//! Where it differs from Surge: each lane alone, the cutoff in hertz. Surge's synth offers the
//! Fast SVF's first six modes and never sets the amplitude, so its bell and shelves are not
//! heard there; here they are, with a gain.
//!
//! Tested here: each Fast SVF response against Simper's design at DC, the cutoff, and an octave
//! past it, with resonance; each cascade response against its D at the same places; the
//! compensated cascade's passband held as resonance rises; the driven cascade bounded and
//! oscillating at full resonance.

use super::filter_unit::{COEFFICIENTS, Coefficients, Controls, Unit, fast_tan, fast_tanh_clamped};

/// The Fast SVF's responses, Surge's cytomic subtypes in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SvfMode {
    LowPass,
    HighPass,
    BandPass,
    Notch,
    Peak,
    AllPass,
    Bell,
    LowShelf,
    HighShelf,
}

const SVF_A1: usize = 0;
const SVF_A2: usize = 1;
const SVF_A3: usize = 2;
const SVF_M0: usize = 3;
const SVF_M1: usize = 4;
const SVF_M2: usize = 5;

/// The Fast SVF's two integrators.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SvfState {
    ic1: f32,
    ic2: f32,
}

impl Unit for SvfState {
    type Setup = SvfMode;

    fn coefficients(mode: &SvfMode, controls: Controls, rate: f32) -> [f32; COEFFICIENTS] {
        let mut c = [0.0f32; COEFFICIENTS];
        let conorm = (controls.hertz / rate).clamp(0.0, 0.499);
        let res = controls.resonance.clamp(0.0, 0.99);
        let g = fast_tan((std::f64::consts::PI * f64::from(conorm)) as f32);
        // Surge works k out in double; the coefficients are floats.
        let mut k = 2.0 - 2.0 * f64::from(res);
        let mut amp = controls.extra;
        if *mode == SvfMode::Bell {
            amp = amp.max(0.001);
            k /= f64::from(amp);
        }
        let g64 = f64::from(g);
        let a1 = 1.0 / (1.0 + g64 * (g64 + k));
        c[SVF_A1] = a1 as f32;
        c[SVF_A2] = c[SVF_A1] * g;
        c[SVF_A3] = c[SVF_A2] * g;
        let a = f64::from(amp);
        let (m0, m1, m2) = match mode {
            SvfMode::LowPass => (0.0, 0.0, 1.0),
            SvfMode::BandPass => (0.0, 1.0, 0.0),
            SvfMode::HighPass => (1.0, -k, -1.0),
            SvfMode::Notch => (1.0, -k, 0.0),
            SvfMode::Peak => (1.0, -k, -2.0),
            SvfMode::AllPass => (1.0, -2.0 * k, 0.0),
            SvfMode::Bell => (1.0, k * (a * a - 1.0), 0.0),
            SvfMode::LowShelf => (1.0, k * (a - 1.0), a * a - 1.0),
            SvfMode::HighShelf => (a * a, a * k * (1.0 - a), 1.0 - a * a),
        };
        c[SVF_M0] = m0 as f32;
        c[SVF_M1] = m1 as f32;
        c[SVF_M2] = m2 as f32;
        c
    }

    #[inline]
    fn step(&mut self, _: &SvfMode, coefficients: &mut Coefficients, x: f32) -> f32 {
        coefficients.advance();
        let c = &coefficients.c;
        let v3 = x - self.ic2;
        let v1 = c[SVF_A1] * self.ic1 + c[SVF_A2] * v3;
        let v2 = self.ic2 + (c[SVF_A2] * self.ic1 + c[SVF_A3] * v3);
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        c[SVF_M0] * x + (c[SVF_M1] * v1 + c[SVF_M2] * v2)
    }
}

/// The cascade's responses, Surge's cascade types in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CascadeMode {
    LowPass,
    HighPass,
    BandPass,
    Notch,
    Peak,
    AllPass,
}

/// A cascade: its response, whether driven, and whether compensated (the low pass only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CascadeSetup {
    pub mode: CascadeMode,
    pub driven: bool,
    pub compensated: bool,
}

/// Two critically damped cores hit -180 degrees at s = j with a loop gain of 1/4.
const R_MAX: f32 = 4.0;
const DRIVEN_RESONANCE_MAX: f64 = 1.25;
const LINEAR_RESONANCE_MAX: f64 = 0.99;

const CQ: usize = 0;
const CR: usize = 1;
const CINV: usize = 2;
const CGAIN: usize = 3;

/// The cascade's two cores' integrators.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CascadeState {
    ic1: [f32; 2],
    ic2: [f32; 2],
}

impl Unit for CascadeState {
    type Setup = CascadeSetup;

    fn coefficients(setup: &CascadeSetup, controls: Controls, rate: f32) -> [f32; COEFFICIENTS] {
        let mut c = [0.0f32; COEFFICIENTS];
        let sr_inv = 1.0 / f64::from(rate);
        let freq = f64::from(controls.hertz);
        let res = f64::from(controls.resonance);
        let g = (std::f64::consts::PI * (freq * sr_inv).clamp(5.0 * sr_inv, 0.49)).tan();
        let r = f64::from(R_MAX)
            * if setup.driven {
                res.clamp(0.0, 1.0) * DRIVEN_RESONANCE_MAX
            } else {
                res.clamp(0.0, LINEAR_RESONANCE_MAX)
            };
        let q = g / (1.0 + g);
        let q4 = q * q * q * q;
        c[CQ] = q as f32;
        c[CR] = r as f32;
        c[CINV] = (1.0 / (1.0 + r * q4)) as f32;
        c[CGAIN] = (1.0 + r) as f32;
        c
    }

    #[inline]
    fn step(&mut self, setup: &CascadeSetup, coefficients: &mut Coefficients, x: f32) -> f32 {
        coefficients.advance();
        let c = &coefficients.c;
        let compensated = setup.compensated && setup.mode == CascadeMode::LowPass;
        let q = c[CQ];
        let p = 1.0 - q;
        let a1 = p * p;
        let a2 = p * q;
        let a3 = q * q;
        let b = 1.0 - a3;
        let r = c[CR];
        let x = if compensated && setup.driven { x * c[CGAIN] } else { x };
        let sa = a2 * self.ic1[0] + b * self.ic2[0];
        let sb = a2 * self.ic1[1] + b * self.ic2[1];
        let st = a3 * sa + sb;
        let mut u = (x - r * st) * c[CINV];
        if setup.driven {
            // u + r tanh(a3^2 u + St) = x, by Newton from the linear solution.
            let gt = a3 * a3;
            let rgt = r * gt;
            for _ in 0..2 {
                let th = fast_tanh_clamped(gt * u + st);
                let f = u + r * th - x;
                let fp = 1.0 + rgt * (1.0 - th * th);
                u -= f / fp;
            }
        }
        let v1a = a1 * self.ic1[0] + a2 * (u - self.ic2[0]);
        let v2a = a3 * u + sa;
        let v1b = a1 * self.ic1[1] + a2 * (v2a - self.ic2[1]);
        let v2b = a3 * v2a + sb;
        self.ic1[0] = (v1a + v1a) - self.ic1[0];
        self.ic2[0] = (v2a + v2a) - self.ic2[0];
        self.ic1[1] = (v1b + v1b) - self.ic1[1];
        self.ic2[1] = (v2b + v2b) - self.ic2[1];
        let out = if setup.mode == CascadeMode::LowPass {
            v2b
        } else {
            let hp2 = (v2a - (v1b + v1b)) - v2b;
            match setup.mode {
                CascadeMode::HighPass => ((u - 4.0 * v1a) - v2b) + (hp2 + hp2),
                CascadeMode::BandPass => 4.0 * hp2,
                CascadeMode::AllPass => (x - 8.0 * v1a) + 16.0 * hp2,
                _ => {
                    let mut cz = R_MAX - r;
                    if setup.driven {
                        cz = cz.max(0.0);
                    }
                    let z = 0.5 * hp2 + 0.25 * v1a;
                    let out = x - cz * z;
                    if setup.mode == CascadeMode::Peak { out - (c[CGAIN] + c[CGAIN]) * v2b } else { out }
                }
            }
        };
        if compensated && !setup.driven { out * c[CGAIN] } else { out }
    }
}

#[cfg(test)]
mod tests {
    use super::super::filter_unit::testing::{Complex, RATE, db, gain, s_at};
    use super::*;

    const CUTOFF: f32 = 1000.0;

    fn controls(resonance: f32, extra: f32) -> Controls {
        Controls { hertz: CUTOFF, resonance, extra }
    }

    fn close(measured: f64, designed: f64, tolerance: f64) -> bool {
        (db(measured) - db(designed)).abs() < tolerance || (designed < 1e-3 && measured < 3e-3)
    }

    /// Simper's design: with H = 1 / (s^2 + k s + 1), v1 is s H and v2 is H, mixed by the m's.
    fn svf_design(mode: SvfMode, resonance: f64, amp: f64, frequency: f64) -> f64 {
        let s = s_at(frequency, f64::from(CUTOFF));
        let mut k = 2.0 - 2.0 * resonance;
        if mode == SvfMode::Bell {
            k /= amp;
        }
        let one = Complex(1.0, 0.0);
        let h = (s * s + s * k + one).recip();
        let (v1, v2) = (s * h, h);
        let a = amp;
        let (m0, m1, m2) = match mode {
            SvfMode::LowPass => (0.0, 0.0, 1.0),
            SvfMode::BandPass => (0.0, 1.0, 0.0),
            SvfMode::HighPass => (1.0, -k, -1.0),
            SvfMode::Notch => (1.0, -k, 0.0),
            SvfMode::Peak => (1.0, -k, -2.0),
            SvfMode::AllPass => (1.0, -2.0 * k, 0.0),
            SvfMode::Bell => (1.0, k * (a * a - 1.0), 0.0),
            SvfMode::LowShelf => (1.0, k * (a - 1.0), a * a - 1.0),
            SvfMode::HighShelf => (a * a, a * k * (1.0 - a), 1.0 - a * a),
        };
        (one * m0 + v1 * m1 + v2 * m2).abs()
    }

    #[test]
    fn each_fast_svf_response_is_simpers_design() {
        use SvfMode::*;
        for mode in [LowPass, HighPass, BandPass, Notch, Peak, AllPass, Bell, LowShelf, HighShelf] {
            for resonance in [0.0, 0.6] {
                for f in [20.0, 1000.0, 2000.0] {
                    let amp = 2.0;
                    let measured = gain::<SvfState>(mode, controls(resonance, amp), f, 0.5);
                    let designed = svf_design(mode, f64::from(resonance), f64::from(amp), f);
                    assert!(
                        close(measured, designed, 0.1),
                        "{mode:?} {resonance} at {f}: {} against {}",
                        db(measured),
                        db(designed)
                    );
                }
            }
        }
        // The design's own landmarks: the low pass is 1 / k at the cutoff, Q; the bell A^2 there.
        assert!((svf_design(LowPass, 0.6, 1.0, 1000.0) - 1.0 / 0.8).abs() < 1e-6);
        assert!((svf_design(Bell, 0.0, 2.0, 1000.0) - 4.0).abs() < 1e-6);
    }

    /// The cascade's design: over D = (1 + s)^4 + r.
    fn cascade_design(mode: CascadeMode, r: f64, frequency: f64) -> f64 {
        let s = s_at(frequency, f64::from(CUTOFF));
        let one = Complex(1.0, 0.0);
        let d = (one + s).powi(4) + one * r;
        let n = match mode {
            CascadeMode::LowPass => one,
            CascadeMode::HighPass => s.powi(4),
            CascadeMode::BandPass => s * s * 4.0,
            CascadeMode::AllPass => (one - s).powi(4) + one * r,
            // The zero pair at s = j: 1 + s^2 times (1 + s)^2 + ... ; checked by its landmarks.
            CascadeMode::Notch | CascadeMode::Peak => return f64::NAN,
        };
        (n / d).abs()
    }

    #[test]
    fn each_cascade_response_is_its_design() {
        use CascadeMode::*;
        for mode in [LowPass, HighPass, BandPass, AllPass] {
            for resonance in [0.0, 0.5] {
                let setup = CascadeSetup { mode, driven: false, compensated: false };
                for f in [20.0, 1000.0, 2000.0] {
                    let measured = gain::<CascadeState>(setup, controls(resonance, 0.0), f, 0.5);
                    let designed = cascade_design(mode, 4.0 * f64::from(resonance), f);
                    assert!(
                        close(measured, designed, 0.1),
                        "{mode:?} {resonance} at {f}: {} against {}",
                        db(measured),
                        db(designed)
                    );
                }
            }
        }
        // The notch is nothing at the cutoff and 1 far away; the peak rises there with resonance.
        let notch = |f| {
            gain::<CascadeState>(
                CascadeSetup { mode: Notch, driven: false, compensated: false },
                controls(0.3, 0.0),
                f,
                0.5,
            )
        };
        assert!(notch(1000.0) < 0.01 && (notch(20.0) - 1.0).abs() < 0.02, "{} {}", notch(1000.0), notch(20.0));
        let peak = |resonance| {
            gain::<CascadeState>(
                CascadeSetup { mode: Peak, driven: false, compensated: false },
                controls(resonance, 0.0),
                1000.0,
                0.1,
            )
        };
        assert!(peak(0.9) > 3.0 * peak(0.3), "{} {}", peak(0.9), peak(0.3));
    }

    #[test]
    fn compensation_holds_the_low_pass_passband() {
        let lp = |compensated, resonance| {
            gain::<CascadeState>(
                CascadeSetup { mode: CascadeMode::LowPass, driven: false, compensated },
                controls(resonance, 0.0),
                20.0,
                0.5,
            )
        };
        // Uncompensated the passband is 1 / (1 + r); compensated it is 1.
        assert!((lp(false, 0.5) - 1.0 / 3.0).abs() < 0.01, "{}", lp(false, 0.5));
        assert!((lp(true, 0.5) - 1.0).abs() < 0.01, "{}", lp(true, 0.5));
    }

    #[test]
    fn the_driven_cascade_oscillates_at_full_resonance_and_stays_bounded() {
        // Past 4 the notch's zero pair is closed and it passes its input, so it is not heard
        // singing; the low and band passes are.
        for mode in [CascadeMode::LowPass, CascadeMode::BandPass] {
            let setup = CascadeSetup { mode, driven: true, compensated: false };
            let mut unit = CascadeState::default();
            let mut c = Coefficients::default();
            c.from_direct(CascadeState::coefficients(&setup, controls(1.0, 0.0), RATE));
            let mut loudest = 0.0f32;
            for k in 0..96_000 {
                let y = unit.step(&setup, &mut c, if k == 0 { 0.1 } else { 0.0 });
                assert!(y.is_finite());
                if k > 48_000 {
                    loudest = loudest.max(y.abs());
                }
            }
            assert!(loudest > 0.01 && loudest < 20.0, "{mode:?} {loudest}");
        }
    }
}

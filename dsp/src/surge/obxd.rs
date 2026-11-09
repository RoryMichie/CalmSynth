//! Surge XT's OB-Xd filters, ported from sst-filters OBXDFilter.h (GPL-3.0-or-later; CREDITS.md,
//! section 1), which adapted them from Vadim Filatov's OB-Xd: the 2-pole of the Oberheim SEM, a
//! state variable filter whose damping is pulled by a diode pair's resistance, and the 4-pole, a
//! ladder of four one-poles with a soft limit on the first, read either as a low pass of 6 to
//! 24 dB an octave or, as the Oberheim Xpander reads it, as a mix of the input and the four
//! stages that makes high passes, band passes, notches, and a phaser of the same poles.
//!
//! The 2-pole, with g = tan(pi f / rate) (f held below 22 kHz), R = 1 - resonance, and s1 and s2
//! the integrators' states:
//!
//! ```text
//! d   = diode(0.0876 s1) - 1, or - 1.035 when pushed  (diode(x) = 1 + 0.05x + 0.185x^2 + ...)
//! v   = (x - 2 s1 (R + d) - g s1 - s2) / (1 + g (2 (R + d) + g))    the high pass
//! y1  = g v + s1;  s1 = g v + y1                                    the band pass
//! y2  = g y1 + s2; s2 = g y1 + y2                                   the low pass
//! out = 0.74 ((1 - m) y2 + m v), or 0.74 * 0.5 y1 for the band pass
//! ```
//!
//! m being 0 for the low pass, 1 for the high pass, and 0.5 for the notch. Pushed takes 0.035 more
//! from the damping, so that at full resonance it oscillates.
//!
//! The 4-pole, with lpc = g / (1 + g) and R = 3.5 resonance:
//!
//! ```text
//! S   = (lpc (lpc (lpc s1 + s2) + s3) + s4) / (1 + g)
//! y0  = (x - R S) / (1 + R lpc^4)                    the input, less the feedback from y4
//! y1  = the first one-pole of y0, its state then atan(s1 c) / c, c = 0.022 sqrt(44 kHz / rate)
//! y2, y3, y4 = one-poles of y1, y2, y3
//! out = 0.6 (1 + 0.45 R) * the mix of y0 .. y4 the mode names
//! ```
//!
//! The mixes are the Xpander's, as Surge's comments give them: low pass 1 to 4 are y1 to y4; high
//! pass 1 is y0 - y1, 2 is y0 - 2y1 + y2, 3 is y0 - 3y1 + 3y2 - y3; band pass 2 is 2(y2 - y1),
//! 4 is 2y2 - 4y3 + 2y4; notch y0 - 2y1 + 2y2; phaser y0 - 3y1 + 6y2 - 4y3; and the four with a
//! low pass after them, each the same mix one stage later. The 24 dB filter's legacy 24 dB is
//! y3 + y4, the slope Surge 1 had, and its morph slides from y1 to y4 as `extra` goes from 0 to 1.
//!
//! The resonance is taken as it comes, modulated past 1 as Surge's is (its coefficient maker
//! holds it nowhere): past 1 the 2-pole's damping goes below 0 and it rings harder, held by its
//! soft limit; Pipe Organ Trumpet Pedal's velocity takes it to 1.1, and held at 1 here it rang
//! a plain band of noise where Surge's rings a full organ pipe (the sweep, 5 November 2026).
//! Only a resonance past 4 either way, which no routing of Surge's control reaches, is held.
//!
//! Where it differs from Surge: each lane alone, and the cutoff in hertz. Surge's synth never sets `extra`, so it has no 2-pole
//! morph and leaves the 4-pole's morph at 6 dB; here each is a control.
//!
//! Tested here: each 2-pole response and each 4-pole mix, without resonance, against its design
//! at DC, the cutoff, and an octave past it; resonance raising the peak; pushed oscillating.

use super::filter_unit::{COEFFICIENTS, Coefficients, Controls, Unit};

/// What an OB-Xd filter is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obxd {
    /// The 2-pole: its response and whether it is pushed.
    TwoPole(TwoPoleMode, bool),
    /// The 4-pole, the 24 dB filter's slopes and the Xpander's modes alike.
    FourPole(FourPoleMode),
}

/// The 2-pole's responses: Surge's four filter types, and the morph between low and high pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TwoPoleMode {
    LowPass,
    BandPass,
    HighPass,
    Notch,
    /// Low pass to notch to high pass as `extra` goes from 0 to 1.
    Morph,
}

/// The 4-pole's readings, Surge's FourPoleMode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FourPoleMode {
    Morph,
    Lp6,
    Lp12,
    Lp18,
    Lp24,
    Lp24Broken,
    Hp3,
    Hp2,
    Hp1,
    Bp4,
    Bp2,
    N2,
    Ph3,
    Hp2Lp1,
    Hp3Lp1,
    N2Lp1,
    Ph3Lp1,
}

impl FourPoleMode {
    /// The weights of y0 to y4, as Surge's comments give them; the morph's are in the coefficients.
    pub fn mix(self) -> [f32; 5] {
        match self {
            Self::Morph => [0.0; 5],
            Self::Lp6 => [0.0, 1.0, 0.0, 0.0, 0.0],
            Self::Lp12 => [0.0, 0.0, 1.0, 0.0, 0.0],
            Self::Lp18 => [0.0, 0.0, 0.0, 1.0, 0.0],
            Self::Lp24 => [0.0, 0.0, 0.0, 0.0, 1.0],
            Self::Lp24Broken => [0.0, 0.0, 0.0, 1.0, 1.0],
            Self::Hp3 => [1.0, -3.0, 3.0, -1.0, 0.0],
            Self::Hp2 => [1.0, -2.0, 1.0, 0.0, 0.0],
            Self::Hp1 => [1.0, -1.0, 0.0, 0.0, 0.0],
            Self::Bp4 => [0.0, 0.0, 2.0, -4.0, 2.0],
            Self::Bp2 => [0.0, -2.0, 2.0, 0.0, 0.0],
            Self::N2 => [1.0, -2.0, 2.0, 0.0, 0.0],
            Self::Ph3 => [1.0, -3.0, 6.0, -4.0, 0.0],
            Self::Hp2Lp1 => [0.0, -1.0, 2.0, -1.0, 0.0],
            Self::Hp3Lp1 => [0.0, -1.0, 3.0, -3.0, 1.0],
            Self::N2Lp1 => [0.0, -1.0, 2.0, -2.0, 0.0],
            Self::Ph3Lp1 => [0.0, -1.0, 3.0, -6.0, 4.0],
        }
    }
}

// The 2-pole's coefficients.
const G12: usize = 0;
const R12: usize = 1;
const MULTIMODE: usize = 2;
const BANDPASS: usize = 3;
const PUSH: usize = 4;

// The 4-pole's.
const G24: usize = 0;
const R24: usize = 1;
const RCOR24: usize = 2;
const RCOR24_INV: usize = 3;
const Y1MIX: usize = 4;

/// The state of an OB-Xd filter: the 2-pole's two integrators or the 4-pole's four.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ObxdState {
    s: [f32; 4],
}

/// A slightly mismatched diode pair's resistance, Surge's Taylor approximation.
#[inline(always)]
fn diode_pair(x: f32) -> f32 {
    (((0.010_359_2 * x + 0.009_208_33) * x + 0.185) * x + 0.05) * x + 1.0
}

/// A one-pole of zero-delay feedback, Surge's `tptpc`.
#[inline(always)]
fn one_pole(state: &mut f32, x: f32, g: f32) -> f32 {
    let v = (x - *state) * g / (1.0 + g);
    let out = v + *state;
    *state = out + v;
    out
}

impl Unit for ObxdState {
    type Setup = Obxd;

    fn coefficients(setup: &Obxd, controls: Controls, rate: f32) -> [f32; COEFFICIENTS] {
        let mut c = [0.0f32; COEFFICIENTS];
        let reso = if controls.resonance.is_finite() { controls.resonance.clamp(-4.0, 4.0) } else { 0.0 };
        let cutoff = controls.hertz.clamp(0.1, 22_000.0) / rate * std::f32::consts::PI;
        match *setup {
            Obxd::TwoPole(mode, pushed) => {
                c[G12] = libm::tanf(cutoff);
                c[R12] = 1.0 - reso;
                let (multimode, bandpass) = match mode {
                    TwoPoleMode::LowPass => (0.0, 0.0),
                    TwoPoleMode::BandPass => (0.5, 1.0),
                    TwoPoleMode::HighPass => (1.0, 0.0),
                    TwoPoleMode::Notch => (0.5, 0.0),
                    TwoPoleMode::Morph => (controls.extra.clamp(0.0, 1.0), 0.0),
                };
                c[MULTIMODE] = multimode;
                c[BANDPASS] = bandpass;
                c[PUSH] = if pushed { 1.0 } else { 0.0 };
            }
            Obxd::FourPole(mode) => {
                let rcrate = libm::sqrtf(44_000.0 / rate);
                c[RCOR24] = (970.0 / 44_000.0) * rcrate;
                c[RCOR24_INV] = 1.0 / c[RCOR24];
                c[G24] = libm::tanf(cutoff);
                c[R24] = 3.5 * reso;
                if mode == FourPoleMode::Morph {
                    let fsub = controls.extra.clamp(0.0, 1.0) * 3.0;
                    let mix = if fsub < 1.0 {
                        [1.0 - fsub, fsub, 0.0, 0.0]
                    } else if fsub < 2.0 {
                        [0.0, 2.0 - fsub, fsub - 1.0, 0.0]
                    } else if fsub < 3.0 {
                        [0.0, 0.0, 3.0 - fsub, fsub - 2.0]
                    } else {
                        [0.0, 0.0, 0.0, 1.0]
                    };
                    c[Y1MIX..Y1MIX + 4].copy_from_slice(&mix);
                }
            }
        }
        c
    }

    #[inline]
    fn step(&mut self, setup: &Obxd, coefficients: &mut Coefficients, x: f32) -> f32 {
        coefficients.advance();
        let c = &coefficients.c;
        match *setup {
            Obxd::TwoPole(..) => {
                let [s1, s2, ..] = self.s;
                let push = if c[PUSH] == 1.0 { 1.035 } else { 1.0 };
                let t_cfb = diode_pair(s1 * 0.0876) - push;
                let g = c[G12];
                let damping = c[R12] + t_cfb;
                let v = (x - 2.0 * (s1 * damping) - g * s1 - s2) / (1.0 + g * (2.0 * damping + g));
                let y1 = v * g + s1;
                self.s[0] = v * g + y1;
                let y2 = y1 * g + s2;
                self.s[1] = y1 * g + y2;
                let m = c[MULTIMODE];
                let mixed = if c[BANDPASS] == 0.0 {
                    (1.0 - m) * y2 + m * v
                } else if m < 0.5 {
                    (0.5 - m) * y2 + m * y1
                } else {
                    (1.0 - m) * y1 + (m - 0.5) * v
                };
                mixed * 0.74
            }
            Obxd::FourPole(mode) => {
                let g = c[G24];
                let lpc = g / (1.0 + g);
                let [s1, s2, s3, s4] = self.s;
                let ml = 1.0 / (1.0 + g);
                let big_s = (lpc * (lpc * (lpc * s1 + s2) + s3) + s4) * ml;
                let big_g = lpc * lpc * lpc * lpc;
                let y0 = (x - c[R24] * big_s) / (1.0 + c[R24] * big_g);
                let v = (y0 - s1) * lpc;
                let y1 = v + s1;
                let s1 = y1 + v;
                // The damping: the first stage's state softly limited.
                self.s[0] = libm::atanf(s1 * c[RCOR24]) * c[RCOR24_INV];
                let y2 = one_pole(&mut self.s[1], y1, g);
                let y3 = one_pole(&mut self.s[2], y2, g);
                let y4 = one_pole(&mut self.s[3], y3, g);
                let mixed = if mode == FourPoleMode::Morph {
                    c[Y1MIX] * y1 + (c[Y1MIX + 1] * y2 + (c[Y1MIX + 2] * y3 + c[Y1MIX + 3] * y4))
                } else {
                    let w = mode.mix();
                    w[0] * y0 + w[1] * y1 + w[2] * y2 + w[3] * y3 + w[4] * y4
                };
                mixed * (1.0 + c[R24] * 0.45) * 0.6
            }
        }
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

    /// The 2-pole's design without resonance: a state variable filter of damping 2, its low,
    /// band, and high passes s^0, s, s^2 over s^2 + 2s + 1, mixed and scaled as Surge mixes them.
    fn two_pole_design(mode: TwoPoleMode, frequency: f64) -> f64 {
        let s = s_at(frequency, f64::from(CUTOFF));
        let d = s * s + s * 2.0 + Complex(1.0, 0.0);
        let (lp, bp, hp) = (Complex(1.0, 0.0) / d, s / d, s * s / d);
        let mixed = match mode {
            TwoPoleMode::LowPass => lp,
            TwoPoleMode::HighPass => hp,
            TwoPoleMode::BandPass => bp * 0.5,
            TwoPoleMode::Notch | TwoPoleMode::Morph => (lp + hp) * 0.5,
        };
        mixed.abs() * 0.74
    }

    /// The 4-pole's design without resonance: y_i = y0 / (1 + s)^i, mixed by the mode's weights.
    fn four_pole_design(mode: FourPoleMode, frequency: f64) -> f64 {
        let s = s_at(frequency, f64::from(CUTOFF));
        let pole = (Complex(1.0, 0.0) + s).recip();
        let w = mode.mix();
        let sum = (0..5).fold(Complex(0.0, 0.0), |sum, i| sum + pole.powi(i as u32) * f64::from(w[i]));
        sum.abs() * 0.6
    }

    fn close(measured: f64, designed: f64) -> bool {
        // Within a quarter of a dB, or both far down.
        (db(measured) - db(designed)).abs() < 0.25 || (designed < 1e-3 && measured < 3e-3)
    }

    #[test]
    fn each_two_pole_response_is_its_design_without_resonance() {
        for mode in [TwoPoleMode::LowPass, TwoPoleMode::BandPass, TwoPoleMode::HighPass, TwoPoleMode::Notch] {
            // DC is taken a little above it, where a sine settles.
            for f in [20.0, 1000.0, 2000.0] {
                let measured = gain::<ObxdState>(Obxd::TwoPole(mode, false), controls(0.0, 0.0), f, 0.01);
                let designed = two_pole_design(mode, f);
                assert!(close(measured, designed), "{mode:?} at {f}: {} against {}", db(measured), db(designed));
            }
        }
    }

    #[test]
    fn the_two_pole_morph_passes_through_the_notch() {
        let at = |extra: f32, f: f64| {
            gain::<ObxdState>(Obxd::TwoPole(TwoPoleMode::Morph, false), controls(0.0, extra), f, 0.01)
        };
        assert!(close(at(0.0, 20.0), 0.74), "{}", at(0.0, 20.0));
        assert!(close(at(0.5, 1000.0), 0.0), "{}", at(0.5, 1000.0));
        assert!(at(1.0, 20.0) < 0.01, "{}", at(1.0, 20.0));
    }

    #[test]
    fn each_four_pole_mix_is_its_design_without_resonance() {
        use FourPoleMode::*;
        for mode in [Lp6, Lp12, Lp18, Lp24, Lp24Broken, Hp1, Hp2, Hp3, Bp2, Bp4, N2, Ph3, Hp2Lp1, Hp3Lp1, N2Lp1, Ph3Lp1]
        {
            for f in [20.0, 1000.0, 2000.0] {
                let measured = gain::<ObxdState>(Obxd::FourPole(mode), controls(0.0, 0.0), f, 0.01);
                let designed = four_pole_design(mode, f);
                assert!(close(measured, designed), "{mode:?} at {f}: {} against {}", db(measured), db(designed));
            }
        }
    }

    #[test]
    fn the_four_pole_morph_goes_from_six_to_twenty_four_db() {
        let at =
            |extra: f32| gain::<ObxdState>(Obxd::FourPole(FourPoleMode::Morph), controls(0.0, extra), 2000.0, 0.01);
        for (extra, mode) in [(0.0, FourPoleMode::Lp6), (1.0 / 3.0, FourPoleMode::Lp12), (1.0, FourPoleMode::Lp24)] {
            assert!(close(at(extra), four_pole_design(mode, 2000.0)), "{extra}: {}", db(at(extra)));
        }
    }

    #[test]
    fn resonance_raises_the_peak_at_the_cutoff() {
        for setup in [Obxd::TwoPole(TwoPoleMode::LowPass, false), Obxd::FourPole(FourPoleMode::Lp24)] {
            let at = |resonance: f32| gain::<ObxdState>(setup, controls(resonance, 0.0), f64::from(CUTOFF), 0.01);
            assert!(at(0.5) > at(0.0) * 1.5, "{setup:?}: {} {}", at(0.5), at(0.0));
            assert!(at(0.9) > at(0.5) * 1.5, "{setup:?}: {} {}", at(0.9), at(0.5));
        }
        // The 2-pole's resonance is the state variable filter's: R = 1 - resonance, so at 0.5 the
        // peak at the cutoff is 1 / (2R) = 1, against 0.5 without.
        let lp = |resonance: f32| {
            gain::<ObxdState>(Obxd::TwoPole(TwoPoleMode::LowPass, false), controls(resonance, 0.0), 1000.0, 0.01)
        };
        assert!((db(lp(0.5)) - db(0.74)).abs() < 0.3, "{}", db(lp(0.5)));
    }

    #[test]
    fn pushed_oscillates_at_full_resonance_and_standard_does_not() {
        let ring = |pushed: bool| {
            let setup = Obxd::TwoPole(TwoPoleMode::LowPass, pushed);
            let mut unit = ObxdState::default();
            let mut c = Coefficients::default();
            c.from_direct(ObxdState::coefficients(&setup, controls(1.0, 0.0), RATE));
            let mut last = 0.0f32;
            for k in 0..96_000 {
                let y = unit.step(&setup, &mut c, if k == 0 { 0.1 } else { 0.0 });
                assert!(y.is_finite());
                if k >= 90_000 {
                    last = last.max(y.abs());
                }
            }
            last
        };
        assert!(ring(true) > 0.05, "{}", ring(true));
        assert!(ring(false) < 0.01, "{}", ring(false));
    }

    #[test]
    fn the_four_pole_stays_bounded_at_full_resonance() {
        let setup = Obxd::FourPole(FourPoleMode::Lp24);
        let mut unit = ObxdState::default();
        let mut c = Coefficients::default();
        c.from_direct(ObxdState::coefficients(&setup, controls(1.0, 0.0), RATE));
        let loudest = (0..96_000)
            .map(|k| unit.step(&setup, &mut c, if k < 100 { 1.0 } else { 0.0 }).abs())
            .fold(0.0f32, f32::max);
        assert!(loudest.is_finite() && loudest < 20.0, "{loudest}");
    }
}

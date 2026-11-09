//! Surge XT's tri-pole filter, ported from sst-filters TriPoleFilter.h (GPL-3.0-or-later;
//! CREDITS.md, section 1): Jatin Chowdhury's emulation of Ian Fritz's Threeler, three one-pole
//! OTA stages, each low or high pass, with a nonlinear resonance stage between the second and the
//! third and the third fed back to the first. Its four modes are low-low-low, low-high-low,
//! high-low-high, and high-high-high; it may be heard after any of the three stages.
//!
//! Each OTA is a one-pole of zero-delay feedback whose input and output pass through an inverse
//! square root sigmoid, x / sqrt(x^2 + beta), beta slightly different for each (the OTAs are not
//! matched), solved by one Newton step from the linear solution. The global loop is solved by
//! three Newton steps on the feedback:
//!
//! ```text
//! x  = 4 in
//! for 3 times:
//!     y0 = stage 1 of x, its feedback fb in (a low pass takes sig(x) - sig(fb) ...)
//!     y1 = stage 2 of y0
//!     r  = res(1.5 k y1) / 1.5          the resonance stage, k = -(10^(3.25 resonance) + 1)
//!     y2 = stage 3 of r
//!     fb = fb - (fb - y2) / (1 - k res'(k y1) d0 d1 d2)
//! out = y0, y1, or fb, over 4
//! ```
//!
//! b = e^w - 1, w = 2 pi f / rate (f held from 5 Hz to 0.3 of the rate), is each stage's gain,
//! perturbed by 0.998 and 1.0012 for the first two. res is linear to |10x| = 7.5 and beyond bends
//! towards 8.2 / 10 by Surge's rational exp, which, being a rational function, levels off at 1
//! for large arguments rather than at 0, so the bend's ceiling is 7.2 / 10 more than its knee
//! suggests: a quirk ported as it is. The coefficients advance after each sample.
//!
//! Where it differs from Surge: each lane alone, the cutoff in hertz. Surge takes 1 / sqrt by the
//! processor's twelve-bit estimate (rsqrt_ps); here it is exact. Surge's third output is the
//! loop's estimate of the third stage, not the stage itself, and so it is here.
//!
//! With a low pass first and last, the loop sings quietly by itself even without resonance, a
//! few hundred hertz, as Surge's does; it is heard under a high note, and was against Surge XT
//! itself, where the two differ in the detail of that singing.
//!
//! Tested here: low-low-low falls 6 dB an octave a stage more after each, and high-high-high
//! rises so below the cutoff; the low modes sing by themselves and the high ones do not;
//! resonance peaks high-low-high; every mode and output passes sound and stays bounded.

use super::filter_unit::{COEFFICIENTS, Coefficients, Controls, Unit, fast_exp};

const RES_GAIN: f32 = 1.5;
const IN_GAIN: f32 = 4.0;
const OUT_GAIN: f32 = 1.0 / IN_GAIN;
const ITERATIONS: usize = 3;

const OTA1_BP: f32 = 0.88;
const OTA1_BN: f32 = 1.0;
const OTA2_BP: f32 = 0.9;
const OTA2_BN: f32 = 0.97;
const OTA3_BP: f32 = 0.95;
const OTA3_BN: f32 = 1.025;

/// log10(Iabc Rload), 8 mA into 220 kOhm.
fn res_factor_db() -> f32 {
    libm::log10f(8.0 * 220.0)
}

/// The modes, low or high pass for each stage in turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriPoleMode {
    LowLowLow,
    LowHighLow,
    HighLowHigh,
    HighHighHigh,
}

/// A tri-pole: its mode and the stage it is heard after, 1 to 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriPoleSetup {
    pub mode: TriPoleMode,
    pub output: usize,
}

const B0: usize = 0;
const A0: usize = 1;
const B1: usize = 2;
const A1: usize = 3;
const B2: usize = 4;
const A2: usize = 5;
const K: usize = 6;

/// The inverse square root sigmoid.
#[inline(always)]
fn sigmoid(x: f32, beta: f32) -> f32 {
    x / libm::sqrtf(x * x + beta)
}

#[inline(always)]
fn sech2(tanh: f32) -> f32 {
    1.0 - tanh * tanh
}

/// A low pass OTA stage of `tanh_x`, the sigmoid of its input.
#[inline(always)]
fn low(tanh_x: f32, z: f32, b: f32, a: f32, beta: f32) -> f32 {
    let mut estimate = a * (b * tanh_x + z);
    let tanh_y = sigmoid(estimate, beta);
    let residue = b * (tanh_x - tanh_y) + z - estimate;
    estimate -= residue / (-b * sech2(tanh_y) - 1.0);
    estimate
}

/// A high pass OTA stage of `x`, whose input before was `x1`.
#[inline(always)]
fn high(x: f32, x1: f32, z: f32, b: f32, a: f32, beta: f32) -> f32 {
    let base = x - x1 + z;
    let mut estimate = a * base;
    let tanh_y = sigmoid(estimate, beta);
    let residue = -b * tanh_y + base - estimate;
    estimate -= residue / (-b * sech2(tanh_y) - 1.0);
    estimate
}

const RES_MAX: f32 = 7.5;
const RES_MULT: f32 = 10.0;
const RES_ONE: f32 = 0.99;
const RES_C: f32 = 0.222_161;
const RES_BIAS: f32 = 8.2;

/// beta ln(alpha), alpha 1.0168177 and beta 9.03240196.
fn beta_exp() -> f32 {
    9.032_402 * libm::logf(1.016_817_7)
}

#[inline(always)]
fn sign(x: f32) -> f32 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// The resonance stage's curve, Surge's `res_func_ps`.
#[inline(always)]
fn res_func(x: f32, beta_exp: f32) -> f32 {
    let x = RES_MULT * x;
    if x.abs() < RES_MAX {
        x * (RES_ONE / RES_MULT)
    } else {
        let y = -fast_exp(beta_exp * -(x + RES_C).abs()) + RES_BIAS;
        sign(x) * (y * (RES_ONE / RES_MULT))
    }
}

/// Its slope, Surge's `res_deriv_ps`.
#[inline(always)]
fn res_deriv(x: f32, beta_exp: f32) -> f32 {
    let x = RES_MULT * x;
    if x.abs() < RES_MAX { RES_ONE } else { fast_exp(beta_exp * -(x + RES_C).abs()) + beta_exp / RES_MULT }
}

/// The tri-pole's state: each stage's output and input before, and the loop's feedback, now and
/// the sample before.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TriPoleState {
    z0: f32,
    x0: f32,
    z1: f32,
    x1: f32,
    z2: f32,
    x2: f32,
    fb: f32,
    fb1: f32,
}

impl Unit for TriPoleState {
    type Setup = TriPoleSetup;

    fn coefficients(_: &TriPoleSetup, controls: Controls, rate: f32) -> [f32; COEFFICIENTS] {
        let mut c = [0.0f32; COEFFICIENTS];
        const CAP: f32 = 220e-12;
        let t = 1.0 / rate;
        let wc = 2.0 * std::f32::consts::PI * controls.hertz.clamp(5.0, rate * 0.3) / rate;
        let g = (CAP / t) * (libm::expf(wc) - 1.0);
        c[B0] = 0.998 * t * g / CAP;
        c[A0] = 1.0 / (1.0 + c[B0]);
        c[B1] = 1.0012 * t * g / CAP;
        c[A1] = 1.0 / (1.0 + c[B1]);
        c[B2] = t * g / CAP;
        c[A2] = 1.0 / (1.0 + c[B2]);
        let reso = controls.resonance.clamp(0.0, 1.0);
        c[K] = -(libm::powf(10.0, res_factor_db() * reso) + 1.0);
        c
    }

    #[inline]
    fn step(&mut self, setup: &TriPoleSetup, coefficients: &mut Coefficients, input: f32) -> f32 {
        let c = coefficients.c;
        let beta_exp = beta_exp();
        let x = IN_GAIN * input;
        let (b0, a0, b1, a1, b2, a2, k) = (c[B0], c[A0], c[B1], c[A1], c[B2], c[A2], c[K]);
        let first_low = matches!(setup.mode, TriPoleMode::LowLowLow | TriPoleMode::LowHighLow);
        let second_low = matches!(setup.mode, TriPoleMode::LowLowLow | TriPoleMode::HighLowHigh);
        let third_low = first_low;
        let tanh_x0 = sigmoid(x, OTA1_BP);
        let bx = b0 * tanh_x0;
        let hpf_in = x - self.x0 + self.z0;
        let mut estimate = self.fb;
        let (mut y0, mut y1, mut y2) = (self.z0, self.z1, self.z2);
        let mut res_out = self.x2;
        for _ in 0..ITERATIONS {
            // Stage 1, the feedback in.
            let d0;
            if first_low {
                let base = self.z0 - estimate + self.fb1;
                let mut e = a0 * (bx + base);
                let tanh_y = sigmoid(e, OTA1_BN);
                let residue = b0 * (tanh_x0 - tanh_y) + base - e;
                e -= residue / (-b0 * sech2(tanh_y) - 1.0);
                y0 = e;
                d0 = 2.0;
            } else {
                let tanh_fb = sigmoid(estimate, OTA1_BP);
                let mut e = a0 * (b0 * tanh_fb + hpf_in);
                let tanh_y = sigmoid(e, OTA1_BN);
                let residue = b0 * (tanh_fb - tanh_y) + hpf_in - e;
                e -= residue / (-b0 * sech2(tanh_y) - 1.0);
                y0 = e;
                d0 = b0 * sech2(tanh_fb);
            }
            // Stage 2.
            let d1;
            if second_low {
                let tanh_x1 = sigmoid(y0, OTA2_BP);
                y1 = low(tanh_x1, self.z1, b1, a1, OTA2_BN);
                d1 = b1 * sech2(tanh_x1);
            } else {
                y1 = high(y0, self.x1, self.z1, b1, a1, OTA2_BN);
                d1 = 2.0;
            }
            // The resonance.
            let k_y1 = k * y1;
            res_out = res_func(RES_GAIN * k_y1, beta_exp) / RES_GAIN;
            let res_slope = res_deriv(k_y1, beta_exp);
            // Stage 3.
            let d2;
            if third_low {
                let tanh_x2 = sigmoid(res_out, OTA3_BP);
                y2 = low(tanh_x2, self.z2, b2, a2, OTA3_BN);
                d2 = b2 * sech2(tanh_x2);
            } else {
                y2 = high(res_out, self.x2, self.z2, b2, a2, OTA3_BN);
                d2 = 2.0;
            }
            let num = estimate - y2;
            let den = 1.0 - k * (res_slope * (d0 * (d1 * d2)));
            estimate -= num / den;
        }
        self.z0 = y0;
        self.x0 = x;
        self.z1 = y1;
        self.x1 = y0;
        self.z2 = y2;
        self.x2 = res_out;
        self.fb1 = self.fb;
        self.fb = estimate;
        coefficients.advance();
        OUT_GAIN
            * match setup.output {
                1 => y0,
                2 => y1,
                _ => estimate,
            }
    }
}

#[cfg(test)]
mod tests {
    use super::super::filter_unit::testing::{RATE, db, gain};
    use super::*;

    const CUTOFF: f32 = 1000.0;
    const MODES: [TriPoleMode; 4] =
        [TriPoleMode::LowLowLow, TriPoleMode::LowHighLow, TriPoleMode::HighLowHigh, TriPoleMode::HighHighHigh];

    fn controls(resonance: f32) -> Controls {
        Controls { hertz: CUTOFF, resonance, extra: 0.0 }
    }

    fn at(mode: TriPoleMode, output: usize, resonance: f32, f: f64) -> f64 {
        gain::<TriPoleState>(TriPoleSetup { mode, output }, controls(resonance), f, 0.01)
    }

    /// The level of the sine itself at `frequency` in what comes out, against what went in,
    /// leaving out whatever the filter sings by itself.
    fn tone(mode: TriPoleMode, output: usize, resonance: f32, frequency: f64, amplitude: f32) -> f64 {
        let setup = TriPoleSetup { mode, output };
        let mut unit = TriPoleState::default();
        let mut c = Coefficients::default();
        c.from_direct(TriPoleState::coefficients(&setup, controls(resonance), RATE));
        let n = 96_000;
        let (mut re, mut im) = (0.0, 0.0);
        for k in 0..n {
            let phase = std::f64::consts::TAU * frequency * k as f64 / f64::from(RATE);
            let y = f64::from(unit.step(&setup, &mut c, amplitude * phase.sin() as f32));
            if k >= n / 2 {
                re += y * phase.cos();
                im += y * phase.sin();
            }
        }
        2.0 * re.hypot(im) / (n / 2) as f64 / f64::from(amplitude)
    }

    /// The loudest of what it sings by itself, after a click, over the second of two seconds.
    fn rings(mode: TriPoleMode, resonance: f32) -> f32 {
        let setup = TriPoleSetup { mode, output: 3 };
        let mut unit = TriPoleState::default();
        let mut c = Coefficients::default();
        c.from_direct(TriPoleState::coefficients(&setup, controls(resonance), RATE));
        let mut loudest = 0.0f32;
        for k in 0..2 * 96_000 {
            let y = unit.step(&setup, &mut c, if k == 0 { 0.01 } else { 0.0 });
            assert!(y.is_finite(), "{mode:?}");
            if k > 96_000 {
                loudest = loudest.max(y.abs());
            }
        }
        loudest
    }

    #[test]
    fn low_low_low_falls_six_db_an_octave_more_a_stage() {
        // Between 4 and 8 kHz, well past the cutoff, each one-pole falls near 6 dB an octave.
        let fall = |output| {
            db(tone(TriPoleMode::LowLowLow, output, 0.0, 4000.0, 0.05))
                - db(tone(TriPoleMode::LowLowLow, output, 0.0, 8000.0, 0.05))
        };
        let falls: Vec<f64> = (1..=3).map(fall).collect();
        assert!((falls[0] - 6.0).abs() < 1.5, "{falls:?}");
        assert!((falls[1] - 12.0).abs() < 2.0, "{falls:?}");
        assert!((falls[2] - 18.0).abs() < 3.0, "{falls:?}");
    }

    #[test]
    fn high_high_high_rises_six_db_an_octave_a_stage_below_the_cutoff() {
        let rise = |output| {
            db(at(TriPoleMode::HighHighHigh, output, 0.0, 200.0))
                - db(at(TriPoleMode::HighHighHigh, output, 0.0, 100.0))
        };
        let rises: Vec<f64> = (1..=3).map(rise).collect();
        assert!((rises[0] - 6.0).abs() < 1.5, "{rises:?}");
        assert!((rises[1] - 12.0).abs() < 2.0, "{rises:?}");
        assert!((rises[2] - 18.0).abs() < 3.0, "{rises:?}");
        assert!(at(TriPoleMode::HighHighHigh, 3, 0.0, 10_000.0) > 10.0 * at(TriPoleMode::HighHighHigh, 3, 0.0, 100.0));
    }

    #[test]
    fn the_modes_with_a_low_pass_first_sing_by_themselves_as_surges_do() {
        // With the first and last stages low passes the loop sings quietly by itself even
        // without resonance, as Surge's does (heard below a high note's fundamental against
        // Surge XT itself); with high passes there it does not.
        for mode in [TriPoleMode::LowLowLow, TriPoleMode::LowHighLow] {
            for resonance in [0.0, 1.0] {
                let r = rings(mode, resonance);
                assert!(r > 0.01 && r < 1.0, "{mode:?} {resonance}: {r}");
            }
        }
        for mode in [TriPoleMode::HighLowHigh, TriPoleMode::HighHighHigh] {
            assert!(rings(mode, 0.0) < 1e-6, "{mode:?}");
            assert!(rings(mode, 1.0) < 0.01, "{mode:?}");
        }
    }

    #[test]
    fn resonance_raises_the_high_low_high_peak() {
        let peak = |resonance| {
            (0..18)
                .map(|step| at(TriPoleMode::HighLowHigh, 3, resonance, 250.0 * 2f64.powf(step as f64 / 6.0)))
                .fold(0.0, f64::max)
        };
        assert!(peak(0.3) > peak(0.0) * 1.5, "{} {}", peak(0.3), peak(0.0));
    }

    #[test]
    fn every_mode_and_output_passes_sound() {
        for mode in MODES {
            for output in 1..=3 {
                let g = (0..8).map(|o| tone(mode, output, 0.3, 100.0 * 2f64.powi(o), 0.1)).fold(0.0, f64::max);
                assert!(g > 0.05 && g.is_finite(), "{mode:?} {output}: {g}");
            }
        }
    }
}

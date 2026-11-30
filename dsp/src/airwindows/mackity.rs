//! Mackity, Airwindows' model of the drive and tone of a Mackie mixer's channel, ported from
//! Surge's copy (libs/airwindows/src/Mackity.h, Mackity.cpp, MackityProc.cpp; MIT, Chris
//! Johnson).
//!
//! ```text
//! x -= one-pole low pass of x at 0.001860867 / overallscale      a DC-blocking high pass
//! x = x (10 A)^2                                                 the in trim
//! x = biquad low pass at 19160 Hz, Q 0.4317 (x)
//! x = clamp(x, -1, 1); x -= x^5 0.1768                           the drive
//! x = biquad low pass at 19160 Hz, Q 1.1582 (x)
//! x -= one-pole low pass of x at 0.000287496 / overallscale
//! x = x B                                                        the out pad
//! ```
//!
//! Its parameters are from 0 to 1, as the plugin's percent; the in trim's gain is `(10 A)^2`, so
//! its default of 0.1 is unity and 1 is a gain of 100. The plugin has no dither in the path
//! Surge uses.
//!
//! Tested here (a quiet tone passes nearly untouched at the defaults, a loud one is held within
//! the curve's peak, and the out pad scales it) and with every Airwindows kind in
//! testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "mackity",
    name: "Mackity",
    title: "Mackity",
    category: "airwindows/saturation",
    order: 353,
    about: "Airwindows' Mackity, ported directly from Surge XT. It's the sound of an overdriven Mackie mixer channel: a warm, slightly dark saturation. It rounds off peaks with a gentle fifth-power curve, which sits between two soft high-frequency roll-offs. Turn up in trim to drive it harder.",
    parameters: &[
        Parameter::plain(
            "in trim",
            0.1,
            "How hard the channel is driven, from 0 to 1. The gain is (10 times this value) squared, so 0.1 is unity gain and 1 is a gain of 100.",
        ),
        Parameter::plain("out pad", 1.0, "The output level, as a gain from 0 to 1."),
    ],
    flush_denormals: false,
    make: |rate| Box::new(Mackity::new(rate)),
    memory: |_| size_of::<Mackity>(),
};

/// The plugin's state, in its names.
pub struct Mackity {
    sample_rate: f64,
    a: f32,
    b: f32,
    iir_sample_al: f64,
    iir_sample_bl: f64,
    iir_sample_ar: f64,
    iir_sample_br: f64,
    biquad_a: [f64; 15],
    biquad_b: [f64; 15],
    // What `begin` works out for the loop.
    in_trim: f64,
    out_pad: f64,
    iir_amount_a: f64,
    iir_amount_b: f64,
}

impl Mackity {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.1,
            b: 1.0,
            iir_sample_al: 0.0,
            iir_sample_bl: 0.0,
            iir_sample_ar: 0.0,
            iir_sample_br: 0.0,
            biquad_a: [0.0; 15],
            biquad_b: [0.0; 15],
            in_trim: 1.0,
            out_pad: 1.0,
            iir_amount_a: 0.0,
            iir_amount_b: 0.0,
        }
    }
}

/// A low pass's coefficients into `biquad[2..7]`, from its frequency `biquad[0]` and Q
/// `biquad[1]`, as the plugin works them out.
pub(super) fn lowpass(biquad: &mut [f64; 15]) {
    let k = libm::tan(std::f64::consts::PI * biquad[0]);
    let norm = 1.0 / (1.0 + k / biquad[1] + k * k);
    biquad[2] = k * k * norm;
    biquad[3] = 2.0 * biquad[2];
    biquad[4] = biquad[2];
    biquad[5] = 2.0 * (k * k - 1.0) * norm;
    biquad[6] = (1.0 - k / biquad[1] + k * k) * norm;
}

/// One sample through a biquad, direct form 1, its left (`at` 7) or right (`at` 11) history.
#[inline(always)]
pub(super) fn biquad(b: &mut [f64; 15], at: usize, x: f64) -> f64 {
    let out = b[2] * x + b[3] * b[at] + b[4] * b[at + 1] - b[5] * b[at + 2] - b[6] * b[at + 3];
    b[at + 1] = b[at];
    b[at] = x;
    b[at + 3] = b[at + 2];
    b[at + 2] = out;
    out
}

/// A one-pole low pass of `x`, taken from it.
#[inline(always)]
pub(super) fn high_pass(iir: &mut f64, amount: f64, x: f64) -> f64 {
    if iir.abs() < 1.18e-37 {
        *iir = 0.0;
    }
    *iir = (*iir * (1.0 - amount)) + (x * amount);
    x - *iir
}

/// The drive: held within 1, less its fifth power.
#[inline(always)]
pub(super) fn drive(mut x: f64) -> f64 {
    if x > 1.0 {
        x = 1.0;
    }
    if x < -1.0 {
        x = -1.0;
    }
    x - libm::pow(x, 5.0) * 0.1768
}

impl Effect for Mackity {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let overallscale = common::overallscale(self.sample_rate);
        let mut in_trim = f64::from(self.a) * 10.0;
        self.out_pad = f64::from(self.b);
        in_trim *= in_trim;
        self.in_trim = in_trim;
        self.iir_amount_a = 0.001860867 / overallscale;
        self.iir_amount_b = 0.000287496 / overallscale;
        self.biquad_a[0] = 19160.0 / self.sample_rate;
        self.biquad_b[0] = self.biquad_a[0];
        self.biquad_a[1] = 0.431684981684982;
        self.biquad_b[1] = 1.1582298;
        lowpass(&mut self.biquad_a);
        lowpass(&mut self.biquad_b);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        input_l = high_pass(&mut self.iir_sample_al, self.iir_amount_a, input_l);
        input_r = high_pass(&mut self.iir_sample_ar, self.iir_amount_a, input_r);
        if self.in_trim != 1.0 {
            input_l *= self.in_trim;
            input_r *= self.in_trim;
        }
        input_l = biquad(&mut self.biquad_a, 7, input_l);
        input_r = biquad(&mut self.biquad_a, 11, input_r);
        input_l = drive(input_l);
        input_r = drive(input_r);
        input_l = biquad(&mut self.biquad_b, 7, input_l);
        input_r = biquad(&mut self.biquad_b, 11, input_r);
        input_l = high_pass(&mut self.iir_sample_bl, self.iir_amount_b, input_l);
        input_r = high_pass(&mut self.iir_sample_br, self.iir_amount_b, input_r);
        if self.out_pad != 1.0 {
            input_l *= self.out_pad;
            input_r *= self.out_pad;
        }
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b) = (self.a, self.b);
        *self = Self::new(self.sample_rate);
        (self.a, self.b) = (a, b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The peak and RMS of a 1 kHz sine of `amplitude` through it, over its last half second.
    fn through(effect: &mut Mackity, amplitude: f32) -> (f32, f64) {
        let n = 48_000;
        let mut peak = 0.0f32;
        let mut sum = 0.0;
        for t in 0..n {
            if t % 4 == 0 {
                effect.begin();
            }
            let x = amplitude * libm::sinf(t as f32 * 2.0 * std::f32::consts::PI * 1000.0 / 48_000.0);
            let out = effect.sample(x, x)[0];
            if t >= n / 2 {
                peak = peak.max(out.abs());
                sum += f64::from(out).powi(2);
            }
        }
        (peak, (sum / (n / 2) as f64).sqrt())
    }

    #[test]
    fn a_quiet_tone_passes_and_a_loud_one_is_held() {
        let (_, rms) = through(&mut Mackity::new(48_000.0), 0.01);
        assert!((rms / (0.01 / 2f64.sqrt()) - 1.0).abs() < 0.02, "{rms}");
        // Driven a hundredfold, it is held near the curve's peak, 1 - 0.1768, but for the second
        // low pass's ringing on the edges the drive makes.
        let mut driven = Mackity::new(48_000.0);
        driven.set(0, 1.0);
        let (peak, _) = through(&mut driven, 0.5);
        assert!(peak < 1.3 && peak > 0.7, "{peak}");
        // And the out pad scales it.
        let mut padded = Mackity::new(48_000.0);
        padded.set(1, 0.5);
        let (_, half) = through(&mut padded, 0.01);
        assert!((half / rms - 0.5).abs() < 1e-3, "{half} {rms}");
    }
}

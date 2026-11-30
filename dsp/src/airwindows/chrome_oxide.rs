//! Chrome Oxide, Airwindows' crunchy, noisy chrome tape, ported from Surge's copy
//! (libs/airwindows/src/ChromeOxide.h, ChromeOxide.cpp, ChromeOxideProc.cpp; MIT, Chris
//! Johnson).
//!
//! The sound is split by alternating one-pole filters into its highs and its bass. The highs are
//! smeared back in time by a random amount every sample, a flutter that reads between the last
//! few samples where the noise and bias put it, and then saturated hard by a sine; the bass is
//! overdriven by a cubic and filtered again. The two are summed.
//!
//! ```text
//! intensity = 0.9 + A^2; bias = B / 1.3158
//! amount = (1 - intensity / (10 + 4 bias))^2 / overallscale
//! past intensity 1: drive x by intensity^2, the bass trimmed by as much, the highs raised by
//!     (intensity + 1) / 2, and the bass overdriven by x |x|^2 (intensity - 1)^2
//! high = x less a one-pole low pass at amount (two of them in turn)
//! high = high read back randy samples, randy = bias overallscale + rand() / RAND_MAX
//!     intensity / (1 + bias) overallscale, between the last five
//! high = sin(min(|high| (80 intensity + 1), pi / 2)) / (80 intensity + 1), with its sign
//! out = high + one-pole low pass of the overdriven bass
//! ```
//!
//! Both parameters are from 0 to 1, as the plugin's percent. Its dither steps one random state
//! (seeded 17, as the plugin seeds it) for the left and again for the right.
//!
//! Where it differs from the plugin: the plugin draws its flutter from C's rand(), whose state is
//! shared by everything in the process that calls it, so no two runs of Surge give the same
//! flutter. The port draws it from its own copy of Windows' rand() (deck_wrecka.rs's `Rand`, the
//! same numbers and distribution), so that it is the same every time.
//!
//! Tested here (a quiet low tone comes through the bass path at its gain, and each channel's flutter
//! is its own) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::deck_wrecka::Rand;
use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "chrome oxide",
    name: "Chrome Oxide",
    title: "Chrome Oxide",
    category: "airwindows/tape",
    order: 460,
    about: "Airwindows' Chrome Oxide, ported directly from Surge XT. It's the sound of cheap chrome cassette tape pushed too hard: crunchy, noisy, fluttering highs over a fat, overdriven bass. Intensity drives it, and bias shifts the flutter and noise.",
    parameters: &[
        Parameter::plain("intensity", 0.5, "How hard the tape is driven, from 0 (fairly clean) to 1 (crushed)."),
        Parameter::plain(
            "bias",
            0.5,
            "How far the highs are smeared back in time and how noisy they are, from 0 to 1.",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(ChromeOxide::new(rate)),
    memory: |_| size_of::<ChromeOxide>(),
};

/// One channel's state, in the plugin's names (each with L or R).
#[derive(Clone, Copy, Default)]
struct Channel {
    iir_sample_a: f64,
    iir_sample_b: f64,
    iir_sample_c: f64,
    iir_sample_d: f64,
    second_sample: f64,
    third_sample: f64,
    fourth_sample: f64,
    fifth_sample: f64,
}

/// The plugin's state, in its names.
pub struct ChromeOxide {
    sample_rate: f64,
    a: f32,
    b: f32,
    l: Channel,
    r: Channel,
    flip: bool,
    fpd: u32,
    rand: Rand,
    // What `begin` works out for the loop.
    bias: f64,
    iir_amount: f64,
    treble_gain_trim: f64,
    indrive: f64,
    density_a: f64,
    noise: f64,
    bass_gain_trim: f64,
    glitch: f64,
}

impl ChromeOxide {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.5,
            b: 0.5,
            l: Channel::default(),
            r: Channel::default(),
            flip: false,
            fpd: 17,
            rand: Rand::new(),
            bias: 0.0,
            iir_amount: 0.0,
            treble_gain_trim: 1.0,
            indrive: 1.0,
            density_a: 1.0,
            noise: 0.0,
            bass_gain_trim: 1.0,
            glitch: 0.0,
        }
    }

    /// The two filters, the bass's overdrive, and the flutter and saturation of the highs, in one
    /// channel; the flip is the sample's.
    #[inline(always)]
    fn channel(&mut self, right: bool, input: f64, randy: f64) -> f64 {
        let flip = self.flip;
        let (iir_amount, glitch, density_a) = (self.iir_amount, self.glitch, self.density_a);
        let ch = if right { &mut self.r } else { &mut self.l };
        let mut input = input * self.indrive;
        let mut bass = input;
        let iir = if flip { &mut ch.iir_sample_a } else { &mut ch.iir_sample_b };
        *iir = (*iir * (1.0 - iir_amount)) + (input * iir_amount);
        input -= *iir;
        bass -= input * (input.abs() * glitch) * (input.abs() * glitch);
        let iir = if flip { &mut ch.iir_sample_c } else { &mut ch.iir_sample_d };
        *iir = (*iir * (1.0 - iir_amount)) + (bass * iir_amount);
        bass = *iir;

        let mut bridgerectifier = input;
        if (0.0..1.0).contains(&randy) {
            bridgerectifier = (input * randy) + (ch.second_sample * (1.0 - randy));
        }
        if (1.0..2.0).contains(&randy) {
            bridgerectifier = (ch.second_sample * (randy - 1.0)) + (ch.third_sample * (2.0 - randy));
        }
        if (2.0..3.0).contains(&randy) {
            bridgerectifier = (ch.third_sample * (randy - 2.0)) + (ch.fourth_sample * (3.0 - randy));
        }
        if (3.0..4.0).contains(&randy) {
            bridgerectifier = (ch.fourth_sample * (randy - 3.0)) + (ch.fifth_sample * (4.0 - randy));
        }
        ch.fifth_sample = ch.fourth_sample;
        ch.fourth_sample = ch.third_sample;
        ch.third_sample = ch.second_sample;
        ch.second_sample = input;
        input = bridgerectifier;

        let mut bridgerectifier = input.abs() * density_a;
        if bridgerectifier > 1.57079633 {
            bridgerectifier = 1.57079633;
        }
        bridgerectifier = libm::sin(bridgerectifier);
        input = if input > 0.0 { bridgerectifier / density_a } else { -bridgerectifier / density_a };
        input *= self.treble_gain_trim;
        bass *= self.bass_gain_trim;
        input + bass
    }
}

impl Effect for ChromeOxide {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let overallscale = common::overallscale(self.sample_rate);
        let mut bias = f64::from(self.b) / 1.31578947368421;
        let intensity = 0.9 + libm::pow(f64::from(self.a), 2.0);
        self.iir_amount = libm::pow(1.0 - (intensity / (10.0 + (bias * 4.0))), 2.0) / overallscale;
        let mut treble_gain_trim = 1.0;
        let mut indrive = 1.0;
        self.density_a = (intensity * 80.0) + 1.0;
        let mut noise = intensity / (1.0 + bias);
        let mut bass_gain_trim = 1.0;
        let mut glitch = 0.0;
        bias *= overallscale;
        noise *= overallscale;
        if intensity > 1.0 {
            glitch = intensity - 1.0;
            indrive = intensity * intensity;
            bass_gain_trim /= intensity * intensity;
            treble_gain_trim = (intensity + 1.0) / 2.0;
        }
        self.bias = bias;
        self.noise = noise;
        self.treble_gain_trim = treble_gain_trim;
        self.indrive = indrive;
        self.bass_gain_trim = bass_gain_trim;
        self.glitch = glitch;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        if input_l.abs() < 1.18e-37 {
            input_l = f64::from(self.fpd) * 1.18e-37;
        }
        if input_r.abs() < 1.18e-37 {
            input_r = f64::from(self.fpd) * 1.18e-37;
        }
        // The plugin runs both channels' filters, then flips, then draws the left's flutter and
        // the right's; the channels share nothing else, so one after the other is the same.
        let randy_l = self.bias + (self.rand.unit() * self.noise);
        let randy_r = self.bias + (self.rand.unit() * self.noise);
        input_l = self.channel(false, input_l, randy_l);
        input_r = self.channel(true, input_r, randy_r);
        self.flip = !self.flip;
        input_l = common::stepped_dither(input_l, &mut self.fpd);
        input_r = common::stepped_dither(input_r, &mut self.fpd);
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

    fn run(effect: &mut ChromeOxide, amplitude: f32, hz: f32, n: usize) -> Vec<[f32; 2]> {
        (0..n)
            .map(|t| {
                if t % 4 == 0 {
                    effect.begin();
                }
                let x = amplitude * libm::sinf(t as f32 * 2.0 * std::f32::consts::PI * hz / 44_100.0);
                effect.sample(x, x)
            })
            .collect()
    }

    #[test]
    fn a_quiet_low_tone_comes_through_the_bass_path() {
        // At intensity 0 (0.9, under 1, so no drive), a quiet 20 Hz tone is nearly all bass,
        // through two one-poles at unity gain.
        let mut effect = ChromeOxide::new(44_100.0);
        effect.set(0, 0.0);
        let out = run(&mut effect, 0.01, 20.0, 88_200);
        let rms = (out[44_100..].iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>() / 44_100.0).sqrt();
        assert!((rms / (0.01 / 2f64.sqrt()) - 1.0).abs() < 0.1, "{rms}");
    }

    #[test]
    fn each_channels_flutter_is_its_own() {
        // The same sound in both channels comes out different, each read back by its own draw;
        // quiet, so that the sine does not clip both to the same ceiling.
        let mut effect = ChromeOxide::new(44_100.0);
        let out = run(&mut effect, 0.002, 3000.0, 4410);
        assert!(out.iter().all(|s| s[0].is_finite() && s[1].is_finite()));
        assert!(out.iter().filter(|s| s[0] != s[1]).count() > 4000);
    }
}

//! Vari-Mu, Airwindows' compressor in the manner of a valve vari-mu (VariMu), ported from Surge's
//! copy (libs/airwindows/src/VariMu.h, VariMu.cpp, VariMuProc.cpp; MIT, Chris Johnson).
//!
//! Each channel looks at the square of the smaller of this sample and the last (squaring makes
//! the response grow faster than the level, as a vari-mu valve's does), and runs two gains on
//! it, taken on alternate samples, each chasing `threshold / level` at a speed that follows the
//! level. The gain applied is the average of the gain and its square, which bends it softly, and
//! the sound is gained up before by the threshold's makeup.
//!
//! ```text
//! threshold = 1.001 - (1 - (1 - A)^3)
//! makeup = sqrt((sqrt(1/threshold) + sqrt(sqrt(1/threshold))) / 2);  out = sqrt(makeup) C
//! release = (1.15 - B)^5 32768 / overallscale;  fastest = sqrt(release)
//! level = (|x| > |last| ? last : x)^2
//! y = x makeup (gain + gain^2) / 2, times out where below 1, then the mix
//! ```
//!
//! Its parameters are from 0 to 1: amount, speed, output (a gain, which the plugin shows in dB as
//! `20 log10(C)`, though it is multiplied by the makeup's square root as well), and mix.
//!
//! As the plugin has it, its rate is taken as twice the sample rate over 44.1 kHz (its
//! `overallscale` starts at 2), which halves its release from what the formula says.
//!
//! Tested here (at no amount a quiet sound is nearly itself, a loud one pulls the gain down)
//! and with every Airwindows kind in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "vari-mu",
    name: "Vari-Mu",
    title: "Vari-Mu",
    category: "airwindows/dynamics",
    order: 130,
    about: "Airwindows' Vari-Mu, ported directly from Surge XT. It's a compressor in the style of a valve vari-mu. Its gain reduction grows faster than the level does, so it is gentle on quiet sound and firm on loud peaks. It's smooth and musical, for buses, vocals, and mastering.",
    parameters: &[
        Parameter::plain("amount", 0.0, "How hard it compresses, from 0 (no change) to 1."),
        Parameter::plain("speed", 0.5, "How fast it releases, from 0 (slow) to 1 (fast)."),
        Parameter::plain(
            "output",
            1.0,
            "The output level, as a gain from 0 to 1. In dB it is 20 log10 of the value, so 1 is 0 dB.",
        ),
        Parameter::plain(
            "mix",
            1.0,
            "How much of the effect is in the output compared with the dry sound, from 0 to 1.",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(VariMu::new(rate)),
    memory: |_| size_of::<VariMu>(),
};

/// One channel's state, in the plugin's names (without their L and R).
#[derive(Clone, Copy)]
struct Channel {
    mu_vary: f64,
    mu_attack: f64,
    mu_new_speed: f64,
    mu_speed_a: f64,
    mu_speed_b: f64,
    mu_coefficient_a: f64,
    mu_coefficient_b: f64,
    previous: f64,
}

const CHANNEL: Channel = Channel {
    mu_vary: 1.0,
    mu_attack: 0.0,
    mu_new_speed: 0.0,
    mu_speed_a: 10000.0,
    mu_speed_b: 10000.0,
    mu_coefficient_a: 1.0,
    mu_coefficient_b: 1.0,
    previous: 0.0,
};

/// The plugin's state, in its names.
pub struct VariMu {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    left: Channel,
    right: Channel,
    flip: bool,
    // What `begin` works out for the loop.
    threshold: f64,
    mu_makeup_gain: f64,
    release: f64,
    fastest: f64,
    output: f64,
    wet: f64,
}

impl VariMu {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.0,
            b: 0.5,
            c: 1.0,
            d: 1.0,
            left: CHANNEL,
            right: CHANNEL,
            flip: false,
            threshold: 1.0,
            mu_makeup_gain: 1.0,
            release: 0.0,
            fastest: 0.0,
            output: 1.0,
            wet: 1.0,
        }
    }
}

/// One channel's sample: its level, its gain stepped, and the sample gained.
#[inline(always)]
fn compress(c: &mut Channel, input: f64, flip: bool, s: &VariMu) -> f64 {
    let squared = if input.abs() > c.previous.abs() { c.previous * c.previous } else { input * input };
    c.previous = input;
    let sample = input * s.mu_makeup_gain;
    let threshold = s.threshold;
    let (speed, coefficient) =
        if flip { (&mut c.mu_speed_a, &mut c.mu_coefficient_a) } else { (&mut c.mu_speed_b, &mut c.mu_coefficient_b) };
    if squared.abs() > threshold {
        c.mu_vary = threshold / squared.abs();
        c.mu_attack = libm::sqrt(speed.abs());
        *coefficient *= c.mu_attack - 1.0;
        if c.mu_vary < threshold {
            *coefficient += threshold;
        } else {
            *coefficient += c.mu_vary;
        }
        *coefficient /= c.mu_attack;
    } else {
        *coefficient *= (*speed * *speed) - 1.0;
        *coefficient += 1.0;
        *coefficient /= *speed * *speed;
    }
    c.mu_new_speed = *speed * (*speed - 1.0);
    c.mu_new_speed = c.mu_new_speed + (squared * s.release).abs() + s.fastest;
    *speed = c.mu_new_speed / *speed;
    let gain = (*coefficient + libm::pow(*coefficient, 2.0)) / 2.0;
    sample * gain
}

impl Effect for VariMu {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            3 => self.d = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        // The plugin's overallscale starts at 2.
        let mut overallscale = 2.0;
        overallscale /= 44100.0;
        overallscale *= self.sample_rate;
        let a = f64::from(self.a);
        self.threshold = 1.001 - (1.0 - libm::pow(1.0 - a, 3.0));
        let mut mu_makeup_gain = libm::sqrt(1.0 / self.threshold);
        mu_makeup_gain = (mu_makeup_gain + libm::sqrt(mu_makeup_gain)) / 2.0;
        mu_makeup_gain = libm::sqrt(mu_makeup_gain);
        self.mu_makeup_gain = mu_makeup_gain;
        let out_gain = libm::sqrt(mu_makeup_gain);
        let mut release = libm::pow(1.15 - f64::from(self.b), 5.0) * 32768.0;
        release /= overallscale;
        self.release = release;
        self.fastest = libm::sqrt(release);
        self.output = out_gain * f64::from(self.c);
        self.wet = f64::from(self.d);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let dry_sample_l = f64::from(left);
        let dry_sample_r = f64::from(right);
        let flip = self.flip;
        let mut left_channel = self.left;
        let mut right_channel = self.right;
        let mut input_l = compress(&mut left_channel, dry_sample_l, flip, self);
        let mut input_r = compress(&mut right_channel, dry_sample_r, flip, self);
        self.left = left_channel;
        self.right = right_channel;
        self.flip = !self.flip;
        if self.output < 1.0 {
            input_l *= self.output;
            input_r *= self.output;
        }
        if self.wet < 1.0 {
            input_l = (dry_sample_l * (1.0 - self.wet)) + (input_l * self.wet);
            input_r = (dry_sample_r * (1.0 - self.wet)) + (input_r * self.wet);
        }
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d) = (self.a, self.b, self.c, self.d);
        *self = Self::new(self.sample_rate);
        (self.a, self.b, self.c, self.d) = (a, b, c, d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut VariMu, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
        (0..n)
            .map(|t| {
                if t % 4 == 0 {
                    effect.begin();
                }
                let x = input(t);
                effect.sample(x, -x)
            })
            .collect()
    }

    #[test]
    fn a_quiet_sound_is_nearly_itself_and_a_loud_one_pulls_the_gain_down() {
        // At no amount the threshold is 1.001: a sound under 1 is gained by the makeup alone,
        // and by its square root as the output.
        let x = |t: usize| 0.5 * libm::sinf(t as f32 * 0.02);
        let mut vari = VariMu::new(44_100.0);
        let out = run(&mut vari, x, 5000);
        let makeup = libm::sqrt((libm::sqrt(1.0 / 1.001) + libm::sqrt(libm::sqrt(1.0 / 1.001))) / 2.0);
        for (t, s) in out.iter().enumerate() {
            assert!((f64::from(s[0]) - f64::from(x(t)) * makeup * libm::sqrt(makeup)).abs() < 1e-6, "{t}");
        }
        let mut vari = VariMu::new(44_100.0);
        vari.set(0, 1.0);
        run(&mut vari, x, 20_000);
        assert!(vari.left.mu_coefficient_a < 0.5 && vari.left.mu_coefficient_b < 0.5);
    }
}

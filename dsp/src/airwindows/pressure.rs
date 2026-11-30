//! Pressure, Airwindows' fast, linked stereo compressor in the manner of a vari-mu (Pressure4),
//! ported from Surge's copy (libs/airwindows/src/Pressure4.h, Pressure4.cpp, Pressure4Proc.cpp;
//! MIT, Chris Johnson).
//!
//! The louder of the two channels drives one gain for both, which chases `threshold / level` at
//! a speed that itself follows the level (fast when loud, slowing as it settles), and lets go
//! towards 1 when the sound is below the threshold. Mewiness bends that gain: towards its
//! square, which clamps harder and sounds more aggressive, or towards its square root, gentler.
//! The sound, gained up by the inverse of the threshold, is multiplied by the gain, set to the
//! output level, and rounded off by a sine clip, which holds it under 1.
//!
//! ```text
//! threshold = 1 - 0.95 A;  makeup = 1 / threshold
//! release = (1.28 - B)^5 32768 / overallscale;  fastest = sqrt(release)
//! level = max(|L|, |R|) makeup
//! gain = chases threshold / level above the threshold, 1 below, at a speed following level
//! m = 2 C - 1: coefficient = gain^2 |m| + gain (1 - |m|) where m >= 0, sqrt(gain) |m| + ... else
//! y = sin(min(|x makeup coefficient output|, pi/2)), with x's sign (1 past pi/2)
//! ```
//!
//! Its parameters are from 0 to 1: amount, reaction speed, mewiness (shown by the plugin as -100
//! to 100 %), and output (a gain, which the plugin shows in dB as `20 log10(D)`).
//!
//! As the plugin has it, it has two sets of gain and speed, A and B, but never turns from B to A
//! (its `flip` starts false and is never changed), so only B is heard.
//!
//! Tested here (at no amount a quiet sound comes through the sine clip alone, and a loud one is
//! held down) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "pressure",
    name: "Pressure",
    title: "Pressure",
    category: "airwindows/dynamics",
    order: 100,
    about: "Airwindows' Pressure, ported directly from Surge XT. It's a fast, aggressive stereo compressor in the style of a vari-mu, with its two channels linked and a sine clipper after it. Mewiness turns it from smooth and gentle to clamping and in-your-face. Use it for anything from bus glue to a slammed room.",
    parameters: &[
        Parameter::plain("amount", 0.0, "How hard it compresses, from 0 (no change) to 1 (slammed)."),
        Parameter::plain(
            "reaction speed",
            0.2,
            "How quickly it releases, from 0 (slow and smooth) to 1 (fast and pumping).",
        ),
        Parameter::plain(
            "mewiness",
            1.0,
            "The character of the compression: 0 is gentle and soft, 0.5 is plain, and 1 is clamping and aggressive.",
        ),
        Parameter::plain(
            "output",
            1.0,
            "The output level before the clip, as a gain from 0 to 1. In dB it is 20 log10 of the value, so 1 is 0 dB.",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(Pressure::new(rate)),
    memory: |_| size_of::<Pressure>(),
};

/// The plugin's state, in its names.
pub struct Pressure {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    mu_vary: f64,
    mu_attack: f64,
    mu_new_speed: f64,
    mu_speed_a: f64,
    mu_speed_b: f64,
    mu_coefficient_a: f64,
    mu_coefficient_b: f64,
    flip: bool,
    // What `begin` works out for the loop.
    threshold: f64,
    mu_makeup_gain: f64,
    release: f64,
    fastest: f64,
    mewiness: f64,
    unmewiness: f64,
    output_gain: f64,
    positivemu: bool,
}

impl Pressure {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.0,
            b: 0.2,
            c: 1.0,
            d: 1.0,
            mu_vary: 1.0,
            mu_attack: 0.0,
            mu_new_speed: 0.0,
            mu_speed_a: 10000.0,
            mu_speed_b: 10000.0,
            mu_coefficient_a: 1.0,
            mu_coefficient_b: 1.0,
            flip: false,
            threshold: 1.0,
            mu_makeup_gain: 1.0,
            release: 0.0,
            fastest: 0.0,
            mewiness: 1.0,
            unmewiness: 0.0,
            output_gain: 1.0,
            positivemu: true,
        }
    }
}

/// The plugin's sine clip: `sin|x|` up to pi/2, 1 past it, with x's sign.
#[inline(always)]
fn clip(x: f64) -> f64 {
    let mut bridgerectifier = x.abs();
    if bridgerectifier > 1.57079633 {
        bridgerectifier = 1.0;
    } else {
        bridgerectifier = libm::sin(bridgerectifier);
    }
    if x > 0.0 { bridgerectifier } else { -bridgerectifier }
}

impl Effect for Pressure {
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
        let overallscale = common::overallscale(self.sample_rate);
        let (a, b, c) = (f64::from(self.a), f64::from(self.b), f64::from(self.c));
        self.threshold = 1.0 - (a * 0.95);
        self.mu_makeup_gain = 1.0 / self.threshold;
        let mut release = libm::pow(1.28 - b, 5.0) * 32768.0;
        release /= overallscale;
        self.release = release;
        self.fastest = libm::sqrt(release);
        let mut mewiness = (c * 2.0) - 1.0;
        if mewiness >= 0.0 {
            self.positivemu = true;
        } else {
            self.positivemu = false;
            mewiness = -mewiness;
        }
        self.mewiness = mewiness;
        self.unmewiness = 1.0 - mewiness;
        self.output_gain = f64::from(self.d);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left) * self.mu_makeup_gain;
        let mut input_r = f64::from(right) * self.mu_makeup_gain;
        let mut input_sense = input_l.abs();
        if input_r.abs() > input_sense {
            input_sense = input_r.abs();
        }
        let threshold = self.threshold;
        let (speed, coefficient) = if self.flip {
            (&mut self.mu_speed_a, &mut self.mu_coefficient_a)
        } else {
            (&mut self.mu_speed_b, &mut self.mu_coefficient_b)
        };
        if input_sense > threshold {
            self.mu_vary = threshold / input_sense;
            self.mu_attack = libm::sqrt(speed.abs());
            *coefficient *= self.mu_attack - 1.0;
            if self.mu_vary < threshold {
                *coefficient += threshold;
            } else {
                *coefficient += self.mu_vary;
            }
            *coefficient /= self.mu_attack;
        } else {
            *coefficient *= (*speed * *speed) - 1.0;
            *coefficient += 1.0;
            *coefficient /= *speed * *speed;
        }
        self.mu_new_speed = *speed * (*speed - 1.0);
        self.mu_new_speed = self.mu_new_speed + (input_sense * self.release).abs() + self.fastest;
        *speed = self.mu_new_speed / *speed;

        let mu = *coefficient;
        let mut gain = if self.positivemu { libm::pow(mu, 2.0) } else { libm::sqrt(mu) };
        gain = (gain * self.mewiness) + (mu * self.unmewiness);
        input_l *= gain;
        input_r *= gain;
        if self.output_gain != 1.0 {
            input_l *= self.output_gain;
            input_r *= self.output_gain;
        }
        [clip(input_l) as f32, clip(input_r) as f32]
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

    fn run(effect: &mut Pressure, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn a_quiet_sound_meets_only_the_clip_and_a_loud_one_is_held_down() {
        // At no amount the threshold is 1: a sound under it comes through the sine clip alone.
        let x = |t: usize| 0.5 * libm::sinf(t as f32 * 0.02);
        let mut pressure = Pressure::new(44_100.0);
        for (t, s) in run(&mut pressure, x, 5000).iter().enumerate() {
            assert!((s[0] - libm::sin(f64::from(x(t))) as f32).abs() < 1e-6, "{t}");
        }
        // At full amount the threshold is 0.05, and the gain falls to hold it there.
        let mut pressure = Pressure::new(44_100.0);
        pressure.set(0, 1.0);
        run(&mut pressure, x, 20_000);
        assert!(pressure.mu_coefficient_b < 0.2, "{}", pressure.mu_coefficient_b);
        assert_eq!(pressure.mu_coefficient_a, 1.0);
    }
}

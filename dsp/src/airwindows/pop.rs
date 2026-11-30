//! Pop, Airwindows' punchy, fast compressor with a thickening of its own, ported from Surge's copy
//! (libs/airwindows/src/Pop.h, Pop.cpp, PopProc.cpp; MIT, Chris Johnson).
//!
//! Each channel looks at the smallest of its last few samples (a cheap stand-in for the level
//! that ignores single spikes) and runs two compressors on it, taken on alternate samples, each
//! a gain that chases `threshold / level` at a speed that itself follows the level. The gain,
//! squared, multiplies the sound, which then goes into a soft curve, `sin(x |x|) / |x|`, blended
//! by the same gain; and the gain sets how much of the next sample is mixed with one from a
//! delay of about 33 ms, which thickens the sound when it is compressed hard.
//!
//! ```text
//! threshold = 1.001 - (1 - (1 - A)^5);  makeup = sqrt(1 / threshold)
//! release = (100000 A + 300000) / overallscale;  fastest = sqrt(release)
//! level = the lowest of the last six samples, nearly
//! coefficient = 0.023 A^2 + gain^2
//! y = x makeup coefficient, then blended with the curve by coefficient
//! ```
//!
//! Its parameters are from 0 to 1: amount, output (a gain, which the plugin shows in dB as
//! `20 log10(B)`), and mix.
//!
//! Where it differs from the plugin: its delay lines are cleared whole, where the constructor
//! clears all but the last sample of each (which is never reached).
//!
//! Tested here (silence stays silence, and no mix is the dry sound) and with every Airwindows
//! kind in testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter};

/// The length of each channel's delay line.
const LENGTH: usize = 10001;

pub const INFO: Info = Info {
    key: "pop",
    name: "Pop",
    title: "Pop",
    category: "airwindows/dynamics",
    order: 90,
    about: "Airwindows' Pop, ported directly from Surge XT. It's a fast, aggressive compressor that makes drums and percussive sounds stand out. It blends in a short delay as it compresses, which thickens the sound. One control sets how hard it works, from a gentle boost to a squashed, punchy crack.",
    parameters: &[
        Parameter::plain("amount", 0.3, "How hard it compresses, from 0 (gentle) to 1 (squashed and punchy)."),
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
    make: |rate| Box::new(Pop::new(rate)),
    memory: |_| size_of::<Pop>() + 2 * LENGTH * size_of::<f64>(),
};

/// One channel's state, in the plugin's names (without their L and R).
struct Channel {
    mu_vary: f64,
    mu_attack: f64,
    mu_new_speed: f64,
    mu_speed_a: f64,
    mu_speed_b: f64,
    mu_coefficient_a: f64,
    mu_coefficient_b: f64,
    thicken: f64,
    previous: f64,
    previous2: f64,
    previous3: f64,
    previous4: f64,
    previous5: f64,
    d: Box<[f64]>,
}

impl Channel {
    /// As the constructor leaves it, but its delay line, which is empty.
    fn unbuffered() -> Self {
        Self {
            mu_vary: 1.0,
            mu_attack: 0.0,
            mu_new_speed: 0.0,
            mu_speed_a: 10000.0,
            mu_speed_b: 10000.0,
            mu_coefficient_a: 1.0,
            mu_coefficient_b: 1.0,
            thicken: 1.0,
            previous: 0.0,
            previous2: 0.0,
            previous3: 0.0,
            previous4: 0.0,
            previous5: 0.0,
            d: Box::default(),
        }
    }
}

/// What `begin` works out for the loop.
#[derive(Clone, Copy)]
struct Settings {
    high_gain_offset: f64,
    threshold: f64,
    mu_makeup_gain: f64,
    release: f64,
    maxdelay: i32,
    fastest: f64,
    output: f64,
    wet: f64,
}

/// The plugin's state, in its names.
pub struct Pop {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    left: Channel,
    right: Channel,
    delay: i32,
    flip: bool,
    settings: Settings,
}

impl Pop {
    pub fn new(sample_rate: f64) -> Self {
        let mut pop = Self::unbuffered(sample_rate);
        pop.left.d = common::zeros(LENGTH);
        pop.right.d = common::zeros(LENGTH);
        pop
    }

    fn unbuffered(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.3,
            b: 1.0,
            c: 1.0,
            left: Channel::unbuffered(),
            right: Channel::unbuffered(),
            delay: 0,
            flip: false,
            settings: Settings {
                high_gain_offset: 0.0,
                threshold: 1.0,
                mu_makeup_gain: 1.0,
                release: 0.0,
                maxdelay: 0,
                fastest: 0.0,
                output: 1.0,
                wet: 1.0,
            },
        }
    }
}

/// One of the two compressors, `speed` and `coefficient` (A's or B's), on `lowest`.
#[inline(always)]
fn compressor(c: &mut Channel, lowest: f64, s: &Settings, b: bool) {
    let (speed, coefficient) =
        if b { (&mut c.mu_speed_b, &mut c.mu_coefficient_b) } else { (&mut c.mu_speed_a, &mut c.mu_coefficient_a) };
    let threshold = s.threshold;
    if lowest.abs() > threshold {
        c.mu_vary = threshold / lowest.abs();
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
    c.mu_new_speed = c.mu_new_speed + (lowest * s.release).abs() + s.fastest;
    *speed = c.mu_new_speed / *speed;
}

/// One channel's sample, from where it is read back from the delay to the end of the curve.
#[inline(always)]
fn process(c: &mut Channel, input: f64, delay: usize, flip: bool, s: &Settings) -> f64 {
    let mut sample = (input * c.thicken) + (c.d[delay] * (1.0 - c.thicken));
    let mut lowest = sample;
    if sample.abs() > c.previous.abs() {
        lowest = c.previous;
    }
    if lowest.abs() > c.previous2.abs() {
        lowest = (lowest + c.previous2) / 1.99;
    }
    if lowest.abs() > c.previous3.abs() {
        lowest = (lowest + c.previous3) / 1.98;
    }
    if lowest.abs() > c.previous4.abs() {
        lowest = (lowest + c.previous4) / 1.97;
    }
    if lowest.abs() > c.previous5.abs() {
        lowest = (lowest + c.previous5) / 1.96;
    }
    c.previous5 = c.previous4;
    c.previous4 = c.previous3;
    c.previous3 = c.previous2;
    c.previous2 = c.previous;
    c.previous = sample;
    sample *= s.mu_makeup_gain;
    let mut punchiness = 0.95 - (sample * 0.08).abs();
    if punchiness < 0.65 {
        punchiness = 0.65;
    }
    compressor(c, lowest, s, !flip);
    let mut coefficient = s.high_gain_offset;
    if flip {
        coefficient += libm::pow(c.mu_coefficient_a, 2.0);
    } else {
        coefficient += libm::pow(c.mu_coefficient_b, 2.0);
    }
    sample *= coefficient;
    c.thicken = (coefficient / 5.0) + punchiness;
    c.thicken = (1.0 - s.wet) + (s.wet * c.thicken);
    curve(sample, coefficient)
}

/// The plugin's soft curve, `sin(x |x|) / |x|` held to `x` at most 1.2533 (where `x^2` is pi/2),
/// blended in by `1 - coefficient`.
#[inline(always)]
fn curve(sample: f64, coefficient: f64) -> f64 {
    let mut bridgerectifier = sample.abs();
    if bridgerectifier > 1.2533141373155 {
        bridgerectifier = 1.2533141373155;
    }
    bridgerectifier = libm::sin(bridgerectifier * bridgerectifier.abs())
        / (if bridgerectifier == 0.0 { 1.0 } else { bridgerectifier.abs() });
    if sample > 0.0 {
        (sample * coefficient) + (bridgerectifier * (1.0 - coefficient))
    } else {
        (sample * coefficient) - (bridgerectifier * (1.0 - coefficient))
    }
}

impl Effect for Pop {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let overallscale = common::overallscale(self.sample_rate);
        let a = f64::from(self.a);
        let threshold = 1.001 - (1.0 - libm::pow(1.0 - a, 5.0));
        let mut release = (a * 100000.0) + 300000.0;
        let mut maxdelay = (1450.0 * overallscale) as i32;
        if maxdelay > 9999 {
            maxdelay = 9999;
        }
        release /= overallscale;
        self.settings = Settings {
            high_gain_offset: libm::pow(a, 2.0) * 0.023,
            threshold,
            mu_makeup_gain: libm::sqrt(1.0 / threshold),
            release,
            maxdelay,
            fastest: libm::sqrt(release),
            output: f64::from(self.b),
            wet: f64::from(self.c),
        };
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let s = self.settings;
        let dry_sample_l = f64::from(left);
        let dry_sample_r = f64::from(right);
        let at = self.delay as usize;
        self.left.d[at] = dry_sample_l;
        self.right.d[at] = dry_sample_r;
        self.delay -= 1;
        if self.delay < 0 || self.delay > s.maxdelay {
            self.delay = s.maxdelay;
        }
        let at = self.delay as usize;
        let mut input_l = process(&mut self.left, dry_sample_l, at, self.flip, &s);
        let mut input_r = process(&mut self.right, dry_sample_r, at, self.flip, &s);
        self.flip = !self.flip;
        if s.output < 1.0 {
            input_l *= s.output;
            input_r *= s.output;
        }
        if s.wet < 1.0 {
            input_l = (dry_sample_l * (1.0 - s.wet)) + (input_l * s.wet);
            input_r = (dry_sample_r * (1.0 - s.wet)) + (input_r * s.wet);
        }
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered(self.sample_rate);
        std::mem::swap(&mut fresh.left.d, &mut self.left.d);
        std::mem::swap(&mut fresh.right.d, &mut self.right.d);
        fresh.left.d.fill(0.0);
        fresh.right.d.fill(0.0);
        (fresh.a, fresh.b, fresh.c) = (self.a, self.b, self.c);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut Pop, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn silence_stays_silent_and_no_mix_is_dry() {
        let mut pop = Pop::new(44_100.0);
        assert!(run(&mut pop, |_| 0.0, 5000).iter().all(|s| *s == [0.0, 0.0]));
        let mut pop = Pop::new(44_100.0);
        pop.set(0, 1.0);
        pop.set(2, 0.0);
        let x = |t: usize| 0.8 * libm::sinf(t as f32 * 0.05);
        for (t, s) in run(&mut pop, x, 5000).iter().enumerate() {
            assert_eq!(*s, [x(t), -x(t)]);
        }
    }

    #[test]
    fn a_loud_sound_pulls_the_gain_under_one_and_a_quiet_one_lets_it_rise_back() {
        let mut pop = Pop::new(44_100.0);
        pop.set(0, 0.5);
        run(&mut pop, |t| 0.9 * libm::sinf(t as f32 * 0.02), 20_000);
        assert!(pop.left.mu_coefficient_a < 0.9 && pop.left.mu_coefficient_b < 0.9);
        // Its release is slow, hundreds of thousands of samples, but it does rise back.
        let held = pop.left.mu_coefficient_a;
        run(&mut pop, |t| 0.001 * libm::sinf(t as f32 * 0.02), 200_000);
        assert!(pop.left.mu_coefficient_a > held + 0.1, "{held} {}", pop.left.mu_coefficient_a);
    }
}

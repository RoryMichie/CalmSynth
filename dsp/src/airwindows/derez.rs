//! DeRez, Airwindows' sample rate and bit depth reducer (DeRez2), ported from Surge's copy
//! (libs/airwindows/src/DeRez2.h, DeRez2.cpp, DeRez2Proc.cpp; MIT, Chris Johnson).
//!
//! The sample rate is lowered by holding a sample until a phase that steps by the rate passes 1,
//! the new held sample taken between the last input and this one at where the phase crossed,
//! and its edge softened. The bit depth is lowered by quantising in steps of a size set by the
//! resolution, in a mu-law space (256 levels' worth of logarithm) where the hardness leaves it.
//! The hardness crossfades between the plain and the mu-law forms of each step and puts one
//! sample of the dry sound into each of the held sample's edges.
//!
//! ```text
//! rate = min(A^3 + 0.0005, 1) / overallscale     both glide, 999 parts old to 1 new
//! step = (1 - B)^3 / 3                           no quantising while 0.0005 or less
//! soften = (1 + min(A^3 + 0.0005, 1)) / 2
//! encode(x) = sign(x) log(1 + 255 |x|) / log(256)      decode(x) its inverse
//! x = hard x + (1 - hard) encode(x);  quantise towards 0 by step;  x (1 - step)
//! x = hard x + (1 - hard) decode(x)
//! ```
//!
//! The quantising counts down by the step (or up, below 0) until it crosses 0, as the plugin
//! does, so that it is the same to the last bit. Its random state is seeded but never used.
//!
//! Surge flushes any input sample of 2e-15 or less to 0 before it (`Info::flush_denormals`).
//!
//! Tested here (at its defaults it is nearly the sound; at a low resolution the sound takes
//! only a few levels) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "derez",
    name: "DeRez",
    title: "DeRez",
    category: "airwindows/lo-fi",
    order: 160,
    about: "Airwindows' DeRez, ported directly from Surge XT. It's a bit crusher and sample rate reducer that is smooth rather than harsh. It can glide down to the gritty, aliased sound of early samplers and game consoles. Hardness chooses between a plain digital crunch and a softer, mu-law one.",
    parameters: &[
        Parameter::plain(
            "sample rate",
            1.0,
            "How high the reduced sample rate is, from 0 (a few hertz) to 1 (the host's sample rate).",
        ),
        Parameter::plain(
            "resolution",
            1.0,
            "How many levels each sample can have, from 0 (only a few) to 1 (unchanged).",
        ),
        Parameter::plain(
            "hardness",
            1.0,
            "How hard the steps are, from 0 (softened, mu-law steps) to 1 (plain digital steps).",
        ),
        Parameter::plain("mix", 1.0, "How much of the reduced sound is in the output, from 0 (dry) to 1."),
    ],
    flush_denormals: true,
    make: |rate| Box::new(DeRez::new(rate)),
    memory: |_| size_of::<DeRez>(),
};

/// The plugin's state, in its names.
pub struct DeRez {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    last_sample_l: f64,
    held_sample_l: f64,
    last_dry_sample_l: f64,
    last_output_sample_l: f64,
    last_sample_r: f64,
    held_sample_r: f64,
    last_dry_sample_r: f64,
    last_output_sample_r: f64,
    position: f64,
    increment_a: f64,
    increment_b: f64,
    // What `begin` works out for the loop.
    target_a: f64,
    target_b: f64,
    soften: f64,
    hard: f64,
    wet: f64,
}

impl DeRez {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 1.0,
            b: 1.0,
            c: 1.0,
            d: 1.0,
            last_sample_l: 0.0,
            held_sample_l: 0.0,
            last_dry_sample_l: 0.0,
            last_output_sample_l: 0.0,
            last_sample_r: 0.0,
            held_sample_r: 0.0,
            last_dry_sample_r: 0.0,
            last_output_sample_r: 0.0,
            position: 0.0,
            increment_a: 0.0,
            increment_b: 0.0,
            target_a: 0.0,
            target_b: 0.0,
            soften: 0.0,
            hard: 1.0,
            wet: 1.0,
        }
    }
}

/// The edge of a new held sample: where it differs from the last output, the hardness mixes in
/// the last dry sample.
#[inline(always)]
fn edge(x: f64, last_output: &mut f64, last_dry: f64, hard: f64) -> f64 {
    if x != *last_output {
        let temp = x;
        let x = (x * hard) + (last_dry * (1.0 - hard));
        *last_output = temp;
        x
    } else {
        *last_output = x;
        x
    }
}

/// Mu-law encoding, crossfaded by the hardness.
#[inline(always)]
fn encode(x: f64, hard: f64) -> f64 {
    let temp = x;
    let mut x = x.clamp(-1.0, 1.0);
    if x > 0.0 {
        x = libm::log(1.0 + (255.0 * x.abs())) / libm::log(256.0);
    }
    if x < 0.0 {
        x = -libm::log(1.0 + (255.0 * x.abs())) / libm::log(256.0);
    }
    (temp * hard) + (x * (1.0 - hard))
}

/// Mu-law decoding, crossfaded by the hardness.
#[inline(always)]
fn decode(x: f64, hard: f64) -> f64 {
    let temp = x;
    let mut x = x.clamp(-1.0, 1.0);
    if x > 0.0 {
        x = (libm::pow(256.0, x.abs()) - 1.0) / 255.0;
    }
    if x < 0.0 {
        x = -(libm::pow(256.0, x.abs()) - 1.0) / 255.0;
    }
    (temp * hard) + (x * (1.0 - hard))
}

/// Quantised towards 0 in steps of `step`, as the plugin counts it.
#[inline(always)]
fn quantise(x: f64, step: f64) -> f64 {
    let mut x = x;
    if x > 0.0 {
        let mut temp = x;
        while temp > 0.0 {
            temp -= step;
        }
        x -= temp;
    }
    if x < 0.0 {
        let mut temp = x;
        while temp < 0.0 {
            temp += step;
        }
        x -= temp;
    }
    x
}

impl Effect for DeRez {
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
        let mut target_a = libm::pow(f64::from(self.a), 3.0) + 0.0005;
        if target_a > 1.0 {
            target_a = 1.0;
        }
        self.soften = (1.0 + target_a) / 2.0;
        self.target_b = libm::pow(1.0 - f64::from(self.b), 3.0) / 3.0;
        self.hard = f64::from(self.c);
        self.wet = f64::from(self.d);
        let overallscale = super::common::overallscale(self.sample_rate);
        self.target_a = target_a / overallscale;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let dry_l = f64::from(left);
        let dry_r = f64::from(right);
        let hard = self.hard;

        self.increment_a = ((self.increment_a * 999.0) + self.target_a) / 1000.0;
        self.increment_b = ((self.increment_b * 999.0) + self.target_b) / 1000.0;
        self.position += self.increment_a;

        let mut output_l = self.held_sample_l;
        let mut output_r = self.held_sample_r;
        if self.position > 1.0 {
            self.position -= 1.0;
            let soften = self.soften;
            self.held_sample_l = (self.last_sample_l * self.position) + (dry_l * (1.0 - self.position));
            output_l = (output_l * (1.0 - soften)) + (self.held_sample_l * soften);
            self.held_sample_r = (self.last_sample_r * self.position) + (dry_r * (1.0 - self.position));
            output_r = (output_r * (1.0 - soften)) + (self.held_sample_r * soften);
        }

        let mut input_l = edge(output_l, &mut self.last_output_sample_l, self.last_dry_sample_l, hard);
        let mut input_r = edge(output_r, &mut self.last_output_sample_r, self.last_dry_sample_r, hard);
        self.last_dry_sample_l = dry_l;
        self.last_dry_sample_r = dry_r;

        input_l = encode(input_l, hard);
        input_r = encode(input_r, hard);

        let step = self.increment_b;
        if step > 0.0005 {
            input_l = quantise(input_l, step);
            input_r = quantise(input_r, step);
            input_l *= 1.0 - step;
            input_r *= 1.0 - step;
        }

        input_l = decode(input_l, hard);
        input_r = decode(input_r, hard);

        if self.wet != 1.0 {
            input_l = (input_l * self.wet) + (dry_l * (1.0 - self.wet));
            input_r = (input_r * self.wet) + (dry_r * (1.0 - self.wet));
        }
        self.last_sample_l = dry_l;
        self.last_sample_r = dry_r;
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

    fn run(effect: &mut DeRez, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
        (0..n)
            .map(|t| {
                if t % 4 == 0 {
                    effect.begin();
                }
                let x = input(t);
                effect.sample(x, x)
            })
            .collect()
    }

    #[test]
    fn at_its_defaults_it_follows_the_sound() {
        // Once its rate has glided to 1, a new sample is held each sample, taken between the last
        // input and this one.
        let mut derez = DeRez::new(44_100.0);
        let input = |t: usize| libm::sinf(t as f32 * 0.01) * 0.5;
        let out = run(&mut derez, input, 20_000);
        for t in 19_000..20_000 {
            let (lo, hi) = (input(t - 1).min(input(t)), input(t - 1).max(input(t)));
            assert!(out[t][0] >= lo - 1e-6 && out[t][0] <= hi + 1e-6, "{t}");
        }
    }

    #[test]
    fn at_a_low_resolution_it_takes_a_few_levels() {
        let mut derez = DeRez::new(44_100.0);
        derez.set(1, 0.0);
        let out = run(&mut derez, |t| libm::sinf(t as f32 * 0.01) * 0.9, 40_000);
        // Its step has glided to a third: levels at multiples of 1/3, times 2/3.
        let step = 1.0f64 / 3.0;
        for s in &out[30_000..] {
            let level = f64::from(s[0]) / (1.0 - step) / step;
            assert!((level - level.round()).abs() < 1e-3, "{}", s[0]);
        }
    }
}

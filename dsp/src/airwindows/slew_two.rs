//! Slew 2, Airwindows' second slew clipper (Slew2), ported from Surge's copy
//! (libs/airwindows/src/Slew2.h, Slew2.cpp, Slew2Proc.cpp; MIT, Chris Johnson).
//!
//! As Slew 1, it limits how far the sound may move from one sample to the next, but it does so
//! at twice the rate, on a point it makes halfway between each sample and the last, and then on
//! the sample itself; and it hears only what the limiting takes away, run through an
//! anti-aliasing filter of two leaky integrators taken in turn, and adds that back to the dry
//! sound. The result is the same softening of loud highs as Slew 1's, smoother and with less
//! aliasing.
//!
//! ```text
//! threshold = (1 - A)^4 / overallscale, where overallscale is twice rate / 44.1 kHz
//! halfway = (x + x1 + (x3 - x2) 0.0414) / 2, slew-limited from the last output
//! x' = x slew-limited from the halfway point
//! the differences each go through the integrators (decay: Catalan's constant, 0.916)
//! y = x + (difference + halfway difference + last difference / 2) / 0.734
//! ```
//!
//! Its one parameter, clamping, is from 0 to 1.
//!
//! As the plugin has it, the halfway point is limited against itself: the difference it is
//! measured by is the halfway point less itself, 0, so it is never limited and its difference is
//! always 0; only the sample's own limiting is heard.
//!
//! Tested here (a slow sound passes untouched, and a fast loud one is softened) and with every
//! Airwindows kind in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "slew 2",
    name: "Slew Two",
    title: "Slew 2",
    category: "airwindows/clipping",
    order: 114,
    about: "Airwindows' Slew 2, ported directly from Surge XT. It's a smoother slew clipper. It limits how fast the wave can move, and adds back only what that removes, through an anti-aliasing filter. It tames harsh, loud treble with less grit than Slew 1.",
    parameters: &[Parameter::plain(
        "clamping",
        0.0,
        "How tightly the movement is limited, from 0 (hardly at all) to 1 (nearly frozen).",
    )],
    flush_denormals: false,
    make: |rate| Box::new(SlewTwo::new(rate)),
    memory: |_| size_of::<SlewTwo>(),
};

/// One channel's anti-aliasing state, the plugin's `LataLast3Sample` and the rest (and `Rata`),
/// and its last sample.
#[derive(Clone, Copy)]
struct Channel {
    last3: f64,
    last2: f64,
    last1: f64,
    halfway: f64,
    half_dry: f64,
    half_diff: f64,
    a: f64,
    b: f64,
    c: f64,
    decay: f64,
    upsample_high_tweak: f64,
    dry: f64,
    diff: f64,
    prev_diff: f64,
    flip: bool,
    last_sample: f64,
}

const CHANNEL: Channel = Channel {
    last3: 0.0,
    last2: 0.0,
    last1: 0.0,
    halfway: 0.0,
    half_dry: 0.0,
    half_diff: 0.0,
    a: 0.0,
    b: 0.0,
    c: 0.0,
    decay: 0.915965594177219015,
    upsample_high_tweak: 0.0414213562373095048801688,
    dry: 0.0,
    diff: 0.0,
    prev_diff: 0.0,
    flip: false,
    last_sample: 0.0,
};

impl Channel {
    /// The two integrators, taken in turn, on `self.c`; returns their output times the decay.
    #[inline(always)]
    fn integrate(&mut self) -> f64 {
        if self.flip {
            self.a *= self.decay;
            self.b *= self.decay;
            self.a += self.c;
            self.b -= self.c;
            self.c = self.a;
        } else {
            self.b *= self.decay;
            self.a *= self.decay;
            self.b += self.c;
            self.a -= self.c;
            self.c = self.b;
        }
        let out = self.c * self.decay;
        self.flip = !self.flip;
        out
    }

    #[inline(always)]
    fn process(&mut self, mut input: f64, threshold: f64) -> f64 {
        self.dry = input;
        self.halfway = (input + self.last1 + ((-self.last2 + self.last3) * self.upsample_high_tweak)) / 2.0;
        self.half_dry = self.halfway;
        self.last3 = self.last2;
        self.last2 = self.last1;
        self.last1 = input;
        let mut clamp = self.halfway - self.half_dry;
        if clamp > threshold {
            self.halfway = self.last_sample + threshold;
        }
        if -clamp > threshold {
            self.halfway = self.last_sample - threshold;
        }
        self.last_sample = self.halfway;
        self.c = self.halfway - self.half_dry;
        self.half_diff = self.integrate();
        clamp = input - self.last_sample;
        if clamp > threshold {
            input = self.last_sample + threshold;
        }
        if -clamp > threshold {
            input = self.last_sample - threshold;
        }
        self.last_sample = input;
        self.c = input - self.dry;
        self.diff = self.integrate();
        input = self.dry;
        input += (self.diff + self.half_diff + self.prev_diff) / 0.734;
        self.prev_diff = self.diff / 2.0;
        input
    }
}

/// The plugin's state, in its names.
pub struct SlewTwo {
    sample_rate: f64,
    a: f32,
    left: Channel,
    right: Channel,
    threshold: f64,
}

impl SlewTwo {
    pub fn new(sample_rate: f64) -> Self {
        Self { sample_rate, a: 0.0, left: CHANNEL, right: CHANNEL, threshold: 0.0 }
    }
}

impl Effect for SlewTwo {
    fn set(&mut self, index: usize, value: f32) {
        if index == 0 {
            self.a = value;
        }
    }

    fn begin(&mut self) {
        // The plugin's overallscale starts at 2.
        let mut overallscale = 2.0;
        overallscale /= 44100.0;
        overallscale *= self.sample_rate;
        self.threshold = libm::pow(f64::from(1.0 - self.a), 4.0) / overallscale;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let l = self.left.process(f64::from(left), self.threshold);
        let r = self.right.process(f64::from(right), self.threshold);
        [l as f32, r as f32]
    }

    fn clear(&mut self) {
        let a = self.a;
        *self = Self::new(self.sample_rate);
        self.a = a;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut SlewTwo, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn a_slow_sound_passes_and_a_fast_loud_one_is_softened() {
        // Nothing limited, nothing is added back: the sound itself.
        let slow = |t: usize| 0.1 * libm::sinf(t as f32 * 0.001);
        let mut slew = SlewTwo::new(44_100.0);
        slew.set(0, 0.8);
        for (t, s) in run(&mut slew, slow, 5000).iter().enumerate() {
            assert_eq!(*s, [slow(t), -slow(t)]);
        }
        let fast = |t: usize| 0.8 * libm::sinf(t as f32 * 1.5);
        let mut slew = SlewTwo::new(44_100.0);
        slew.set(0, 0.8);
        let out = run(&mut slew, fast, 5000);
        let energy = |s: &[[f32; 2]]| s.iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>();
        let input: Vec<[f32; 2]> = (1000..5000).map(|t| [fast(t), 0.0]).collect();
        assert!(energy(&out[1000..]) < energy(&input) * 0.5, "{} {}", energy(&out[1000..]), energy(&input));
    }
}

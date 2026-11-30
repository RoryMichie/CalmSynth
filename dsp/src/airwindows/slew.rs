//! Slew 1, Airwindows' first slew clipper (Slew), ported from Surge's copy
//! (libs/airwindows/src/Slew.h, Slew.cpp, SlewProc.cpp; MIT, Chris Johnson).
//!
//! It limits how far the sound may move from one sample to the next: a step larger than the
//! threshold is cut to the threshold. Loud high frequencies, which move fastest, are softened
//! and turned to triangles; low and quiet sound passes untouched.
//!
//! ```text
//! threshold = (1 - A)^4 / overallscale       (1 - A worked in floats, as the plugin does)
//! y = last + clamp(x - last, -threshold, threshold)
//! ```
//!
//! Its one parameter, clamping, is from 0 to 1.
//!
//! Tested here (a slow sound passes untouched, and a step is spread into a ramp of the
//! threshold's slope) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "slew 1",
    name: "Slew",
    title: "Slew 1",
    category: "airwindows/clipping",
    order: 113,
    about: "Airwindows' Slew 1, ported directly from Surge XT. It's a slew clipper that limits how fast the wave can move. Loud highs are softened into triangle-like shapes, while lows pass unchanged. It's a gentle way to tame harsh treble or add a dark, rounded grit.",
    parameters: &[Parameter::plain(
        "clamping",
        0.0,
        "How tightly the movement is limited, from 0 (hardly at all) to 1 (nearly frozen).",
    )],
    flush_denormals: false,
    make: |rate| Box::new(Slew::new(rate)),
    memory: |_| size_of::<Slew>(),
};

/// The plugin's state, in its names.
pub struct Slew {
    sample_rate: f64,
    a: f32,
    last_sample_l: f64,
    last_sample_r: f64,
    threshold: f64,
}

impl Slew {
    pub fn new(sample_rate: f64) -> Self {
        Self { sample_rate, a: 0.0, last_sample_l: 0.0, last_sample_r: 0.0, threshold: 0.0 }
    }
}

/// One channel's sample, its step held to `threshold`.
#[inline(always)]
fn slew(input: f64, last: &mut f64, threshold: f64) -> f64 {
    let clamp = input - *last;
    let mut output = input;
    if clamp > threshold {
        output = *last + threshold;
    }
    if -clamp > threshold {
        output = *last - threshold;
    }
    *last = output;
    output
}

impl Effect for Slew {
    fn set(&mut self, index: usize, value: f32) {
        if index == 0 {
            self.a = value;
        }
    }

    fn begin(&mut self) {
        let overallscale = common::overallscale(self.sample_rate);
        self.threshold = libm::pow(f64::from(1.0 - self.a), 4.0) / overallscale;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let l = slew(f64::from(left), &mut self.last_sample_l, self.threshold);
        let r = slew(f64::from(right), &mut self.last_sample_r, self.threshold);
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

    #[test]
    fn a_slow_sound_passes_and_a_step_becomes_a_ramp() {
        let mut slew = Slew::new(44_100.0);
        slew.set(0, 0.8);
        slew.begin();
        // The threshold is 0.2^4 = 0.0016 a sample: a slow sine moves less.
        for t in 0..1000 {
            let x = 0.1 * libm::sinf(t as f32 * 0.001);
            assert_eq!(slew.sample(x, x), [x, x]);
        }
        let mut slew = Slew::new(44_100.0);
        slew.set(0, 0.8);
        slew.begin();
        let threshold = libm::pow(f64::from(1.0f32 - 0.8), 4.0);
        for n in 1..100 {
            let expected = (threshold * f64::from(n)).min(0.5);
            assert!((f64::from(slew.sample(0.5, -0.5)[0]) - expected).abs() < 1e-6, "{n}");
        }
    }
}

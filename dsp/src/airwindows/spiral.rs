//! Spiral, Airwindows' smoothest clipper (Spiral2), ported from Surge's copy
//! (libs/airwindows/src/Spiral2.h, Spiral2.cpp, Spiral2Proc.cpp; MIT, Chris Johnson).
//!
//! The sound, raised by the input gain and through a one-pole high pass (two taking turns on
//! even and odd samples), goes through Spiral's curve, `sin(x |x|) / |x|`: nearly straight when
//! quiet, it rounds over to a peak of about 0.85 near 1.08 and, with no clip before it here,
//! folds back down past that. The presence blends in the same curve
//! with the scaling taken from the previous input sample instead of this one, which brightens
//! it.
//!
//! ```text
//! gain = (2 A)^2;  highpass = B^3 / overallscale
//! y = sin(x |x|) / |x|
//! presence = sin(x |p|) / |p|,   p the last input sample, raised by the gain
//! y = y (1 - C) + presence C,   both after the output level D
//! ```
//!
//! Then the mix. Input and output are plain levels from 0 to 1 (the plugin shows `2 A` and `D`
//! in dB).
//!
//! Tested here (at its rests with no presence, a sample is the curve of itself) and with every
//! Airwindows kind in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "spiral",
    name: "Spiral",
    title: "Spiral",
    category: "airwindows/saturation",
    order: 390,
    about: "Airwindows' Spiral, ported directly from Surge XT. It's a very smooth soft clipper. Its curve stays nearly clean at low levels and rounds off gently near full scale. A presence control brightens it and adds bite. It's a transparent way to tame peaks and add a little warmth.",
    parameters: &[
        Parameter::plain(
            "input",
            0.5,
            "How hard the sound is driven in: 0 is silent, 0.5 is unchanged, and 1 is four times the level (the plugin shows it in dB).",
        ),
        Parameter::plain(
            "highpass",
            0.0,
            "How much of the low end is removed before the curve, from 0 (none) to 1 (everything but the highs).",
        ),
        Parameter::plain(
            "presence",
            0.5,
            "How much of the brighter, more biting version of the curve is used, from 0 to 1.",
        ),
        Parameter::plain(
            "output",
            1.0,
            "The level after it, from 0 (silent) to 1 (unchanged). The plugin shows it in dB.",
        ),
        Parameter::plain("mix", 1.0, "How much of the effect is in the output, from 0 (dry) to 1."),
    ],
    flush_denormals: false,
    make: |rate| Box::new(Spiral::new(rate)),
    memory: |_| size_of::<Spiral>(),
};

/// One channel's state, in the plugin's names.
#[derive(Clone, Copy, Default)]
struct Channel {
    iir_sample_a: f64,
    iir_sample_b: f64,
    prev_sample: f64,
}

/// The plugin's state.
pub struct Spiral {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    left: Channel,
    right: Channel,
    flip: bool,
    // What `begin` works out for the loop.
    gain: f64,
    iir_amount: f64,
    presence: f64,
    output: f64,
    wet: f64,
}

impl Spiral {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.5,
            b: 0.0,
            c: 0.5,
            d: 1.0,
            e: 1.0,
            left: Channel::default(),
            right: Channel::default(),
            flip: true,
            gain: 1.0,
            iir_amount: 0.0,
            presence: 0.5,
            output: 1.0,
            wet: 1.0,
        }
    }

    #[inline(always)]
    fn channel(&self, ch: &mut Channel, dry: f64) -> f64 {
        let mut x = dry;
        if self.gain != 1.0 {
            x *= self.gain;
            ch.prev_sample *= self.gain;
        }
        let iir = if self.flip { &mut ch.iir_sample_a } else { &mut ch.iir_sample_b };
        *iir = (*iir * (1.0 - self.iir_amount)) + (x * self.iir_amount);
        x -= *iir;

        let prev = ch.prev_sample;
        let mut presence = libm::sin(x * prev.abs()) / if prev == 0.0 { 1.0 } else { prev.abs() };
        x = libm::sin(x * x.abs()) / if x == 0.0 { 1.0 } else { x.abs() };
        if self.output < 1.0 {
            x *= self.output;
            presence *= self.output;
        }
        if self.presence > 0.0 {
            x = (x * (1.0 - self.presence)) + (presence * self.presence);
        }
        if self.wet < 1.0 {
            x = (dry * (1.0 - self.wet)) + (x * self.wet);
        }
        ch.prev_sample = dry;
        x
    }
}

impl Effect for Spiral {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            3 => self.d = value,
            4 => self.e = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let overallscale = super::common::overallscale(self.sample_rate);
        self.gain = libm::pow(f64::from(self.a) * 2.0, 2.0);
        self.iir_amount = libm::pow(f64::from(self.b), 3.0) / overallscale;
        self.presence = f64::from(self.c);
        self.output = f64::from(self.d);
        self.wet = f64::from(self.e);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let (mut l_ch, mut r_ch) = (self.left, self.right);
        let l = self.channel(&mut l_ch, f64::from(left));
        let r = self.channel(&mut r_ch, f64::from(right));
        (self.left, self.right) = (l_ch, r_ch);
        self.flip = !self.flip;
        [l as f32, r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d, e) = (self.a, self.b, self.c, self.d, self.e);
        *self = Self::new(self.sample_rate);
        (self.a, self.b, self.c, self.d, self.e) = (a, b, c, d, e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_no_presence_a_sample_is_the_curve_of_itself() {
        let mut spiral = Spiral::new(44_100.0);
        spiral.set(2, 0.0);
        spiral.begin();
        for x in [0.1f32, -0.5, 1.0, 1.2533141] {
            let x64 = f64::from(x);
            let expected = libm::sin(x64 * x64.abs()) / x64.abs();
            assert_eq!(spiral.sample(x, x)[0], expected as f32);
        }
    }
}

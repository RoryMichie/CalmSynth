//! Single-Ended Triode, Airwindows' valve and crossover distortion (SingleEndedTriode), ported
//! from Surge's copy (libs/airwindows/src/SingleEndedTriode.h, SingleEndedTriode.cpp,
//! SingleEndedTriodeProc.cpp; MIT, Chris Johnson).
//!
//! Three distortions in a row. The triode: the sound, raised by the drive, is offset by a half
//! and put through a sine, then shifted back by `sin(0.5)` and brought down again, so that its
//! two halves are bent unevenly, as a single-ended valve stage bends them (second harmonic).
//! Class AB: a soft crossover notch, each sample's size reduced in proportion to itself and its
//! square root. Class B: a hard crossover notch, a fixed amount taken off each sample's size.
//!
//! ```text
//! intensity = 8 A^2 + 0.001                          the triode only where A > 0
//! triode:   x = (sign(u) sin(min(|u|, pi/2)) + sin(0.5)) / intensity,   u = x intensity - 0.5
//! class AB: |x| -= B^3 / 8 (|x| + sqrt(|x|)), not below 0
//! class B:  |x| -= C^7 / 8, not below 0
//! ```
//!
//! Then the mix.
//!
//! Tested here (at its defaults it is the sound; class B takes a fixed amount off each sample;
//! the triode bends the halves unevenly) and with every Airwindows kind in
//! testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "single-ended triode",
    name: "Single-Ended Triode",
    title: "Single-Ended Triode",
    category: "airwindows/saturation",
    order: 380,
    about: "Airwindows' Single-Ended Triode, ported directly from Surge XT. It has the asymmetric warmth of a single-ended valve stage, rich in second harmonic. After that come the soft and hard crossover notches of class AB and class B amplifiers, which add a gritty, fizzy edge to quiet parts of the sound.",
    parameters: &[
        Parameter::plain("drive", 0.0, "How hard the triode stage is driven, from 0 (off) to 1."),
        Parameter::plain("class ab", 0.0, "How deep the soft crossover notch is, from 0 (none) to 1."),
        Parameter::plain("class b", 0.0, "How deep the hard crossover notch is, from 0 (none) to 1."),
        Parameter::plain("mix", 1.0, "How much of the effect is in the output, from 0 (dry) to 1."),
    ],
    flush_denormals: false,
    make: |_| Box::new(SingleEndedTriode::new()),
    memory: |_| size_of::<SingleEndedTriode>(),
};

/// The plugin's state, in its names.
pub struct SingleEndedTriode {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    postsine: f64,
    // What `begin` works out for the loop.
    intensity: f64,
    triode: f64,
    softcrossover: f64,
    hardcrossover: f64,
    wet: f64,
    dry: f64,
}

impl SingleEndedTriode {
    pub fn new() -> Self {
        Self {
            a: 0.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            postsine: libm::sin(0.5),
            intensity: 0.001,
            triode: 0.0,
            softcrossover: 0.0,
            hardcrossover: 0.0,
            wet: 1.0,
            dry: 0.0,
        }
    }

    #[inline(always)]
    fn channel(&self, dry: f64) -> f64 {
        let mut x = dry;
        if self.triode > 0.0 {
            x *= self.intensity;
            x -= 0.5;
            let mut b = x.abs();
            if b > 1.57079633 {
                b = 1.57079633;
            }
            b = libm::sin(b);
            x = if x > 0.0 { b } else { -b };
            x += self.postsine;
            x /= self.intensity;
        }
        if self.softcrossover > 0.0 {
            let mut b = x.abs();
            if b > 0.0 {
                b -= self.softcrossover * (b + libm::sqrt(b));
            }
            if b < 0.0 {
                b = 0.0;
            }
            x = if x > 0.0 { b } else { -b };
        }
        if self.hardcrossover > 0.0 {
            let mut b = x.abs();
            b -= self.hardcrossover;
            if b < 0.0 {
                b = 0.0;
            }
            x = if x > 0.0 { b } else { -b };
        }
        if self.wet != 1.0 {
            x = (x * self.wet) + (dry * self.dry);
        }
        x
    }
}

impl Default for SingleEndedTriode {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for SingleEndedTriode {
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
        let mut intensity = libm::pow(f64::from(self.a), 2.0) * 8.0;
        self.triode = intensity;
        intensity += 0.001;
        self.intensity = intensity;
        self.softcrossover = libm::pow(f64::from(self.b), 3.0) / 8.0;
        self.hardcrossover = libm::pow(f64::from(self.c), 7.0) / 8.0;
        self.wet = f64::from(self.d);
        self.dry = 1.0 - self.wet;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        [self.channel(f64::from(left)) as f32, self.channel(f64::from(right)) as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d) = (self.a, self.b, self.c, self.d);
        *self = Self::new();
        (self.a, self.b, self.c, self.d) = (a, b, c, d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_three_stages_do_what_they_should() {
        let mut set = SingleEndedTriode::new();
        set.begin();
        for x in [0.5f32, -0.25, 0.9] {
            assert_eq!(set.sample(x, x), [x, x]);
        }
        // Class B at 1: 1/8 off each sample's size, and nothing left of the quiet ones.
        let mut set = SingleEndedTriode::new();
        set.set(2, 1.0);
        set.begin();
        assert_eq!(set.sample(0.5, -0.5), [0.375, -0.375]);
        assert_eq!(set.sample(0.1, -0.1), [0.0, 0.0]);
        // The triode: the positive half is bent more than the negative.
        let mut set = SingleEndedTriode::new();
        set.set(0, 0.5);
        set.begin();
        let [up, down] = set.sample(0.3, -0.3);
        assert!(up.abs() != down.abs(), "{up} {down}");
    }
}

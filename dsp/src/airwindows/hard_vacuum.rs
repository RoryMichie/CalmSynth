//! Hard Vacuum, Airwindows' tube-like multistage distortion (HardVacuum), ported from Surge's copy
//! (libs/airwindows/src/HardVacuum.h, HardVacuum.cpp, HardVacuumProc.cpp; MIT, Chris Johnson).
//!
//! The sound goes through as many stages of sine saturation as the drive asks for, whole stages
//! at a fixed gain of 1.557 and a last one in proportion to what is left. Each stage blends the
//! sample towards its saturated self by different amounts on the positive and negative halves
//! (the warmth, which makes it uneven, as a tube is), and both the saturation and the blend are
//! pushed by the "aura": the sine of the sound's slope from the last sample, times the sample,
//! which brings out sparkle where the sound moves fast.
//!
//! ```text
//! multistage = 2 A, squared past 1
//! skew = sign(d) sin(min(|d|, pi)) aura x 1.557079633,   d = x - last x,  aura = pi C
//! warmth = B / (pi / 2);  each stage, drive = 1.557079633, or for the last part
//!     countdown (1 + 0.557079633 (1 - B)):
//!     s = sin(min(sin(min(|x| + skew, pi/2)) drive + skew, pi/2))
//!     x > 0:  x = x (1 - (drive - warmth) + skew) + s ((drive - warmth) + skew)
//!     else:   x = x (1 - (drive + warmth) + skew) - s ((drive + warmth) + skew)
//! ```
//!
//! Then the output level and the mix. Drive and output are plain levels from 0 to 1 (the plugin
//! shows `2 A` and `D` in dB, minus infinity at 0).
//!
//! Tested here (at its defaults, with no drive, it is the sound; driven, a loud sine stays
//! within the curve's reach) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "hard vacuum",
    name: "Hard Vacuum",
    title: "Hard Vacuum",
    category: "airwindows/saturation",
    order: 340,
    about: "Airwindows' Hard Vacuum, ported directly from Surge XT. It's a tube-like distortion made of several stages of sine saturation. Warmth makes it asymmetric and harmonically rich, like a valve. Aura adds sparkle where the wave changes quickly. It ranges from a gentle glow to a heavy, singing overdrive.",
    parameters: &[
        Parameter::plain(
            "drive",
            0.0,
            "How many stages of saturation there are, from 0 (none) through 0.5 (one) to 1 (four). The plugin shows 2A in dB.",
        ),
        Parameter::plain(
            "warmth",
            0.0,
            "How asymmetric the saturation is between the two halves of the wave, from 0 to 1.",
        ),
        Parameter::plain("aura", 0.0, "How much sparkle the sound's own slope adds, from 0 to 1."),
        Parameter::plain(
            "output",
            1.0,
            "The output level, from 0 (silent) to 1 (unity gain). The plugin shows it in dB.",
        ),
        Parameter::plain("mix", 1.0, "How much of the effect is in the output, from 0 (only the dry sound) to 1."),
    ],
    flush_denormals: false,
    make: |_| Box::new(HardVacuum::new()),
    memory: |_| size_of::<HardVacuum>(),
};

/// The plugin's state, in its names.
pub struct HardVacuum {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    last_sample_l: f64,
    last_sample_r: f64,
    // What `begin` works out for the loop.
    multistage: f64,
    warmth: f64,
    invwarmth: f64,
    aura: f64,
    out: f64,
    wet: f64,
    dry: f64,
}

impl HardVacuum {
    pub fn new() -> Self {
        Self {
            a: 0.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 1.0,
            last_sample_l: 0.0,
            last_sample_r: 0.0,
            multistage: 0.0,
            warmth: 0.0,
            invwarmth: 1.0,
            aura: 0.0,
            out: 1.0,
            wet: 1.0,
            dry: 0.0,
        }
    }

    /// One channel: `last` its last input.
    #[inline(always)]
    fn channel(&self, last: &mut f64, dry: f64) -> f64 {
        let mut x = dry;
        let mut skew = x - *last;
        *last = x;
        let mut bridgerectifier = skew.abs();
        if bridgerectifier > 3.1415926 {
            bridgerectifier = 3.1415926;
        }
        bridgerectifier = libm::sin(bridgerectifier);
        skew = if skew > 0.0 { bridgerectifier * self.aura } else { -bridgerectifier * self.aura };
        skew *= x;
        skew *= 1.557079633;

        let mut countdown = self.multistage;
        while countdown > 0.0 {
            let drive = if countdown > 1.0 { 1.557079633 } else { countdown * (1.0 + (0.557079633 * self.invwarmth)) };
            let positive = drive - self.warmth;
            let negative = drive + self.warmth;
            let mut b = x.abs();
            b += skew;
            if b > 1.57079633 {
                b = 1.57079633;
            }
            b = libm::sin(b);
            b *= drive;
            b += skew;
            if b > 1.57079633 {
                b = 1.57079633;
            }
            b = libm::sin(b);
            x = if x > 0.0 {
                (x * (1.0 - positive + skew)) + (b * (positive + skew))
            } else {
                (x * (1.0 - negative + skew)) - (b * (negative + skew))
            };
            countdown -= 1.0;
        }

        if self.out != 1.0 {
            x *= self.out;
        }
        if self.wet != 1.0 {
            x = (x * self.wet) + (dry * self.dry);
        }
        x
    }
}

impl Default for HardVacuum {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for HardVacuum {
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
        let mut multistage = f64::from(self.a) * 2.0;
        if multistage > 1.0 {
            multistage *= multistage;
        }
        self.multistage = multistage;
        let warmth = f64::from(self.b);
        self.invwarmth = 1.0 - warmth;
        self.warmth = warmth / 1.57079633;
        self.aura = f64::from(self.c) * 3.1415926;
        self.out = f64::from(self.d);
        self.wet = f64::from(self.e);
        self.dry = 1.0 - self.wet;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let (mut last_l, mut last_r) = (self.last_sample_l, self.last_sample_r);
        let l = self.channel(&mut last_l, f64::from(left));
        let r = self.channel(&mut last_r, f64::from(right));
        (self.last_sample_l, self.last_sample_r) = (last_l, last_r);
        [l as f32, r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d, e) = (self.a, self.b, self.c, self.d, self.e);
        *self = Self::new();
        (self.a, self.b, self.c, self.d, self.e) = (a, b, c, d, e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undriven_it_is_the_sound_and_driven_it_stays_in_reach() {
        let mut vacuum = HardVacuum::new();
        vacuum.begin();
        for x in [0.5f32, -0.25, 0.9] {
            assert_eq!(vacuum.sample(x, x), [x, x]);
        }
        // One full stage, no warmth or aura: x (1 - 1.557) + 1.557 sin(min(1.557 sin|x|, pi/2)).
        let mut vacuum = HardVacuum::new();
        vacuum.set(0, 0.5);
        vacuum.begin();
        let x = 0.5f64;
        let drive = 1.0 + 0.557079633;
        let s = libm::sin((libm::sin(x) * drive).min(1.57079633));
        let expected = x * (1.0 - drive) + s * drive;
        assert!((f64::from(vacuum.sample(0.5, 0.5)[0]) - expected).abs() < 1e-6);
        assert!(expected < 1.0);
    }
}

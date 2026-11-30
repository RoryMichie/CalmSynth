//! Loud, Airwindows' slew-limiting distortion that gets louder as it gets nastier, ported from
//! Surge's copy (libs/airwindows/src/Loud.h, Loud.cpp, LoudProc.cpp; MIT, Chris Johnson).
//!
//! The sound, raised by the boost, is not clipped but slowed: each sample may move from the last
//! only so far, and how far shrinks as the sample nears full scale. Rising, it may climb by the
//! sine of how far it still is below 1 (times 1.2566, held within half a turn); falling, it may
//! drop by the same measured from -1. So near the top a wave can hardly rise further and its
//! peaks are rounded and thickened, more so the harder it is driven.
//!
//! ```text
//! boost = (A + 1)^5                         1 to 32
//! x = x boost;  step = x - last
//! rising:   step = min(step, sin(clamp((1 - x) 1.2566108, 0, 3.141527)) overallscale)
//! falling:  step = max(step, -sin(clamp((x + 1) 1.2566108, 0, 3.141527)) overallscale)
//! y = last + step;  last = y
//! ```
//!
//! Then the output level (heard below 1) and the mix. Output is a plain level from 0 to 1 (the
//! plugin shows the plain number, though it labels it dB).
//!
//! Tested here (with no boost a quiet, slow sound comes through untouched; boosted, a loud one
//! is held under the plugin's limits) and with every Airwindows kind in
//! testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "loud",
    name: "Loud",
    title: "Loud",
    category: "airwindows/saturation",
    order: 350,
    about: "Airwindows' Loud, ported directly from Surge XT. It's a distortion that limits how fast the wave can move near full scale instead of clipping it. Peaks are rounded off and thickened into a dense, loud, brickwalled sound. Boost drives it harder for a cruder, louder result.",
    parameters: &[
        Parameter::plain("boost", 0.0, "How hard the input is driven, from 0 (unity gain) to 1 (a gain of 32)."),
        Parameter::plain("output", 1.0, "The output level, from 0 (silent) to 1 (unity gain)."),
        Parameter::plain("mix", 1.0, "How much of the effect is in the output, from 0 (only the dry sound) to 1."),
    ],
    flush_denormals: false,
    make: |rate| Box::new(Loud::new(rate)),
    memory: |_| size_of::<Loud>(),
};

/// The plugin's state, in its names.
pub struct Loud {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    last_sample_l: f64,
    last_sample_r: f64,
    // What `begin` works out for the loop.
    overallscale: f64,
    boost: f64,
    output: f64,
    wet: f64,
    dry: f64,
}

impl Loud {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.0,
            b: 1.0,
            c: 1.0,
            last_sample_l: 0.0,
            last_sample_r: 0.0,
            overallscale: 1.0,
            boost: 1.0,
            output: 1.0,
            wet: 1.0,
            dry: 0.0,
        }
    }

    /// One channel: `last` its last output.
    #[inline(always)]
    fn channel(&self, last: &mut f64, dry: f64) -> f64 {
        let mut x = dry * self.boost;
        let mut clamp = x - *last;
        if clamp > 0.0 {
            x = -(x - 1.0);
            x *= 1.2566108;
            if x < 0.0 {
                x = 0.0;
            }
            if x > 3.141527 {
                x = 3.141527;
            }
            x = libm::sin(x) * self.overallscale;
            if clamp > x {
                clamp = x;
            }
        }
        if clamp < 0.0 {
            x += 1.0;
            x *= 1.2566108;
            if x < 0.0 {
                x = 0.0;
            }
            if x > 3.141527 {
                x = 3.141527;
            }
            x = -libm::sin(x) * self.overallscale;
            if clamp < x {
                clamp = x;
            }
        }
        x = *last + clamp;
        *last = x;
        if self.output < 1.0 {
            x *= self.output;
        }
        if self.wet < 1.0 {
            x = (dry * self.dry) + (x * self.wet);
        }
        x
    }
}

impl Effect for Loud {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        self.overallscale = super::common::overallscale(self.sample_rate);
        self.boost = libm::pow(f64::from(self.a) + 1.0, 5.0);
        self.output = f64::from(self.b);
        self.wet = f64::from(self.c);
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
        let (a, b, c) = (self.a, self.b, self.c);
        *self = Self::new(self.sample_rate);
        (self.a, self.b, self.c) = (a, b, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quiet_slow_sound_comes_through_and_a_loud_one_is_held() {
        let mut loud = Loud::new(44_100.0);
        let mut out = Vec::new();
        for t in 0..4000 {
            if t % 4 == 0 {
                loud.begin();
            }
            let x = libm::sinf(t as f32 * 0.01) * 0.1;
            out.push((x, loud.sample(x, x)[0]));
        }
        assert!(out.iter().all(|(x, y)| (x - y).abs() < 1e-6));
        // Boosted 32 times, a sine can climb only while it is under 1, where the rise allowed,
        // sin((1 - x) 1.2566), is above 0: it stays under full scale.
        let mut loud = Loud::new(44_100.0);
        loud.set(0, 1.0);
        let mut most = 0.0f32;
        for t in 0..20_000 {
            if t % 4 == 0 {
                loud.begin();
            }
            let x = libm::sinf(t as f32 * 0.01);
            most = most.max(loud.sample(x, x)[0].abs());
        }
        assert!(most < 1.0 && most > 0.5, "{most}");
    }
}

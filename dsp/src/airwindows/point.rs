//! Point, Airwindows' transient shaper, ported from Surge's copy (libs/airwindows/src/Point.h,
//! Point.cpp, PointProc.cpp; MIT, Chris Johnson).
//!
//! Each channel follows its level with two envelope followers, a fast one (nib) and one faster
//! or slower than it (nob) as the transient shape is above or below the middle, and multiplies
//! the sound by their ratio: where nob is the slower, the ratio leaps at an attack and so points
//! it up; where nob is the faster, it dips there and softens it. Two sets of followers take
//! turns on alternate samples, as in many Airwindows plugins.
//!
//! ```text
//! gain = 10^((24 A - 12) / 20)
//! nibDiv = 1 / (C + 0.2)^7 / overallscale
//! nobDiv = nibDiv / (1.001 - s) where s = 2 B - 1 > 0, else nibDiv (1.001 - (0.75 s)^2)
//! nib = (nib + |x gain| / nibDiv) / (1 + 1 / nibDiv), and nob likewise
//! y = x gain nib / nob
//! ```
//!
//! Its input gain is in dB, as the plugin shows it: `A = (dB + 12) / 24`. Transient shape (shown
//! by the plugin as -100 to 100 %) and reaction speed are from 0 to 1.
//!
//! As the plugin has it, the ratio is kept from sample to sample within one call of the plugin
//! (four samples, as Surge calls it) and starts each call at 0: where a nob follower is at 0,
//! the ratio is the last one worked out in that call (the left's, for the right channel), or 0
//! at the call's first sample, so silence after silence stays silent.
//!
//! Tested here (a steady tone settles to the plain input gain, and an attack is pointed up or
//! softened as the shape says) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter, Unit};

pub const INFO: Info = Info {
    key: "point",
    name: "Point",
    title: "Point",
    category: "airwindows/dynamics",
    order: 80,
    about: "Airwindows' Point, ported directly from Surge XT. It's a transient shaper that makes the starts of notes and hits stand out, or softens them, by comparing two envelope followers of different speeds. It adds snap to drums and plucks, or softens their attack.",
    parameters: &[
        Parameter {
            name: "input gain",
            rest: 0.5,
            unit: Unit::Natural {
                unit: "dB",
                lowest: -12.0,
                highest: 12.0,
                to_plain: |db| (db + 12.0) / 24.0,
                from_plain: |a| a * 24.0 - 12.0,
            },
            about: "The input level, in dB, from -12 to 12.",
        },
        Parameter::plain(
            "transient shape",
            0.5,
            "Whether attacks are emphasized or softened: 0 softens them, 0.5 leaves them about even, and 1 emphasizes them strongly.",
        ),
        Parameter::plain(
            "reaction speed",
            0.5,
            "How quickly the followers move, from 0 (fast and tight on each attack) to 1 (slow and broad).",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(Point::new(rate)),
    memory: |_| size_of::<Point>(),
};

/// One channel's followers: `nibA`, `nobA`, `nibB`, `nobB`.
#[derive(Clone, Copy, Default)]
struct Channel {
    nib_a: f64,
    nob_a: f64,
    nib_b: f64,
    nob_b: f64,
}

/// The plugin's state, in its names.
pub struct Point {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    fp_flip: bool,
    left: Channel,
    right: Channel,
    // What `begin` works out for the loop, and the ratio it keeps through it.
    gaintrim: f64,
    nib_div: f64,
    nob_div: f64,
    nibnob_factor: f64,
}

impl Point {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.5,
            b: 0.5,
            c: 0.5,
            fp_flip: true,
            left: Channel::default(),
            right: Channel::default(),
            gaintrim: 1.0,
            nib_div: 1.0,
            nob_div: 1.0,
            nibnob_factor: 0.0,
        }
    }
}

/// One channel's sample through its followers.
#[inline(always)]
fn point(c: &mut Channel, input: f64, flip: bool, gaintrim: f64, nib_div: f64, nob_div: f64, factor: &mut f64) -> f64 {
    let mut sample = input * gaintrim;
    let absolute = sample.abs();
    let (nib, nob) = if flip { (&mut c.nib_a, &mut c.nob_a) } else { (&mut c.nib_b, &mut c.nob_b) };
    *nib += absolute / nib_div;
    *nib /= 1.0 + (1.0 / nib_div);
    *nob += absolute / nob_div;
    *nob /= 1.0 + (1.0 / nob_div);
    if *nob > 0.0 {
        *factor = *nib / *nob;
    }
    sample *= *factor;
    sample
}

impl Effect for Point {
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
        let (a, b, c) = (f64::from(self.a), f64::from(self.b), f64::from(self.c));
        self.gaintrim = libm::pow(10.0, ((a * 24.0) - 12.0) / 20.0);
        let mut nib_div = 1.0 / libm::pow(c + 0.2, 7.0);
        nib_div /= overallscale;
        self.nib_div = nib_div;
        self.nob_div = if ((b * 2.0) - 1.0) > 0.0 {
            nib_div / (1.001 - ((b * 2.0) - 1.0))
        } else {
            nib_div * (1.001 - libm::pow(((b * 2.0) - 1.0) * 0.75, 2.0))
        };
        self.nibnob_factor = 0.0;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let (flip, gaintrim, nib_div, nob_div) = (self.fp_flip, self.gaintrim, self.nib_div, self.nob_div);
        let input_l = point(&mut self.left, f64::from(left), flip, gaintrim, nib_div, nob_div, &mut self.nibnob_factor);
        let input_r =
            point(&mut self.right, f64::from(right), flip, gaintrim, nib_div, nob_div, &mut self.nibnob_factor);
        self.fp_flip = !self.fp_flip;
        [input_l as f32, input_r as f32]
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

    fn run(effect: &mut Point, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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

    /// A burst of tone after silence, its first 400 samples' peak and its peak after it settles.
    fn attack_and_body(shape: f32) -> (f32, f32) {
        let mut effect = Point::new(44_100.0);
        effect.set(1, shape);
        let x = |t: usize| if t < 2000 { 0.0 } else { 0.5 * libm::sinf(t as f32 * 0.1) };
        let out = run(&mut effect, x, 40_000);
        let peak = |s: &[[f32; 2]]| s.iter().fold(0.0f32, |m, s| m.max(s[0].abs()));
        (peak(&out[2000..2400]), peak(&out[30_000..]))
    }

    #[test]
    fn a_steady_tone_settles_and_an_attack_is_pointed_or_softened() {
        // Even (followers at the same speed but for 0.1 %), a held tone comes through as it went in.
        let (_, body) = attack_and_body(0.5);
        assert!((body - 0.5).abs() < 0.01, "{body}");
        let (attack, body) = attack_and_body(1.0);
        assert!(attack > body * 1.5, "{attack} {body}");
        let (attack, body) = attack_and_body(0.0);
        assert!(attack < body, "{attack} {body}");
    }
}

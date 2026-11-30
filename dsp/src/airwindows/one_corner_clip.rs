//! One Corner Clip, Airwindows' clipper with a single soft corner, ported from Surge's copy
//! (libs/airwindows/src/OneCornerClip.h, OneCornerClip.cpp, OneCornerClipProc.cpp; MIT, Chris
//! Johnson).
//!
//! A sample past its threshold (set apart for the positive and negative sides) is replaced by
//! the last output pulled towards the threshold by the voicing, and the threshold for the next
//! sample becomes that value: so a run of loud samples is clipped by a curve that comes in from
//! the last sample instead of a flat line, one rounded corner where the clip begins.
//!
//! ```text
//! x = x 10^((36 A - 12) / 20)
//! voicing = clamp(D / overallscale, 0, 1)
//! past the positive target: x = last voicing + B (1 - voicing); target = x (else target = B)
//! past the negative target: x = last voicing - C (1 - voicing); target = x (else target = -C)
//! y = x mixed with the dry sound by E; untouched where no gain and no clip
//! ```
//!
//! Its input is in dB, as the plugin shows it: `A = (dB + 12) / 36`, from -12 to 24. The two
//! thresholds are from 0 to 1, levels (the plugin shows them in dB as `20 log10` of them); voicing
//! and mix are from 0 to 1.
//!
//! As the plugin has it, the targets are set back to the thresholds at each call of the plugin
//! (four samples, as Surge calls it), and where there is neither gain nor clipping the sample is
//! the input as it came, whatever the mix. The plugin means its default voicing, 0.618, to be the
//! golden ratio exactly, but compares the float it is given with the double 0.618, which never
//! matches; so it stays the float's 0.618.
//!
//! Tested here (a quiet sound at 0 dB is untouched, a loud one is held at the thresholds) and with
//! every Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter, Unit};

pub const INFO: Info = Info {
    key: "one corner clip",
    name: "One Corner Clip",
    title: "One Corner Clip",
    category: "airwindows/clipping",
    order: 70,
    about: "Airwindows' One Corner Clip, ported directly from Surge XT. It's a clipper that rounds its edge with one smooth corner, which it calculates from the previous sample. It has separate thresholds for the top and bottom of the wave. It gives clean, transparent loudness, or an asymmetric grit when the two thresholds are different.",
    parameters: &[
        Parameter {
            name: "input",
            rest: 0.333_333_34,
            unit: Unit::Natural {
                unit: "dB",
                lowest: -12.0,
                highest: 24.0,
                to_plain: |db| (db + 12.0) / 36.0,
                from_plain: |a| a * 36.0 - 12.0,
            },
            about: "The level going into the clip, in dB, from -12 to 24.",
        },
        Parameter::plain(
            "+ threshold",
            0.966,
            "The level where the top of the wave is clipped, from 0 to 1. It is shown in dB, as 20 log10 of this value.",
        ),
        Parameter::plain(
            "- threshold",
            0.966,
            "The level where the bottom of the wave is clipped, from 0 to 1. It is shown in dB, as 20 log10 of this value.",
        ),
        Parameter::plain("voicing", 0.618, "How soft the corner is, from 0 (a hard clip) to 1 (softest)."),
        Parameter::plain(
            "mix",
            1.0,
            "How much of the clipped sound is in the output, from 0 (only the dry sound) to 1.",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(OneCornerClip::new(rate)),
    memory: |_| size_of::<OneCornerClip>(),
};

/// One channel's state: its last sample, and the targets `processReplacing` keeps in its locals.
#[derive(Clone, Copy, Default)]
struct Channel {
    last_sample: f64,
    pos_target: f64,
    neg_target: f64,
}

/// The plugin's state, in its names.
pub struct OneCornerClip {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    left: Channel,
    right: Channel,
    // What `begin` works out for the loop.
    input_gain: f64,
    pos_threshold: f64,
    neg_threshold: f64,
    voicing: f64,
    inverse_hardness: f64,
    wet: f64,
    dry: f64,
}

impl OneCornerClip {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.333_333_34,
            b: 0.966,
            c: 0.966,
            d: 0.618,
            e: 1.0,
            left: Channel::default(),
            right: Channel::default(),
            input_gain: 1.0,
            pos_threshold: 0.0,
            neg_threshold: 0.0,
            voicing: 0.0,
            inverse_hardness: 1.0,
            wet: 1.0,
            dry: 0.0,
        }
    }
}

impl Effect for OneCornerClip {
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
        let overallscale = common::overallscale(self.sample_rate);
        self.input_gain = libm::pow(10.0, ((f64::from(self.a) * 36.0) - 12.0) / 20.0);
        self.pos_threshold = f64::from(self.b);
        self.neg_threshold = -f64::from(self.c);
        for c in [&mut self.left, &mut self.right] {
            c.pos_target = self.pos_threshold;
            c.neg_target = self.neg_threshold;
        }
        let mut voicing = f64::from(self.d);
        #[allow(clippy::float_cmp)]
        if voicing == 0.618 {
            voicing = 0.618033988749894848204586;
        }
        if overallscale > 0.0 {
            voicing /= overallscale;
        }
        self.voicing = voicing.clamp(0.0, 1.0);
        self.inverse_hardness = 1.0 - self.voicing;
        self.wet = f64::from(self.e);
        self.dry = 1.0 - self.wet;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let dry_sample_l = f64::from(left);
        let dry_sample_r = f64::from(right);
        let mut input_l = dry_sample_l;
        let mut input_r = dry_sample_r;
        let mut clip_engage = if self.input_gain != 1.0 {
            input_l *= self.input_gain;
            input_r *= self.input_gain;
            true
        } else {
            false
        };
        let (voicing, inverse) = (self.voicing, self.inverse_hardness);
        let (pos, neg) = (self.pos_threshold, self.neg_threshold);
        for (c, x) in [(&mut self.left, &mut input_l), (&mut self.right, &mut input_r)] {
            if *x > c.pos_target {
                *x = (c.last_sample * voicing) + (pos * inverse);
                c.pos_target = *x;
                clip_engage = true;
            } else {
                c.pos_target = pos;
            }
        }
        for (c, x) in [(&mut self.left, &mut input_l), (&mut self.right, &mut input_r)] {
            if *x < c.neg_target {
                *x = (c.last_sample * voicing) + (neg * inverse);
                c.neg_target = *x;
                clip_engage = true;
            } else {
                c.neg_target = neg;
            }
        }
        self.left.last_sample = input_l;
        self.right.last_sample = input_r;
        if self.wet != 1.0 {
            input_l = (input_l * self.wet) + (dry_sample_l * self.dry);
            input_r = (input_r * self.wet) + (dry_sample_r * self.dry);
        }
        if !clip_engage {
            return [left, right];
        }
        [input_l as f32, input_r as f32]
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

    fn run(effect: &mut OneCornerClip, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn a_quiet_sound_is_untouched_and_a_loud_one_is_held_at_the_thresholds() {
        let quiet = |t: usize| 0.5 * libm::sinf(t as f32 * 0.02);
        let mut clip = OneCornerClip::new(44_100.0);
        // A third, as a float, is a hair over 0 dB: a gain of 1.00000003.
        for (t, s) in run(&mut clip, quiet, 5000).iter().enumerate() {
            assert!((s[0] - quiet(t)).abs() < 1e-6 && (s[1] + quiet(t)).abs() < 1e-6, "{t}");
        }
        // Driven 24 dB with the thresholds at 0.5 and 0.25, it never passes them by more than
        // the corner's first step.
        let mut clip = OneCornerClip::new(44_100.0);
        clip.set(0, 1.0);
        clip.set(1, 0.5);
        clip.set(2, 0.25);
        let out = run(&mut clip, quiet, 20_000);
        let top = out.iter().fold(0.0f32, |m, s| m.max(s[0]));
        let bottom = out.iter().fold(0.0f32, |m, s| m.min(s[0]));
        assert!(top <= 0.5 && top > 0.45, "{top}");
        assert!(bottom >= -0.25 && bottom < -0.2, "{bottom}");
    }
}

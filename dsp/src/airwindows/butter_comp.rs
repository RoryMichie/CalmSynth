//! Butter Comp, Airwindows' smooth, soft compressor (ButterComp2), ported from Surge's copy
//! (libs/airwindows/src/ButterComp2.h, ButterComp2.cpp, ButterComp2Proc.cpp; MIT, Chris Johnson).
//!
//! Each channel has separate gains for its positive and negative swings, each chasing
//! `1 / target^2`, where the target follows `(1 + x)^2` (or `(1 - x)^2`) the more slowly the
//! louder the last output was. Two sets of gains take turns on alternate samples, and the gain
//! for a sample is the two sides' blended by where the sample is between -1 and 1, which is what
//! makes it so smooth.
//!
//! ```text
//! gain = 10^(14 A / 20);  speed = 0.012 A / 135 / (1 + |last output|) / overallscale
//! target_pos <- target_pos (1 - speed) + (max(0, 1 + x gain))^2 speed     (and target_neg)
//! control_pos <- control_pos (1 - speed) + speed / target_pos^2, on positive samples
//! y = x gain (control_pos min(1, (1 + x)/2) + control_neg min(1, (1 - x)/2)) / makeup
//! makeup = 1 + (gain - 1) / 1.5;  then times 2 B, then the mix
//! ```
//!
//! Its parameters are from 0 to 1: compress, output (a gain of `2 B`, which the plugin shows in
//! dB, 0 dB at 0.5), and mix.
//!
//! Tested here (at no compression it is the sound itself, and at full compression a loud tone
//! is held below where it went in) and with every Airwindows kind in
//! testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "butter comp",
    name: "Butter Comp",
    title: "Butter Comp",
    category: "airwindows/dynamics",
    order: 30,
    about: "Airwindows' Butter Comp, ported directly from Surge XT. It's a very smooth, gentle compressor. It works on the positive and negative halves of the wave separately and blends them, so it compresses without pumping or grabbing. One control sets the amount, for an even, buttery density on anything.",
    parameters: &[
        Parameter::plain("compress", 0.0, "How much it compresses, from 0 (no compression) to 1 (dense)."),
        Parameter::plain(
            "output",
            0.5,
            "The output level, from 0 to 1. The gain is twice this value. It is shown in dB: 0 dB at 0.5 and +6 dB at 1.",
        ),
        Parameter::plain("mix", 1.0, "How much of the effect is in the output, from 0 (dry) to 1."),
    ],
    flush_denormals: false,
    make: |rate| Box::new(ButterComp::new(rate)),
    memory: |_| size_of::<ButterComp>(),
};

/// One channel's state: the plugin's `controlAposL`, `controlAnegL`, `controlBposL`,
/// `controlBnegL`, `targetposL`, `targetnegL`, `lastOutputL` (and `R`).
#[derive(Clone, Copy)]
struct Channel {
    control_apos: f64,
    control_aneg: f64,
    control_bpos: f64,
    control_bneg: f64,
    targetpos: f64,
    targetneg: f64,
    last_output: f64,
}

const CHANNEL: Channel = Channel {
    control_apos: 1.0,
    control_aneg: 1.0,
    control_bpos: 1.0,
    control_bneg: 1.0,
    targetpos: 1.0,
    targetneg: 1.0,
    last_output: 0.0,
};

/// The plugin's state, in its names.
pub struct ButterComp {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    left: Channel,
    right: Channel,
    flip: bool,
    // What `begin` works out for the loop.
    overallscale: f64,
    inputgain: f64,
    compfactor: f64,
    output: f64,
    wet: f64,
    dry: f64,
    outputgain: f64,
}

impl ButterComp {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.0,
            b: 0.5,
            c: 1.0,
            left: CHANNEL,
            right: CHANNEL,
            flip: false,
            overallscale: 1.0,
            inputgain: 1.0,
            compfactor: 0.0,
            output: 1.0,
            wet: 1.0,
            dry: 0.0,
            outputgain: 1.0,
        }
    }
}

/// One channel's gain for the driven sample `x`: updates its targets and controls and returns
/// the total multiplier.
#[inline(always)]
fn multiplier(c: &mut Channel, x: f64, flip: bool, compfactor: f64, overallscale: f64) -> f64 {
    let mut divisor = compfactor / (1.0 + c.last_output.abs());
    divisor /= overallscale;
    let remainder = divisor;
    divisor = 1.0 - divisor;
    let mut inputpos = x + 1.0;
    if inputpos < 0.0 {
        inputpos = 0.0;
    }
    let mut outputpos = inputpos / 2.0;
    if outputpos > 1.0 {
        outputpos = 1.0;
    }
    inputpos *= inputpos;
    c.targetpos *= divisor;
    c.targetpos += inputpos * remainder;
    let calcpos = libm::pow(1.0 / c.targetpos, 2.0);
    let mut inputneg = (-x) + 1.0;
    if inputneg < 0.0 {
        inputneg = 0.0;
    }
    let mut outputneg = inputneg / 2.0;
    if outputneg > 1.0 {
        outputneg = 1.0;
    }
    inputneg *= inputneg;
    c.targetneg *= divisor;
    c.targetneg += inputneg * remainder;
    let calcneg = libm::pow(1.0 / c.targetneg, 2.0);
    if x > 0.0 {
        if flip {
            c.control_apos *= divisor;
            c.control_apos += calcpos * remainder;
        } else {
            c.control_bpos *= divisor;
            c.control_bpos += calcpos * remainder;
        }
    } else if flip {
        c.control_aneg *= divisor;
        c.control_aneg += calcneg * remainder;
    } else {
        c.control_bneg *= divisor;
        c.control_bneg += calcneg * remainder;
    }
    if flip {
        (c.control_apos * outputpos) + (c.control_aneg * outputneg)
    } else {
        (c.control_bpos * outputpos) + (c.control_bneg * outputneg)
    }
}

impl Effect for ButterComp {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        self.overallscale = common::overallscale(self.sample_rate);
        let a = f64::from(self.a);
        self.inputgain = libm::pow(10.0, (a * 14.0) / 20.0);
        self.compfactor = 0.012 * (a / 135.0);
        self.output = f64::from(self.b) * 2.0;
        self.wet = f64::from(self.c);
        self.dry = 1.0 - self.wet;
        let mut outputgain = self.inputgain;
        outputgain -= 1.0;
        outputgain /= 1.5;
        outputgain += 1.0;
        self.outputgain = outputgain;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let dry_sample_l = f64::from(left);
        let dry_sample_r = f64::from(right);
        let mut input_l = dry_sample_l * self.inputgain;
        let mut input_r = dry_sample_r * self.inputgain;
        let total_l = multiplier(&mut self.left, input_l, self.flip, self.compfactor, self.overallscale);
        let total_r = multiplier(&mut self.right, input_r, self.flip, self.compfactor, self.overallscale);
        input_l *= total_l;
        input_l /= self.outputgain;
        input_r *= total_r;
        input_r /= self.outputgain;
        if self.output != 1.0 {
            input_l *= self.output;
            input_r *= self.output;
        }
        if self.wet != 1.0 {
            input_l = (input_l * self.wet) + (dry_sample_l * self.dry);
            input_r = (input_r * self.wet) + (dry_sample_r * self.dry);
        }
        self.left.last_output = input_l;
        self.right.last_output = input_r;
        self.flip = !self.flip;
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

    fn run(effect: &mut ButterComp, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn no_compression_is_the_sound_itself_and_full_compression_holds_a_loud_tone_down() {
        let x = |t: usize| 0.9 * libm::sinf(t as f32 * 0.02);
        let mut comp = ButterComp::new(44_100.0);
        for (t, s) in run(&mut comp, x, 5000).iter().enumerate() {
            assert_eq!(*s, [x(t), -x(t)]);
        }
        let mut comp = ButterComp::new(44_100.0);
        comp.set(0, 1.0);
        let out = run(&mut comp, x, 100_000);
        let peak = out[90_000..].iter().fold(0.0f32, |m, s| m.max(s[0].abs()));
        assert!(peak < 0.9, "{peak}");
    }
}

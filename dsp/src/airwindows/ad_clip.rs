//! AD Clip, Airwindows' loudness clipper (ADClip7), ported from Surge's copy
//! (libs/airwindows/src/ADClip7.h, ADClip7.cpp, ADClip7Proc.cpp; MIT, Chris Johnson).
//!
//! The sound, boosted, is clipped at a ceiling a hair under 0 dB that dips a little when it is hit
//! hard and creeps back, with each clipped edge softened against the sample before it. What the
//! clip cuts off (the overshoot) is kept in a delay line, and from it two corrections are added
//! back: a few taps a few samples apart, a crude high pass that restores the edge the clip took
//! off (enhance's highs), and a sum over prime-numbered taps hundreds of samples back, run
//! through soft sines and two one-pole low passes, that restores the weight of the lows. Soften
//! trades hardness of the clip for more of the lows.
//!
//! ```text
//! x = x 10^(18 A / 20);  overshoot = max(0, |x| - ceiling)
//! highs = adjust (taps at 1.84, 3.5, 5.0 samples, each 3 points), sin|highs (1 - soften')|
//! lows = subs (lows subs - 32 taps from 612 samples back) subs^2 + 32 taps from 1224 back ...
//! x += highs (1 - |x hardness|) + lows (1 - |x softness|), then clipped
//! softness = B (1 - golden ratio);  hardness = 1 - softness
//! ```
//!
//! Its boost is in dB, as the plugin shows it: `A = dB / 18`, from 0 to 18 dB. Soften and enhance
//! are from 0 to 1. Mode is a choice: normal; gain matched (the boost taken back out after the
//! clip); clipped only (what was clipped off, with the highs and lows made from it, to hear what
//! the clip is doing).
//!
//! As the plugin has it, its highs start at 0 at each call of the plugin (four samples, as Surge
//! calls it), which is heard only with no enhance, where they stay 0; and its delay line is
//! written twice, at a place and 11020 past it, and read past the place, so that a tap reaching
//! into the second copy reads one sample older than it would before the place wraps. Where it
//! differs: its
//! delay lines are cleared whole, where the constructor clears all but the last sample of each;
//! and the taps' offsets are held where they stay inside the lines, which they do at any rate up
//! to 384 kHz, where in the plugin they would read past them.
//!
//! Tested here (a quiet sound passes untouched, a loud one is held under the ceiling) and with
//! every Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter, Unit};

/// The length of each channel's delay line of overshoot.
const LENGTH: usize = 22200;
/// The lows' taps, in the order the plugin sums them.
const PRIMES: [usize; 32] = [
    127, 113, 109, 107, 103, 101, 97, 89, 83, 79, 73, 71, 67, 61, 59, 53, 47, 43, 41, 37, 31, 29, 23, 19, 17, 13, 11,
    7, 5, 3, 2, 1,
];
/// The farthest offset a tap may start at and stay in the line: the line, less its newest
/// half, less the farthest prime.
const MOST_OFFSET: i32 = (LENGTH - 1 - 127 - 11020) as i32;

pub const INFO: Info = Info {
    key: "ad clip",
    name: "AD Clip",
    title: "AD Clip",
    category: "airwindows/clipping",
    order: 10,
    about: "Airwindows' AD Clip, ported directly from Surge XT. It's a mastering clipper for loudness. It keeps the punch and edge that clipping would remove, by adding back highs and lows made from what it cut. Boost drives it, soften trades a hard clip for a softer, fuller one, and enhance sets how much is added back.",
    parameters: &[
        Parameter {
            name: "boost",
            rest: 0.0,
            unit: Unit::Natural {
                unit: "dB",
                lowest: 0.0,
                highest: 18.0,
                to_plain: |db| db / 18.0,
                from_plain: |a| a * 18.0,
            },
            about: "How hard the sound is driven into the clip, in dB, from 0 to 18.",
        },
        Parameter::plain(
            "soften",
            0.5,
            "How soft the clip's edges are, from 0 (hard) to 1 (soft, with more of the restored lows).",
        ),
        Parameter::plain(
            "enhance",
            0.5,
            "How much of the edge and weight that the clip removed is added back, from 0 (none) to 1.",
        ),
        Parameter::choice(
            "mode",
            0,
            &["normal", "gain matched", "clipped only"],
            "Normal. Gain matched removes the boost again after the clip. Clipped only plays just what the clip removes.",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(AdClip::new(rate)),
    memory: |_| size_of::<AdClip>() + 2 * LENGTH * size_of::<f32>(),
};

/// One channel's state, in the plugin's names (without their L and R).
struct Channel {
    last_sample: f64,
    b: Box<[f32]>,
    lows: f64,
    iir_lows_a: f64,
    iir_lows_b: f64,
    refclip: f64,
    /// The plugin's `highsL`, a local of `processReplacing` set to 0 at each call.
    highs: f64,
}

impl Channel {
    fn unbuffered() -> Self {
        Self {
            last_sample: 0.0,
            b: Box::default(),
            lows: 0.0,
            iir_lows_a: 0.0,
            iir_lows_b: 0.0,
            refclip: 0.99,
            highs: 0.0,
        }
    }
}

/// What `begin` works out for the loop.
#[derive(Clone, Copy)]
struct Settings {
    input_gain: f64,
    softness: f64,
    hardness: f64,
    highslift: f64,
    adjust: f64,
    subslift: f64,
    calibsubs: f64,
    invcalibsubs: f64,
    subs: f64,
    mode: i32,
    ref_h1: i32,
    ref_h2: i32,
    ref_h3: i32,
    ref_l1: i32,
    ref_l2: i32,
    fraction_h1: f64,
    fraction_h2: f64,
    fraction_h3: f64,
    minus_h1: f64,
    minus_h2: f64,
    minus_h3: f64,
}

/// The plugin's state, in its names.
pub struct AdClip {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    left: Channel,
    right: Channel,
    gcount: i32,
    settings: Settings,
}

impl AdClip {
    pub fn new(sample_rate: f64) -> Self {
        let mut clip = Self::unbuffered(sample_rate);
        clip.left.b = vec![0.0; LENGTH].into_boxed_slice();
        clip.right.b = vec![0.0; LENGTH].into_boxed_slice();
        clip
    }

    fn unbuffered(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.0,
            b: 0.5,
            c: 0.5,
            d: 0.0,
            left: Channel::unbuffered(),
            right: Channel::unbuffered(),
            gcount: 0,
            settings: Settings {
                input_gain: 1.0,
                softness: 0.0,
                hardness: 1.0,
                highslift: 0.0,
                adjust: 0.0,
                subslift: 0.0,
                calibsubs: 0.0,
                invcalibsubs: 1.0,
                subs: 0.0,
                mode: 1,
                ref_h1: 0,
                ref_h2: 0,
                ref_h3: 0,
                ref_l1: 0,
                ref_l2: 0,
                fraction_h1: 0.0,
                fraction_h2: 0.0,
                fraction_h3: 0.0,
                minus_h1: 1.0,
                minus_h2: 1.0,
                minus_h3: 1.0,
            },
        }
    }
}

/// The plugin's "interpolation hack" over three taps, worked in floats as it is:
/// `((b0 - b1) - (b1 - b2)) / 50`.
#[inline(always)]
fn hack(b: &[f32], t: usize) -> f64 {
    f64::from(((b[t] - b[t + 1]) - (b[t + 1] - b[t + 2])) / 50.0)
}

/// `sin|x|` scaled by `scale` inside, with x's sign (the sign of 0 being minus, as the plugin's).
#[inline(always)]
fn signed_sin(x: f64, scale: f64) -> f64 {
    let bridgerectifier = libm::sin(x.abs() * scale);
    if x > 0.0 { bridgerectifier } else { -bridgerectifier }
}

/// One channel's sample, from after the overshoot is written to the end.
#[inline(always)]
fn process(c: &mut Channel, mut input: f64, overshoot: f64, count: usize, s: &Settings) -> f64 {
    let b = &c.b;
    if s.highslift > 0.0 {
        let mut temp = count + s.ref_h3 as usize;
        let mut highs = -(f64::from(b[temp]) * s.minus_h3);
        highs -= f64::from(b[temp + 1]);
        highs -= f64::from(b[temp + 2]) * s.fraction_h3;
        highs += hack(b, temp);
        highs *= s.adjust;
        temp = count + s.ref_h2 as usize;
        highs += f64::from(b[temp]) * s.minus_h2;
        highs += f64::from(b[temp + 1]);
        highs += f64::from(b[temp + 2]) * s.fraction_h2;
        highs -= hack(b, temp);
        highs *= s.adjust;
        temp = count + s.ref_h1 as usize;
        highs -= f64::from(b[temp]) * s.minus_h1;
        highs -= f64::from(b[temp + 1]);
        highs -= f64::from(b[temp + 2]) * s.fraction_h1;
        highs += hack(b, temp);
        highs *= s.adjust;
        c.highs = highs;
    }
    c.highs = signed_sin(c.highs, s.hardness);
    if s.subslift > 0.0 {
        c.lows *= s.subs;
        let temp = count + s.ref_l1 as usize;
        for p in PRIMES {
            c.lows -= f64::from(b[temp + p]);
        }
        c.lows *= s.subs;
        c.lows *= s.subs;
        let temp = count + s.ref_l2 as usize;
        for p in PRIMES {
            c.lows += f64::from(b[temp + p]);
        }
        c.lows *= s.subs;
    }
    c.lows = signed_sin(c.lows, s.softness);
    c.iir_lows_a = (c.iir_lows_a * s.invcalibsubs) + (c.lows * s.calibsubs);
    c.lows = signed_sin(c.iir_lows_a, 1.0);
    c.iir_lows_b = (c.iir_lows_b * s.invcalibsubs) + (c.lows * s.calibsubs);
    c.lows = c.iir_lows_b;
    let bridgerectifier = libm::sin(c.lows.abs()) * 2.0;
    c.lows = if c.lows > 0.0 { bridgerectifier } else { -bridgerectifier };

    if s.highslift > 0.0 {
        input += c.highs * (1.0 - (input * s.hardness).abs());
    }
    if s.subslift > 0.0 {
        input += c.lows * (1.0 - (input * s.softness).abs());
    }
    let (hardness, softness) = (s.hardness, s.softness);
    if input > c.refclip && c.refclip > 0.9 {
        c.refclip -= 0.01;
    }
    if input < -c.refclip && c.refclip > 0.9 {
        c.refclip -= 0.01;
    }
    if c.refclip < 0.99 {
        c.refclip += 0.00001;
    }
    let refclip = c.refclip;
    if c.last_sample >= refclip {
        c.last_sample = if input < refclip { (refclip * hardness) + (input * softness) } else { refclip };
    }
    if c.last_sample <= -refclip {
        c.last_sample = if input > -refclip { (-refclip * hardness) + (input * softness) } else { -refclip };
    }
    if input > refclip {
        input = if c.last_sample < refclip { (refclip * hardness) + (c.last_sample * softness) } else { refclip };
    }
    if input < -refclip {
        input = if c.last_sample > -refclip { (-refclip * hardness) + (c.last_sample * softness) } else { -refclip };
    }
    c.last_sample = input;
    match s.mode {
        2 => input /= s.input_gain,
        3 => input = overshoot + c.highs + c.lows,
        _ => {}
    }
    if input > refclip {
        input = refclip;
    }
    if input < -refclip {
        input = -refclip;
    }
    input
}

impl Effect for AdClip {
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
        let overallscale = common::overallscale(self.sample_rate);
        let fp_old: f64 = 0.618033988749894848204586;
        let fp_new = 1.0 - fp_old;
        let (a, b, c) = (f64::from(self.a), f64::from(self.b), f64::from(self.c));
        let softness = b * fp_new;
        let highslift = 0.307 * c;
        let subslift = 0.796 * c;
        let calibsubs = subslift / 53.0;
        let mut offset_h1 = 1.84;
        offset_h1 *= overallscale;
        let offset_h2 = offset_h1 * 1.9;
        let offset_h3 = offset_h1 * 2.7;
        let mut offset_l1 = 612.0;
        offset_l1 *= overallscale;
        let offset_l2 = offset_l1 * 2.0;
        let reference = |offset: f64| (libm::floor(offset) as i32).min(MOST_OFFSET);
        let fraction_h1 = offset_h1 - libm::floor(offset_h1);
        let fraction_h2 = offset_h2 - libm::floor(offset_h2);
        let fraction_h3 = offset_h3 - libm::floor(offset_h3);
        self.settings = Settings {
            input_gain: libm::pow(10.0, (a * 18.0) / 20.0),
            softness,
            hardness: 1.0 - softness,
            highslift,
            adjust: libm::pow(highslift, 3.0) * 0.416,
            subslift,
            calibsubs,
            invcalibsubs: 1.0 - calibsubs,
            subs: 0.81 + (calibsubs * 2.0),
            mode: libm::floor(f64::from(self.d) * 2.999) as i32 + 1,
            ref_h1: reference(offset_h1),
            ref_h2: reference(offset_h2),
            ref_h3: reference(offset_h3),
            ref_l1: reference(offset_l1),
            ref_l2: reference(offset_l2),
            fraction_h1,
            fraction_h2,
            fraction_h3,
            minus_h1: 1.0 - fraction_h1,
            minus_h2: 1.0 - fraction_h2,
            minus_h3: 1.0 - fraction_h3,
        };
        self.left.highs = 0.0;
        self.right.highs = 0.0;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let s = self.settings;
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        if s.input_gain != 1.0 {
            input_l *= s.input_gain;
            input_r *= s.input_gain;
        }
        let overshoot_l = (input_l.abs() - self.left.refclip).max(0.0);
        let overshoot_r = (input_r.abs() - self.right.refclip).max(0.0);
        if self.gcount < 0 || self.gcount > 11020 {
            self.gcount = 11020;
        }
        let count = self.gcount as usize;
        self.left.b[count + 11020] = overshoot_l as f32;
        self.left.b[count] = overshoot_l as f32;
        self.right.b[count + 11020] = overshoot_r as f32;
        self.right.b[count] = overshoot_r as f32;
        self.gcount -= 1;
        let out_l = process(&mut self.left, input_l, overshoot_l, count, &s);
        let out_r = process(&mut self.right, input_r, overshoot_r, count, &s);
        [out_l as f32, out_r as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered(self.sample_rate);
        std::mem::swap(&mut fresh.left.b, &mut self.left.b);
        std::mem::swap(&mut fresh.right.b, &mut self.right.b);
        fresh.left.b.fill(0.0);
        fresh.right.b.fill(0.0);
        (fresh.a, fresh.b, fresh.c, fresh.d) = (self.a, self.b, self.c, self.d);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut AdClip, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn a_quiet_sound_passes_and_a_loud_one_is_held_under_the_ceiling() {
        // Under the ceiling nothing is clipped and nothing is added back.
        let quiet = |t: usize| 0.5 * libm::sinf(t as f32 * 0.02);
        let mut clip = AdClip::new(44_100.0);
        for (t, s) in run(&mut clip, quiet, 5000).iter().enumerate() {
            assert_eq!(*s, [quiet(t), -quiet(t)]);
        }
        // Boosted 18 dB it is clipped, never past 0.99.
        let mut clip = AdClip::new(44_100.0);
        clip.set(0, 1.0);
        let out = run(&mut clip, quiet, 20_000);
        let peak = out.iter().fold(0.0f32, |m, s| m.max(s[0].abs()));
        assert!(peak <= 0.99 && peak > 0.9, "{peak}");
    }
}

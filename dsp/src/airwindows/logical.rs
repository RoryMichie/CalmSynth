//! Logical, Airwindows' stereo-linked bus compressor (Logical 4), ported from Surge's copy
//! (libs/airwindows/src/Logical4.h, Logical4.cpp, Logical4Proc.cpp; MIT, Chris Johnson).
//!
//! It is up to three compressors in a row, each the compressor of ButterComp with a Power Sag
//! before it, and its ratio picks how many of them are heard: the ratio's square root, less one,
//! from 0 to 3, is a whole part, which stage to start from, and a fraction, how far towards the
//! next stage to blend.
//!
//! ```text
//! ratio = sqrt(15 B^2 + 1) - 1, held to 0..2.99999; stage = floor(ratio); blend = ratio - stage
//! out = mix of (dry, A), (A, B), or (B, C) by blend, as stage is 0, 1, or 2
//!
//! each Power Sag: a running sum over a few samples of |x| (less a little for each channel's
//!     own compression) bends the sound toward sin|x| (thin) or 1 - cos|x| (fat)
//! each compressor: separate gains for positive and negative swings, chasing 1 / target^2
//!     where target follows x^2 the faster the louder it is; two sets of gains (A and B)
//!     taken on alternate samples, each channel's gains pulled down to the other's
//!     where the other is lower, so the two channels are linked
//! ```
//!
//! The threshold is an input gain the compressors work on, taken back out after them; the
//! makeup gain comes after the stages are blended, and then the mix.
//!
//! Its parameters in natural units, as the plugin shows them: threshold, `A = (dB + 20) / 40`;
//! ratio, `B = sqrt((ratio - 1) / 15)` (from 1:1 to 16:1); attack, `C = sqrt((ms - 1) / 99)`
//! (from 1 to 100 ms); makeup gain, `D = (dB + 20) / 40`. The mix is from 0 to 1.
//!
//! Faithful to the plugin's slips: the third compressor's right channel chases the left's
//! positive target (`targetposCL`) and reads its own (`targetposCR`), which so stays at 1; its
//! third Power Sags read back by the second's offset (the same length). The plugin adds no
//! dither. Where it differs: the Power Sags' arrays are cleared whole, where the constructor
//! clears all but the last sample of each (which is never read).
//!
//! Tested here (a ratio of 1:1 or a mix of 0 gives back the sound itself; a loud sound at the
//! hardest settings comes out quieter) and with every Airwindows kind in
//! testing/tests/airwindows.rs.

use super::common::{self, zeros};
use super::{Effect, Info, Parameter, Unit};

/// The length of each Power Sag's array.
const SAG: usize = 1000;
const FP_OLD: f64 = 0.618033988749894848204586;
const FP_NEW: f64 = 1.0 - FP_OLD;
const INTENSITY: f64 = 0.0445556;
const POWER_SAG: f64 = 0.003300223685324102874217;

pub const INFO: Info = Info {
    key: "logical",
    name: "Logical",
    title: "Logical",
    category: "airwindows/dynamics",
    order: 50,
    about: "Airwindows' Logical, ported directly from Surge XT. It's a stereo bus compressor in the style of a classic console's, built from up to three soft compressors in series. Its two channels are linked, so the stereo image stays stable. It is gentle at low ratios and dense at high ones. Use it to glue a mix or a group together.",
    parameters: &[
        Parameter {
            name: "threshold",
            rest: 0.5,
            unit: Unit::Natural {
                unit: "dB",
                lowest: -20.0,
                highest: 20.0,
                to_plain: |db| (db + 20.0) / 40.0,
                from_plain: |a| a * 40.0 - 20.0,
            },
            about: "The level where compression starts, in dB, from -20 to 20. Lower values compress more.",
        },
        Parameter {
            name: "ratio",
            rest: 0.2,
            unit: Unit::Natural {
                unit: ":1",
                lowest: 1.0,
                highest: 16.0,
                to_plain: |ratio| libm::sqrtf(((ratio - 1.0) / 15.0).max(0.0)),
                from_plain: |b| b * b * 15.0 + 1.0,
            },
            about: "How hard it compresses, from 1:1 (no compression) to 16:1. As the ratio rises, the second and third compressors are brought in.",
        },
        Parameter {
            name: "attack",
            rest: 0.19202020202020202,
            unit: Unit::Natural {
                unit: "ms",
                lowest: 1.0,
                highest: 100.0,
                to_plain: |ms| libm::sqrtf(((ms - 1.0) / 99.0).max(0.0)),
                from_plain: |c| c * c * 99.0 + 1.0,
            },
            about: "How quickly the first two compressors react, from 1 to 100 ms.",
        },
        Parameter {
            name: "makeup gain",
            rest: 0.5,
            unit: Unit::Natural {
                unit: "dB",
                lowest: -20.0,
                highest: 20.0,
                to_plain: |db| (db + 20.0) / 40.0,
                from_plain: |d| d * 40.0 - 20.0,
            },
            about: "The level after compression, in dB, from -20 to 20.",
        },
        Parameter::plain(
            "mix",
            1.0,
            "How much of the compressed sound is in the output, from 0 (only the dry sound) to 1.",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(Logical::new(rate)),
    memory: |_| size_of::<Logical>() + 6 * SAG * size_of::<f64>(),
};

/// One compressor's state in one channel: the plugin's `controlAposL`, `controlAnegL`,
/// `controlBposL`, `controlBnegL`, `targetposL`, `targetnegL`, `avgAL`, `nvgAL` (and the B and C
/// stages' and the right channel's).
#[derive(Clone, Copy)]
struct Stage {
    control_apos: f64,
    control_aneg: f64,
    control_bpos: f64,
    control_bneg: f64,
    targetpos: f64,
    targetneg: f64,
    avg: f64,
    nvg: f64,
}

const STAGE: Stage = Stage {
    control_apos: 1.0,
    control_aneg: 1.0,
    control_bpos: 1.0,
    control_bneg: 1.0,
    targetpos: 1.0,
    targetneg: 1.0,
    avg: 0.0,
    nvg: 0.0,
};

impl Stage {
    /// What its Power Sag takes off for its compression: `controlApos + controlBpos + controlAneg
    /// + controlBneg`.
    #[inline(always)]
    fn sum(&self) -> f64 {
        self.control_apos + self.control_bpos + self.control_aneg + self.control_bneg
    }
}

/// The plugin's state, in its names.
pub struct Logical {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    /// The three compressors, A, B, C, each in the left and right channel.
    stages: [[Stage; 2]; 3],
    /// The Power Sags' arrays: `dL`, `bL`, `cL`, then `dR`, `bR`, `cR`.
    sags: [Box<[f64]>; 6],
    /// The Power Sags' controls in the same order.
    controls: [f64; 6],
    gcount: i32,
    fp_flip: bool,
    // What `begin` works out for the loop.
    inputgain: f64,
    compoutgain: f64,
    remainder: f64,
    divisor: f64,
    remainder_b: f64,
    divisor_b: f64,
    remainder_c: f64,
    divisor_c: f64,
    offset_a: i32,
    offset_b: i32,
    offset_c: i32,
    ratio: f64,
    ratioselector: i32,
    inv_ratio: f64,
    outputgain: f64,
    wet: f64,
    dry: f64,
}

impl Logical {
    pub fn new(sample_rate: f64) -> Self {
        Self { sags: std::array::from_fn(|_| zeros(SAG)), ..Self::unbuffered(sample_rate) }
    }

    /// Everything as the constructor sets it but the Power Sags' arrays, which are empty.
    fn unbuffered(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.5,
            b: 0.2,
            c: 0.19202020202020202,
            d: 0.5,
            e: 1.0,
            stages: [[STAGE; 2]; 3],
            sags: std::array::from_fn(|_| Box::default()),
            controls: [0.0; 6],
            gcount: 0,
            fp_flip: true,
            inputgain: 1.0,
            compoutgain: 1.0,
            remainder: 0.0,
            divisor: 1.0,
            remainder_b: 0.0,
            divisor_b: 1.0,
            remainder_c: 0.0,
            divisor_c: 1.0,
            offset_a: 1,
            offset_b: 1,
            offset_c: 1,
            ratio: 0.0,
            ratioselector: 0,
            inv_ratio: 1.0,
            outputgain: 1.0,
            wet: 1.0,
            dry: 0.0,
        }
    }
}

/// One Power Sag on `x`: writes into `buf` at `gcount`, reads back `read` samples on, divides by
/// `offset`; `sum` is its channel's compressor's [`Stage::sum`].
#[inline(always)]
fn power_sag(x: &mut f64, buf: &mut [f64], control: &mut f64, gcount: usize, read: i32, offset: i32, sum: f64) {
    let value = x.abs() * (INTENSITY - (sum * POWER_SAG));
    buf[gcount + 499] = value;
    buf[gcount] = value;
    *control += buf[gcount] / f64::from(offset);
    *control -= buf[gcount + read as usize] / f64::from(offset);
    *control -= 0.000001;
    let mut clamp = 1.0;
    if *control < 0.0 {
        *control = 0.0;
    }
    if *control > 1.0 {
        clamp -= *control - 1.0;
        *control = 1.0;
    }
    if clamp < 0.5 {
        clamp = 0.5;
    }
    let thickness = ((1.0 - *control) * 2.0) - 1.0;
    let out = thickness.abs();
    let mut bridgerectifier = x.abs();
    if bridgerectifier > 1.57079633 {
        bridgerectifier = 1.57079633;
    }
    if thickness > 0.0 {
        bridgerectifier = libm::sin(bridgerectifier);
    } else {
        bridgerectifier = 1.0 - libm::cos(bridgerectifier);
    }
    if *x > 0.0 {
        *x = (*x * (1.0 - out)) + (bridgerectifier * out);
    } else {
        *x = (*x * (1.0 - out)) - (bridgerectifier * out);
    }
    if clamp != 1.0 {
        *x *= clamp;
    }
}

/// One compressor on `x` in the channel `s`, linked to the other channel's `o`; returns its output
/// (`x / compoutgain`), leaving `x` compressed. `crossed`: the plugin's slip in the third
/// compressor's right channel, which chases `o`'s positive target and reads its own.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn compress(
    x: &mut f64,
    s: &mut Stage,
    o: &mut Stage,
    remainder: f64,
    divisor: f64,
    flip: bool,
    compoutgain: f64,
    crossed: bool,
) -> f64 {
    let mut inputpos = (*x * FP_OLD) + (s.avg * FP_NEW) + 1.0;
    s.avg = *x;
    if inputpos < 0.001 {
        inputpos = 0.001;
    }
    let mut outputpos = inputpos / 2.0;
    if outputpos > 1.0 {
        outputpos = 1.0;
    }
    inputpos *= inputpos;
    let mut dynamic_remainder = remainder * (inputpos + 1.0);
    if dynamic_remainder > 1.0 {
        dynamic_remainder = 1.0;
    }
    let mut dynamic_divisor = 1.0 - dynamic_remainder;
    let target = if crossed { &mut o.targetpos } else { &mut s.targetpos };
    *target *= dynamic_divisor;
    *target += inputpos * dynamic_remainder;
    let calcpos = libm::pow(1.0 / s.targetpos, 2.0);

    let mut inputneg = (-*x * FP_OLD) + (s.nvg * FP_NEW) + 1.0;
    s.nvg = -*x;
    if inputneg < 0.001 {
        inputneg = 0.001;
    }
    let mut outputneg = inputneg / 2.0;
    if outputneg > 1.0 {
        outputneg = 1.0;
    }
    inputneg *= inputneg;
    dynamic_remainder = remainder * (inputneg + 1.0);
    if dynamic_remainder > 1.0 {
        dynamic_remainder = 1.0;
    }
    dynamic_divisor = 1.0 - dynamic_remainder;
    s.targetneg *= dynamic_divisor;
    s.targetneg += inputneg * dynamic_remainder;
    let calcneg = libm::pow(1.0 / s.targetneg, 2.0);

    if *x > 0.0 {
        if flip {
            s.control_apos *= divisor;
            s.control_apos += calcpos * remainder;
            if o.control_apos > s.control_apos {
                o.control_apos = (o.control_apos + s.control_apos) * 0.5;
            }
        } else {
            s.control_bpos *= divisor;
            s.control_bpos += calcpos * remainder;
            if o.control_bpos > s.control_bpos {
                o.control_bpos = (o.control_bpos + s.control_bpos) * 0.5;
            }
        }
    } else if flip {
        s.control_aneg *= divisor;
        s.control_aneg += calcneg * remainder;
        if o.control_aneg > s.control_aneg {
            o.control_aneg = (o.control_aneg + s.control_aneg) * 0.5;
        }
    } else {
        s.control_bneg *= divisor;
        s.control_bneg += calcneg * remainder;
        if o.control_bneg > s.control_bneg {
            o.control_bneg = (o.control_bneg + s.control_bneg) * 0.5;
        }
    }
    let totalmultiplier = if flip {
        (s.control_apos * outputpos) + (s.control_aneg * outputneg)
    } else {
        (s.control_bpos * outputpos) + (s.control_bneg * outputneg)
    };
    if totalmultiplier != 1.0 {
        *x *= totalmultiplier;
    }
    if *x > 36.0 {
        *x = 36.0;
    }
    if *x < -36.0 {
        *x = -36.0;
    }
    *x / compoutgain
}

impl Effect for Logical {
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
        let (a, d, e) = (f64::from(self.a), f64::from(self.d), f64::from(self.e));
        // The plugin squares B and C in floats.
        let (b_squared, c_squared) = (f64::from(self.b * self.b), f64::from(self.c * self.c));
        self.inputgain = libm::pow(10.0, (-((a * 40.0) - 20.0)) / 20.0);
        self.compoutgain = self.inputgain;
        let mut attackspeed = (c_squared * 99.0) + 1.0;
        attackspeed = 10.0 / libm::sqrt(attackspeed);
        let mut divisor = 0.000782 * attackspeed;
        divisor /= overallscale;
        self.remainder = divisor;
        self.divisor = 1.0 - divisor;
        let mut divisor_b = 0.000819 * attackspeed;
        divisor_b /= overallscale;
        self.remainder_b = divisor_b;
        self.divisor_b = 1.0 - divisor_b;
        let mut divisor_c = 0.000857;
        divisor_c /= overallscale;
        self.remainder_c = divisor_c * attackspeed;
        self.divisor_c = 1.0 - divisor_c;
        let offset = |depth: f64| ((depth * overallscale) as i32).clamp(1, 498);
        self.offset_a = offset(2.42);
        self.offset_b = offset(2.42);
        self.offset_c = offset(2.42);
        let mut ratio = libm::sqrt((b_squared * 15.0) + 1.0) - 1.0;
        if ratio > 2.99999 {
            ratio = 2.99999;
        }
        if ratio < 0.0 {
            ratio = 0.0;
        }
        self.ratioselector = libm::floor(ratio) as i32;
        ratio -= f64::from(self.ratioselector);
        self.ratio = ratio;
        self.inv_ratio = 1.0 - ratio;
        self.outputgain = libm::pow(10.0, ((d * 40.0) - 20.0) / 20.0);
        self.wet = e;
        self.dry = 1.0 - e;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        let dry_sample_l: f32 = left;
        let dry_sample_r: f32 = right;
        let (mut out_bl, mut out_cl) = (0.0, 0.0);
        let (mut out_br, mut out_cr) = (0.0, 0.0);
        let flip = self.fp_flip;

        self.gcount -= 1;
        if self.gcount < 0 || self.gcount > 499 {
            self.gcount = 499;
        }
        let g = self.gcount as usize;
        // The sags' arrays and controls: dL, bL, cL, dR, bR, cR.
        let [dl, bl, cl, dr, br, cr] = &mut self.sags;
        let [ctl_dl, ctl_bl, ctl_cl, ctl_dr, ctl_br, ctl_cr] = &mut self.controls;

        let [sl, sr] = &mut self.stages[0];
        power_sag(&mut input_l, dl, ctl_dl, g, self.offset_a, self.offset_a, sl.sum());
        power_sag(&mut input_r, dr, ctl_dr, g, self.offset_a, self.offset_a, sr.sum());
        if self.inputgain != 1.0 {
            input_l *= self.inputgain;
        }
        let out_al = compress(&mut input_l, sl, sr, self.remainder, self.divisor, flip, self.compoutgain, false);
        if self.inputgain != 1.0 {
            input_r *= self.inputgain;
        }
        let out_ar = compress(&mut input_r, sr, sl, self.remainder, self.divisor, flip, self.compoutgain, false);

        if self.ratioselector > 0 {
            let [sl, sr] = &mut self.stages[1];
            power_sag(&mut input_l, bl, ctl_bl, g, self.offset_b, self.offset_b, sl.sum());
            power_sag(&mut input_r, br, ctl_br, g, self.offset_b, self.offset_b, sr.sum());
            out_bl = compress(&mut input_l, sl, sr, self.remainder_b, self.divisor_b, flip, self.compoutgain, false);
            out_br = compress(&mut input_r, sr, sl, self.remainder_b, self.divisor_b, flip, self.compoutgain, false);
            if self.ratioselector > 1 {
                let [sl, sr] = &mut self.stages[2];
                // The plugin reads the third sags back by offsetB and divides by offsetC.
                power_sag(&mut input_l, cl, ctl_cl, g, self.offset_b, self.offset_c, sl.sum());
                power_sag(&mut input_r, cr, ctl_cr, g, self.offset_b, self.offset_c, sr.sum());
                out_cl =
                    compress(&mut input_l, sl, sr, self.remainder_c, self.divisor_c, flip, self.compoutgain, false);
                out_cr = compress(&mut input_r, sr, sl, self.remainder_c, self.divisor_c, flip, self.compoutgain, true);
            }
        }

        let (ratio, inv_ratio) = (self.ratio, self.inv_ratio);
        match self.ratioselector {
            0 => {
                input_l = (f64::from(dry_sample_l) * inv_ratio) + (out_al * ratio);
                input_r = (f64::from(dry_sample_r) * inv_ratio) + (out_ar * ratio);
            }
            1 => {
                input_l = (out_al * inv_ratio) + (out_bl * ratio);
                input_r = (out_ar * inv_ratio) + (out_br * ratio);
            }
            _ => {
                input_l = (out_bl * inv_ratio) + (out_cl * ratio);
                input_r = (out_br * inv_ratio) + (out_cr * ratio);
            }
        }
        if self.outputgain != 1.0 {
            input_l *= self.outputgain;
            input_r *= self.outputgain;
        }
        if self.wet != 1.0 {
            input_l = (input_l * self.wet) + (f64::from(dry_sample_l) * self.dry);
            input_r = (input_r * self.wet) + (f64::from(dry_sample_r) * self.dry);
        }
        self.fp_flip = !self.fp_flip;
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered(self.sample_rate);
        std::mem::swap(&mut fresh.sags, &mut self.sags);
        for sag in &mut fresh.sags {
            sag.fill(0.0);
        }
        (fresh.a, fresh.b, fresh.c, fresh.d, fresh.e) = (self.a, self.b, self.c, self.d, self.e);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut Logical, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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

    fn sine(t: usize) -> f32 {
        0.9 * libm::sinf(t as f32 * 0.03)
    }

    #[test]
    fn a_ratio_of_one_or_no_mix_is_the_sound_itself() {
        let mut logical = Logical::new(44_100.0);
        logical.set(1, 0.0);
        for (t, s) in run(&mut logical, sine, 5000).iter().enumerate() {
            assert_eq!(*s, [sine(t), -sine(t)]);
        }
        let mut logical = Logical::new(44_100.0);
        logical.set(0, 0.0);
        logical.set(1, 1.0);
        logical.set(4, 0.0);
        for (t, s) in run(&mut logical, sine, 5000).iter().enumerate() {
            assert_eq!(*s, [sine(t), -sine(t)]);
        }
    }

    #[test]
    fn a_loud_sound_comes_out_quieter_at_the_hardest_settings() {
        let mut logical = Logical::new(44_100.0);
        logical.set(0, 0.0);
        logical.set(1, 1.0);
        let out = run(&mut logical, sine, 20_000);
        let energy = |s: &[[f32; 2]]| s.iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>();
        let input: Vec<[f32; 2]> = (10_000..20_000).map(|t| [sine(t), 0.0]).collect();
        assert!(energy(&out[10_000..]) < energy(&input) * 0.5, "{} {}", energy(&out[10_000..]), energy(&input));
    }
}

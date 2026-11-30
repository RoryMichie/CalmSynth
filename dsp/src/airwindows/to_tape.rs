//! To Tape, Airwindows' tape simulation (ToTape6), ported from Surge's copy
//! (libs/airwindows/src/ToTape6.h, ToTape6.cpp, ToTape6Proc.cpp; MIT, Chris Johnson).
//!
//! The sound is cut by the input gain where that is below 0 dB, then wobbled in pitch by a short
//! delay swept by a sine whose speed drifts (the flutter). Even and odd samples then take turns
//! through two copies of the tape's filters, which smooths the highs a little: a one-pole low
//! pass splits off the highs, a resonant band pass well down in the bass makes the head bump, and
//! the sound itself goes through a sine, a band pass, and an arcsine. The input gain is applied
//! after that where it is above 0 dB; the highs are softened by a cosine curve of their own size,
//! the head bump added, and the result goes through the Mojo curve before the difference the
//! filters made is added back (Airwindows' UnBox). Then the output gain, a soft clip just under
//! full scale (ADClip) and a hard one at 0.99, and the mix.
//!
//! ```text
//! inputgain = 10^((24 A - 12) / 20)               -12 to 12 dB
//! roll = (1 - 0.45 B^2) / overallscale            the softening low pass
//! headbump = C / 4 * inputgain
//! depth = 70 D^2 overallscale                     flutter, in samples of delay
//! outputgain = 10^((24 E - 12) / 20)
//! mojo(x) = sin(x |x|^(1/4) pi / 2) / |x|^(1/4)
//! ```
//!
//! Input gain and output gain are in dB, as the plugin shows them: `A = dB / 24 + 0.5`.
//!
//! The plugin's random state is seeded 17 and never stepped while processing, so the flutter's
//! next speed, which it draws from it, is always the same; so it is here. It adds no dither.
//!
//! Where it differs from the plugin: its delay is read at its place wrapped into the 500 samples
//! it holds, where at rates of about 170 kHz and more with much flutter the plugin would read past
//! its end.
//!
//! Tested here (fully dry it is the sound; at its defaults, silence stays silence; a loud sine is
//! held under 0.99) and with every Airwindows kind in
//! testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter, Unit};
use std::f64::consts::PI;

const DB: Unit = Unit::Natural {
    unit: "dB",
    lowest: -12.0,
    highest: 12.0,
    to_plain: |db| db / 24.0 + 0.5,
    from_plain: |a| (a - 0.5) * 24.0,
};

pub const INFO: Info = Info {
    key: "to tape",
    name: "To Tape",
    title: "To Tape",
    category: "airwindows/tape",
    order: 462,
    about: "Airwindows' To Tape, ported directly from Surge XT. It's a whole tape machine in one effect. It has a gentle saturation that flattens peaks softly, a low resonant head bump that fattens the bass, softened highs, wow and flutter that wobble the pitch, and a soft clip at the end. Put it on anything to make it sound as if it was recorded to tape and played back.",
    parameters: &[
        Parameter {
            name: "input gain",
            rest: 0.5,
            unit: DB,
            about: "How hard the tape is driven, in dB, from -12 to 12.",
        },
        Parameter::plain(
            "soften",
            0.5,
            "How much the highs are rounded off, from 0 to 1. Loud high frequencies are rounded more than quiet ones.",
        ),
        Parameter::plain("head bump", 0.5, "How much of the tape head's low resonance is added, from 0 to 1."),
        Parameter::plain(
            "flutter",
            0.5,
            "How deep the tape's pitch wobble is, from 0 (steady) to 1 (a deep, wandering wow).",
        ),
        Parameter {
            name: "output gain",
            rest: 0.5,
            unit: DB,
            about: "The level after the tape, in dB, from -12 to 12.",
        },
        Parameter::plain("mix", 1.0, "How much of the tape sound is in the output, from 0 (dry) to 1 (all tape)."),
    ],
    flush_denormals: false,
    make: |rate| Box::new(ToTape::new(rate)),
    memory: |_| size_of::<ToTape>(),
};

/// The plugin's state, in its names.
pub struct ToTape {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
    d_l: [f64; 502],
    d_r: [f64; 502],
    gcount: i32,
    rateof: f64,
    sweep: f64,
    nextmax: f64,
    iir_mid_roller_al: f64,
    iir_mid_roller_bl: f64,
    iir_head_bump_al: f64,
    iir_head_bump_bl: f64,
    iir_mid_roller_ar: f64,
    iir_mid_roller_br: f64,
    iir_head_bump_ar: f64,
    iir_head_bump_br: f64,
    biquad_al: [f64; 9],
    biquad_bl: [f64; 9],
    biquad_cl: [f64; 9],
    biquad_dl: [f64; 9],
    biquad_ar: [f64; 9],
    biquad_br: [f64; 9],
    biquad_cr: [f64; 9],
    biquad_dr: [f64; 9],
    flip: bool,
    last_sample_l: f64,
    last_sample_r: f64,
    fpd: u32,
    // What `begin` works out for the loop.
    inputgain: f64,
    roll_amount: f64,
    head_bump_control: f64,
    head_bump_freq: f64,
    depth: f64,
    fluttertrim: f64,
    outputgain: f64,
    wet: f64,
}

impl ToTape {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.5,
            b: 0.5,
            c: 0.5,
            d: 0.5,
            e: 0.5,
            f: 1.0,
            d_l: [0.0; 502],
            d_r: [0.0; 502],
            gcount: 0,
            rateof: 0.5,
            sweep: PI,
            nextmax: 0.5,
            iir_mid_roller_al: 0.0,
            iir_mid_roller_bl: 0.0,
            iir_head_bump_al: 0.0,
            iir_head_bump_bl: 0.0,
            iir_mid_roller_ar: 0.0,
            iir_mid_roller_br: 0.0,
            iir_head_bump_ar: 0.0,
            iir_head_bump_br: 0.0,
            biquad_al: [0.0; 9],
            biquad_bl: [0.0; 9],
            biquad_cl: [0.0; 9],
            biquad_dl: [0.0; 9],
            biquad_ar: [0.0; 9],
            biquad_br: [0.0; 9],
            biquad_cr: [0.0; 9],
            biquad_dr: [0.0; 9],
            flip: false,
            last_sample_l: 0.0,
            last_sample_r: 0.0,
            fpd: 17,
            inputgain: 1.0,
            roll_amount: 0.0,
            head_bump_control: 0.0,
            head_bump_freq: 0.0,
            depth: 0.0,
            fluttertrim: 0.0,
            outputgain: 1.0,
            wet: 1.0,
        }
    }
}

/// The plugin's interleaved biquad, one sample through it.
#[inline(always)]
fn biquad(b: &mut [f64; 9], x: f64) -> f64 {
    let temp = (x * b[2]) + b[7];
    b[7] = (x * b[3]) - (temp * b[5]) + b[8];
    b[8] = (x * b[4]) - (temp * b[6]);
    temp
}

/// The head bump of one channel and one of its two filters: `iir` its state, `bq` its band pass.
#[inline(always)]
fn head_bump(iir: &mut f64, bq: &mut [f64; 9], x: f64, freq: f64) {
    *iir += x * 0.05;
    *iir -= *iir * *iir * *iir * freq;
    *iir = libm::sin(*iir);
    *iir = biquad(bq, *iir).clamp(-1.0, 1.0);
    *iir = libm::asin(*iir);
}

/// The sound of one channel through the sine, the band pass `bq`, and the arcsine.
#[inline(always)]
fn tape(bq: &mut [f64; 9], x: f64) -> f64 {
    let x = libm::sin(x);
    let x = biquad(bq, x);
    let x = if x > 1.0 { 1.0 } else { x };
    let x = if x < -1.0 { -1.0 } else { x };
    libm::asin(x)
}

/// The softening of one channel's highs, by polarity.
#[inline(always)]
fn soften(x: f64, highs: f64) -> f64 {
    let mut apply = highs.abs() * 1.57079633;
    if apply > 1.57079633 {
        apply = 1.57079633;
    }
    apply = 1.0 - libm::cos(apply);
    let mut x = x;
    if highs > 0.0 {
        x -= apply;
    }
    if highs < 0.0 {
        x += apply;
    }
    x
}

/// The head bump's two filters drawn in towards 0 by `suppress`.
#[inline(always)]
fn restrain(iir: &mut f64, suppress: f64) {
    if *iir > suppress {
        *iir -= suppress;
    }
    if *iir < -suppress {
        *iir += suppress;
    }
}

/// The Mojo curve, after a clip at 1.
#[inline(always)]
fn mojo(x: f64) -> f64 {
    let x = x.clamp(-1.0, 1.0);
    let mojo = libm::pow(x.abs(), 0.25);
    if mojo > 0.0 { libm::sin(x * mojo * PI * 0.5) / mojo } else { x }
}

/// ADClip: a soft clip at `refclip` that remembers the last sample.
#[inline(always)]
fn adclip(x: f64, last: &mut f64) -> f64 {
    const REFCLIP: f64 = 0.99;
    const SOFTNESS: f64 = 0.618033988749894848204586;
    let mut x = x;
    if *last >= REFCLIP {
        *last = if x < REFCLIP { (REFCLIP * SOFTNESS) + (x * (1.0 - SOFTNESS)) } else { REFCLIP };
    }
    if *last <= -REFCLIP {
        *last = if x > -REFCLIP { (-REFCLIP * SOFTNESS) + (x * (1.0 - SOFTNESS)) } else { -REFCLIP };
    }
    if x > REFCLIP {
        x = if *last < REFCLIP { (REFCLIP * SOFTNESS) + (*last * (1.0 - SOFTNESS)) } else { REFCLIP };
    }
    if x < -REFCLIP {
        x = if *last > -REFCLIP { (-REFCLIP * SOFTNESS) + (*last * (1.0 - SOFTNESS)) } else { -REFCLIP };
    }
    *last = x;
    x
}

/// A band pass's coefficients set in each of `filters`, as the plugin sets them.
fn set_band(filters: [&mut [f64; 9]; 4], freq: f64, q: f64) {
    let k = libm::tan(PI * freq);
    let norm = 1.0 / (1.0 + k / q + k * k);
    let a0 = k / q * norm;
    let b1 = 2.0 * (k * k - 1.0) * norm;
    let b2 = (1.0 - k / q + k * k) * norm;
    for f in filters {
        f[0] = freq;
        f[1] = q;
        f[2] = a0;
        f[4] = -a0;
        f[5] = b1;
        f[6] = b2;
    }
}

/// The delay's sample at `count`, as the plugin reads it, wrapped where it would read past it.
#[inline(always)]
fn tap(line: &[f64; 502], count: i32) -> f64 {
    line[(count - if count > 499 { 500 } else { 0 }).rem_euclid(500) as usize]
}

impl Effect for ToTape {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            3 => self.d = value,
            4 => self.e = value,
            5 => self.f = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let overallscale = super::common::overallscale(self.sample_rate);
        let (a, b, c, d, e) =
            (f64::from(self.a), f64::from(self.b), f64::from(self.c), f64::from(self.d), f64::from(self.e));
        self.inputgain = libm::pow(10.0, ((a - 0.5) * 24.0) / 20.0);
        let soften_control = libm::pow(b, 2.0);
        self.roll_amount = (1.0 - (soften_control * 0.45)) / overallscale;
        self.head_bump_control = c * 0.25 * self.inputgain;
        self.head_bump_freq = 0.12 / overallscale;
        set_band(
            [&mut self.biquad_al, &mut self.biquad_bl, &mut self.biquad_ar, &mut self.biquad_br],
            0.007 / overallscale,
            0.0009,
        );
        set_band(
            [&mut self.biquad_cl, &mut self.biquad_dl, &mut self.biquad_cr, &mut self.biquad_dr],
            0.032 / overallscale,
            0.0007,
        );
        self.depth = libm::pow(d, 2.0) * overallscale * 70.0;
        self.fluttertrim = (0.0024 * libm::pow(d, 2.0)) / overallscale;
        self.outputgain = libm::pow(10.0, ((e - 0.5) * 24.0) / 20.0);
        self.wet = f64::from(self.f);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        let dry_l = input_l;
        let dry_r = input_r;

        if self.inputgain < 1.0 {
            input_l *= self.inputgain;
            input_r *= self.inputgain;
        }

        let flutterrandy = f64::from(self.fpd) / f64::from(u32::MAX);
        if self.gcount < 0 || self.gcount > 499 {
            self.gcount = 499;
        }
        self.d_l[self.gcount as usize] = input_l;
        self.d_r[self.gcount as usize] = input_r;
        let mut count = self.gcount;
        if self.depth != 0.0 {
            let offset = self.depth + (self.depth * libm::pow(self.rateof, 2.0) * libm::sin(self.sweep));
            count += libm::floor(offset) as i32;
            let frac = offset - libm::floor(offset);
            input_l = tap(&self.d_l, count) * (1.0 - frac);
            input_r = tap(&self.d_r, count) * (1.0 - frac);
            input_l += tap(&self.d_l, count + 1) * frac;
            input_r += tap(&self.d_r, count + 1) * frac;

            self.rateof = (self.rateof * (1.0 - self.fluttertrim)) + (self.nextmax * self.fluttertrim);
            self.sweep += self.rateof * self.fluttertrim;
            if self.sweep >= (PI * 2.0) {
                self.sweep -= PI;
                self.nextmax = 0.24 + (flutterrandy * 0.74);
            }
        }
        self.gcount -= 1;

        let vib_dry_l = input_l;
        let vib_dry_r = input_r;
        let highs_l;
        let highs_r;
        let roll = self.roll_amount;
        let freq = self.head_bump_freq;
        if self.flip {
            self.iir_mid_roller_al = (self.iir_mid_roller_al * (1.0 - roll)) + (input_l * roll);
            self.iir_mid_roller_ar = (self.iir_mid_roller_ar * (1.0 - roll)) + (input_r * roll);
            highs_l = input_l - self.iir_mid_roller_al;
            highs_r = input_r - self.iir_mid_roller_ar;
            head_bump(&mut self.iir_head_bump_al, &mut self.biquad_al, input_l, freq);
            head_bump(&mut self.iir_head_bump_ar, &mut self.biquad_ar, input_r, freq);
            input_l = tape(&mut self.biquad_cl, input_l);
            input_r = tape(&mut self.biquad_cr, input_r);
        } else {
            self.iir_mid_roller_bl = (self.iir_mid_roller_bl * (1.0 - roll)) + (input_l * roll);
            self.iir_mid_roller_br = (self.iir_mid_roller_br * (1.0 - roll)) + (input_r * roll);
            highs_l = input_l - self.iir_mid_roller_bl;
            highs_r = input_r - self.iir_mid_roller_br;
            head_bump(&mut self.iir_head_bump_bl, &mut self.biquad_bl, input_l, freq);
            head_bump(&mut self.iir_head_bump_br, &mut self.biquad_br, input_r, freq);
            input_l = tape(&mut self.biquad_dl, input_l);
            input_r = tape(&mut self.biquad_dr, input_r);
        }
        self.flip = !self.flip;

        let ground_l = vib_dry_l - input_l;
        let ground_r = vib_dry_r - input_r;

        if self.inputgain > 1.0 {
            input_l *= self.inputgain;
            input_r *= self.inputgain;
        }

        input_l = soften(input_l, highs_l);
        input_r = soften(input_r, highs_r);

        let suppress = (1.0 - input_l.abs()) * 0.00013;
        restrain(&mut self.iir_head_bump_al, suppress);
        restrain(&mut self.iir_head_bump_bl, suppress);
        let suppress = (1.0 - input_r.abs()) * 0.00013;
        restrain(&mut self.iir_head_bump_ar, suppress);
        restrain(&mut self.iir_head_bump_br, suppress);

        input_l += (self.iir_head_bump_al + self.iir_head_bump_bl) * self.head_bump_control;
        input_r += (self.iir_head_bump_ar + self.iir_head_bump_br) * self.head_bump_control;

        input_l = mojo(input_l);
        input_r = mojo(input_r);

        input_l += ground_l;
        input_r += ground_r;

        if self.outputgain != 1.0 {
            input_l *= self.outputgain;
            input_r *= self.outputgain;
        }

        input_l = adclip(input_l, &mut self.last_sample_l).clamp(-0.99, 0.99);
        input_r = adclip(input_r, &mut self.last_sample_r).clamp(-0.99, 0.99);

        if self.wet != 1.0 {
            input_l = (input_l * self.wet) + (dry_l * (1.0 - self.wet));
            input_r = (input_r * self.wet) + (dry_r * (1.0 - self.wet));
        }
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d, e, f) = (self.a, self.b, self.c, self.d, self.e, self.f);
        *self = Self::new(self.sample_rate);
        (self.a, self.b, self.c, self.d, self.e, self.f) = (a, b, c, d, e, f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut ToTape, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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

    #[test]
    fn fully_dry_it_is_the_sound() {
        let mut tape = ToTape::new(48_000.0);
        tape.set(5, 0.0);
        let input = |t: usize| libm::sinf(t as f32 * 0.03) * 0.5;
        for (t, s) in run(&mut tape, input, 4800).iter().enumerate() {
            assert_eq!(s[0], input(t));
        }
    }

    #[test]
    fn silence_stays_silence_and_a_loud_sine_is_held_under_the_clip() {
        // No dither and no noise: nothing in, nothing out.
        let mut tape = ToTape::new(44_100.0);
        assert!(run(&mut tape, |_| 0.0, 4800).iter().all(|s| s[0] == 0.0 && s[1] == 0.0));
        // At 12 dB in, a full-scale sine never goes past the iron bar at 0.99.
        let mut tape = ToTape::new(44_100.0);
        tape.set(0, 1.0);
        let out = run(&mut tape, |t| libm::sinf(t as f32 * 0.05), 20_000);
        assert!(out.iter().all(|s| s[0].abs() <= 0.99));
        assert!(out.iter().any(|s| s[0].abs() > 0.9));
    }
}

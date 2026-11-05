//! Surge XT's Bonsai, ported from sst-effects' Bonsai.h (GPL-3.0-or-later; CREDITS.md,
//! section 1), first built as a Reaktor ensemble: a tape-ish saturator with a distorting bass
//! boost before it, a hiss that answers the sound's transients after it, and a "dull" that ages
//! the top and bottom away, all of one-pole filters and soft clippers.
//!
//! Every filter is Reaktor's one-pole in its trapezoidal form, its coefficient alpha made from a
//! frequency by a rational fit of tan, and every control is smoothed by one such one-pole at
//! 20 Hz, run a sample at a time towards a target worked out once a block:
//!
//! ```text
//! alpha(f) = t / (1 + t), t = a fit of tan(min(pi / 2, max(0.001, f) pi / rate))
//! low pass: d = (x - s) alpha; y = d + s; s = d + y        high pass: x - low pass
//!
//! x = x db_to_linear(in - 24), a high pass at 10 Hz
//! bass:  of the left (or of (left + right) / 2 in mono), three branches at 20 to 50 Hz,
//!        30 to 200 Hz, and a clipped edge of the 200 Hz band, summed, low passed at 500 Hz,
//!        times db_to_linear(amount), clipped by inverse sinh, low passed at 500 Hz again,
//!        and added to the sound; the distortion sets the branches' clip levels and gains
//! saturation: times db_to_linear(12 sat), a bias filter (Tilt: one shelf pair; Pull Mids:
//!        two), clipped by the type (Gentle inverse sinh, Normal tanh, Hard a foldback, Harsh a
//!        sine on a tanh) at a level of 0.15 to 0.025, the bias filter's inverse, then high
//!        shelves at 3 and 8 kHz whose gains fall as the clipping takes away
//! noise: two seeded LCG streams as mid and side, low passed at 1 kHz, gated by the size of
//!        the sound's slope over a threshold (the sensitivity), high passed at 500 Hz, times
//!        db_to_linear(gain) / 4, clipped, low passed at 2 kHz and added to the sound
//! dull:  shelves at 3 kHz, 2 kHz, 700 Hz and 1.2 kHz, each clipped, a high cut from 20 kHz
//!        down to 2 kHz and a low cut from nothing up to 100 Hz, and a tanh clip
//! out = (a high pass at 10 Hz) db_to_linear(out + 20), mixed with the dry sound
//! ```
//!
//! Surge's quirks are kept so that it sounds as Surge's does:
//!
//! * The input is taken 24 dB down and the output 20 dB up, whatever the gains say.
//! * The "4,000 Hz" shelf of the saturation is made at 3,000 Hz.
//! * In mono, the bass boost is of the mid but is added only to the left; the right goes
//!   through without it (Surge's right buffer is zeros where the boost should be).
//! * In the bass boost, a branch's gain (a line from 0.125 to 1 by the distortion squared) is
//!   worked out and thrown away; the branch is the band clamped to 0.01 either way.
//! * Every smoothed control, and the gains in and out with them, begin at 0 and rise at 20 Hz.
//! * The noise streams carry their state from block to block as a float, so that the integer
//!   is rounded to 24 bits at each block's end (and one rounded to 2^31 becomes -2^31, as x86
//!   converts it).
//! * The Tilt and Pull Mids bias filters share their first memories, so switching between them
//!   carries one into the other.
//!
//! Surge works out its targets once a block of 32; so does this, at its own count of samples from
//! when it was made, so that it is the same whatever the host's blocks.
//!
//! Its controls are taken as they come, modulated past their ranges, as Surge's `processBlock`
//! takes them; only the saturation is held to 0 to 1, as Surge holds it. For safety alone the
//! rest are held where Surge's arithmetic would break: the bass distortion below 1.45 (at 1.5 a
//! clipper's level reaches 0, and Surge divides by it), the noise sensitivity to -2 to 4 and the
//! dull to 4 either way (past them a one-pole's coefficient passes 1 and it runs away), the gains
//! to 96 dB and the bass boost to 144 dB either way, and the mix to 8 either way; something not a
//! number is the default.
//!
//! Where it differs from Surge: its one-poles run over whole blocks, a stage at a time; here each
//! runs a sample at a time, which is the same arithmetic. Surge's mixed float and double
//! arithmetic is followed where it is double; `logf`, `sqrtf`, `sinf` and `expf` come from libm.
//!
//! Tested below: alpha against tan; a one-pole is 3 dB down at its frequency; the bass boost lifts
//! 60 Hz and leaves 5 kHz; in mono only the left is boosted; the dull takes the top away; the
//! noise streams are Surge's LCG; extreme settings stay finite. Checked by hand (4 November 2026):
//! run on Surge XT's own dry render of Init Saw, it matched sst-effects' Bonsai.h compiled and run
//! on the same samples to 125 dB or more, at the Init snapshot, in mono, and with each bias filter
//! and clipper, the noise included; against Surge XT's nightly itself, everything but the noise
//! (whose stream Surge had begun earlier) to 77 dB with the noise down, and the noise's level within
//! 0.3 dB; and the spectrograms of the two side by side alike.

use std::f64::consts::PI;

use super::BLOCK;
use super::fx_tone::db_to_linear;

/// The saturation's bias filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bias {
    /// One pair of shelves, Surge's 0.
    Tilt,
    /// Two pairs, Surge's 1.
    PullMids,
}

/// The saturation's clipper, Surge's 0 to 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clip {
    /// Inverse sinh.
    Gentle,
    /// A Padé tanh.
    Normal,
    /// A tanh fit that folds back past its middle.
    Hard,
    /// A sine riding on a tanh.
    Harsh,
}

/// What the Bonsai is set to, read at each block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// The input gain in dB, -24 to 24.
    pub gain_in: f32,
    /// The bass boost in dB, -72 to 72 (Surge's -24 to 24, three times extended).
    pub bass_boost: f32,
    /// The bass boost's distortion, 0 to 1.
    pub bass_distort: f32,
    /// The saturation, 0 to 1.
    pub saturation: f32,
    /// The noise's sensitivity, 0 to 1.
    pub noise_sensitivity: f32,
    /// The noise's gain in dB, -24 to 24.
    pub noise_gain: f32,
    /// The dull, 0 to 1.
    pub dull: f32,
    /// The output gain in dB, -24 to 24.
    pub gain_out: f32,
    pub mix: f32,
}

/// The Reaktor one-pole's coefficient for `freq` hertz at `rate`, Surge's
/// `freq_sr_to_alpha_reaktor`.
pub fn alpha(freq: f32, rate: f32) -> f32 {
    let x = (f64::from(freq).max(0.001) * (PI / f64::from(rate))).min(0.5 * PI) as f32;
    let i = f64::from(x);
    let t = ((((0.0388452 - 0.0896638 * i) * i + 1.00005) * i) / ((0.0404318 - 0.430871 * i) * i + 1.0)) as f32;
    t / (t + 1.0)
}

/// The one-pole low pass a sample: its memory `s`.
#[inline]
fn lp(s: &mut f32, coef: f32, x: f32) -> f32 {
    let d = (x - *s) * coef;
    let y = d + *s;
    *s = d + y;
    y
}

/// The one-pole high pass: the sound less its low pass.
#[inline]
fn hp(s: &mut f32, coef: f32, x: f32) -> f32 {
    x - lp(s, coef, x)
}

#[inline]
fn invsq(x: f32) -> f32 {
    let inv = 1.0 - x;
    1.0 - inv * inv
}

#[inline]
fn rerange01(x: f32, l: f32, h: f32) -> f32 {
    x * (h - l) + l
}

#[inline]
fn sgn(x: f32) -> f32 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// Inverse sinh of 2x, halved: Surge's `clip_inv_sinh` at a level of 1.
#[inline]
pub fn inv_sinh(x: f32) -> f32 {
    let a = 2.0 * x.abs();
    libm::logf(a + libm::sqrtf(a * a + 1.0)) * 0.5 * sgn(x)
}

/// Surge's `fasttanh78`, the Padé approximant of tanh of order 7 over 8.
#[inline]
pub fn tanh78(x: f32) -> f32 {
    let x2 = x * x;
    let n = x * (2_027_025.0 + x2 * (270_270.0 + x2 * (6930.0 + x2 * 36.0)));
    let d = 2_027_025.0 + x2 * (945_945.0 + x2 * (51_975.0 + x2 * (630.0 + x2)));
    n / d
}

/// Surge's `fasttanh_foldback`, near tanh within 0.2 and falling to 0 beyond.
#[inline]
pub fn foldback(x: f32) -> f32 {
    let x2 = x * x;
    let n = x * 5.0 * (21.0 + x2 * 2.0);
    let d = 105.0 + 0.6825 * f64::from(x2) * f64::from(45.0 + x2 * 6.0);
    (f64::from(n) / d) as f32
}

/// Surge's `clip_sine_tanh`: a sine fading into half a tanh.
#[inline]
pub fn sine_tanh(x: f32) -> f32 {
    let e = (f64::from(x) * 0.125) as f32;
    let sech = 2.0 / (libm::expf(e) + libm::expf(-e));
    let tanh = tanh78((f64::from(x) * 0.125) as f32);
    ((f64::from(sech) + 0.125) * f64::from(libm::sinf(x)) + 0.5 * f64::from(tanh)) as f32
}

/// Surge's noise step, `super_simple_noise`: an LCG on 32 bits.
#[inline]
pub fn lcg(x: i32) -> i32 {
    (x as u32).wrapping_mul(1_103_515_245).wrapping_add(12_345) as i32
}

/// A float memory read back as an integer, as x86 truncates it (out of range is -2^31).
#[inline]
fn to_int(f: f32) -> i32 {
    if f.is_nan() || f >= 2_147_483_648.0 || f < -2_147_483_648.0 { i32::MIN } else { f as i32 }
}

/// The coefficients Surge makes once at its rate.
#[derive(Clone, Copy, Debug)]
struct Coefs {
    c0: f32,
    c10: f32,
    c20: f32,
    c30: f32,
    c50: f32,
    c70: f32,
    c99: f32,
    c100: f32,
    c160: f32,
    c200: f32,
    c500: f32,
    c700: f32,
    c900: f32,
    c1000: f32,
    c1200: f32,
    c1280: f32,
    c1300: f32,
    c2000: f32,
    c3000: f32,
    /// Surge's coef4000, made at 3,000 Hz.
    c4000: f32,
    c4690: f32,
    c6000: f32,
    c8000: f32,
    c11000: f32,
}

impl Coefs {
    fn new(sr: f32) -> Self {
        let a = |f: f32| alpha(f, sr);
        Self {
            c0: a(0.0),
            c10: a(10.0),
            c20: a(20.0),
            c30: a(30.0),
            c50: a(50.0),
            c70: a(70.0),
            c99: a(99.0),
            c100: a(100.0),
            c160: a(160.0),
            c200: a(200.0),
            c500: a(500.0),
            c700: a(700.0),
            c900: a(900.0),
            c1000: a(1000.0),
            c1200: a(1200.0),
            c1280: a(1280.0),
            c1300: a(1300.0),
            c2000: a(2000.0),
            c3000: a(3000.0),
            c4000: a(3000.0),
            c4690: a(4690.0),
            c6000: a(6000.0),
            c8000: a(8000.0),
            c11000: a(11000.0),
        }
    }
}

/// The targets of the smoothed controls, worked out at each block's start.
#[derive(Clone, Copy, Debug, Default)]
struct Targets {
    gain_in: f32,
    gain_out: f32,
    mix: f32,
    /// The bass boost's six lerps and its gain.
    bass: [f32; 7],
    /// The saturation's after-gain, clip level, and pregain.
    sat: [f32; 3],
    /// The noise's gain, gate coefficient, threshold, and gate scale.
    noise: [f32; 4],
    sr_scaled: f32,
    /// The dull's gain, high cut coefficient, low cut coefficient, and clip level.
    age: [f32; 4],
}

/// Surge's Bonsai.
#[derive(Clone, Debug)]
pub struct Bonsai {
    /// Surge's `last`, every one-pole's memory and the noise seeds, at Surge's indices.
    last: [f32; 102],
    sr: f32,
    c: Coefs,
    mono_bass: bool,
    bias: Bias,
    clip: Clip,
    t: Targets,
    /// The two noise streams within a block.
    noise: [i32; 2],
    k: usize,
}

fn finite(x: f32, or: f32) -> f32 {
    if x.is_finite() { x } else { or }
}

impl Bonsai {
    pub fn new(mono_bass: bool, bias: Bias, clip: Clip, rate: f64) -> Self {
        let sr = rate as f32;
        let mut last = [0.0; 102];
        last[60] = 1.0;
        last[61] = 2.0;
        Self { last, sr, c: Coefs::new(sr), mono_bass, bias, clip, t: Targets::default(), noise: [0; 2], k: 0 }
    }

    /// The same Bonsai begun afresh, as Surge's when it is suspended.
    pub fn fresh(&self) -> Self {
        Self::new(self.mono_bass, self.bias, self.clip, f64::from(self.sr))
    }

    fn control(&mut self, c: &Controls) {
        let co = self.c;
        let t = &mut self.t;
        t.gain_in = db_to_linear(finite(c.gain_in, 0.0).clamp(-96.0, 96.0) - 24.0);
        t.gain_out = db_to_linear(finite(c.gain_out, 0.0).clamp(-96.0, 96.0) + 20.0);
        t.mix = finite(c.mix, 1.0).clamp(-8.0, 8.0);

        let boost = db_to_linear(finite(c.bass_boost, -6.0).clamp(-144.0, 144.0));
        let dist = finite(c.bass_distort, 0.25).clamp(-4.0, 1.45) * 3.0;
        let dist01 = (f64::from(dist) * 0.333_333_333_333_333_3) as f32;
        let distsq = dist * dist;
        let distinvsq = invsq(dist01);
        t.bass = [
            rerange01(distinvsq, 0.025, 0.01),
            rerange01(distsq, 0.125, 1.0),
            rerange01(distsq, 0.5, 10.0),
            rerange01(distsq, 1.0, 5.0),
            rerange01(dist01, 0.075, 0.025),
            rerange01(dist01, 0.1, 0.075),
            boost,
        ];

        let sat = finite(c.saturation, 0.5).clamp(0.0, 1.0);
        let sat_invsq = invsq(sat);
        t.sat = [
            db_to_linear(rerange01((0.5 * f64::from(sat * sat + sat)) as f32, 0.5, 3.0)),
            rerange01(sat_invsq, 0.15, 0.025),
            db_to_linear(rerange01(sat, 0.0, 12.0)),
        ];

        let sens = finite(c.noise_sensitivity, 0.5).clamp(-2.0, 4.0);
        let gain = db_to_linear(finite(c.noise_gain, 0.0).clamp(-96.0, 96.0));
        let sens_isq = invsq(sens);
        t.noise = [
            gain * 0.25,
            rerange01(sens_isq, co.c500, co.c50),
            rerange01(sens_isq, 0.125, 0.0),
            rerange01(sens, 100.0, 50.0),
        ];
        t.sr_scaled = (0.001 * f64::from(self.sr)) as f32;

        let dull = finite(c.dull, 0.25).clamp(-4.0, 4.0);
        let dull_sq = dull * dull;
        let dull_isq = invsq(dull);
        t.age = [
            db_to_linear(rerange01(dull_isq, -36.0, 3.0)),
            alpha(rerange01(dull_isq, 20_000.0, 2000.0), self.sr),
            rerange01(dull_sq, co.c0, co.c100),
            rerange01(dull_isq, 0.25, 0.075),
        ];

        self.noise = [to_int(self.last[60]), to_int(self.last[61])];
    }

    /// One channel of the bass boost from its first filter's memory at `b`.
    fn bass_chain(l: &mut [f32; 102], b: usize, co: &Coefs, lerp: &[f32; 7], x: f32) -> f32 {
        let a = hp(&mut l[b], co.c20, x);
        let v = lp(&mut l[b + 1], co.c50, a);
        let v = tanh78(v / lerp[0]) * lerp[0];
        let a = lp(&mut l[b + 2], co.c50, v);
        let branch1 = a * 20.0;
        let a = hp(&mut l[b + 3], co.c30, x);
        let v = lp(&mut l[b + 4], co.c200, a);
        let reused = lp(&mut l[b + 5], co.c200, v);
        let branch2 = reused * 5.0;
        // Surge works out reused times the second lerp here and writes over it.
        let clamped = reused.min(0.01).max(-0.01);
        let branch3 = hp(&mut l[b + 6], co.c200, clamped) * lerp[2];
        let v = reused * lerp[3];
        let v = tanh78(v / lerp[4]) * lerp[4];
        let a = lp(&mut l[b + 7], co.c200, v) * 2.0;
        let v = branch3 + a;
        let a = hp(&mut l[b + 8], co.c30, v);
        let v = (branch1 + branch2 + a) * (0.166_666_666_666_666_66_f64 as f32);
        let a = lp(&mut l[b + 9], co.c500, v) * lerp[6];
        let a = inv_sinh(a / lerp[5]) * lerp[5];
        lp(&mut l[b + 10], co.c500, a)
    }

    fn tilt1_pre(l: &mut [f32; 102], i: usize, co: &Coefs, x: f32) -> f32 {
        let h = hp(&mut l[i], co.c4690, x) * 4.731_512_7;
        let w = lp(&mut l[i + 1], co.c1280, x) * -0.822_242_65;
        h + w + x
    }

    fn tilt1_post(l: &mut [f32; 102], i: usize, co: &Coefs, x: f32) -> f32 {
        let h = hp(&mut l[i], co.c160, x) * -0.851_138_04;
        let w = lp(&mut l[i + 1], co.c99, x) * 4.731_512_7;
        h + w + x
    }

    fn tilt4_pre(l: &mut [f32; 102], i: usize, co: &Coefs, x: f32) -> f32 {
        let h = hp(&mut l[i], co.c11000, x) * 7.943_282_6;
        let w = lp(&mut l[i + 1], co.c6000, x) * -0.177_827_94;
        let middle = h + w + x;
        let a = lp(&mut l[i + 2], co.c10, middle);
        let b = lp(&mut l[i + 3], co.c3000, middle) * -0.707_945_8;
        (a + b + middle) * 1.412_537_5
    }

    fn tilt4_post(l: &mut [f32; 102], i: usize, co: &Coefs, x: f32) -> f32 {
        let h = hp(&mut l[i], co.c1300, x) * -0.917_275_94;
        let w = lp(&mut l[i + 1], co.c700, x) * 0.251_188_64;
        let middle = h + w + x;
        let a = lp(&mut l[i + 2], co.c70, middle) * -3.162_277_7;
        let b = lp(&mut l[i + 3], co.c900, middle) * 2.818_383;
        (a + b + middle) * 0.707_945_8
    }

    fn clip_by(clip: Clip, x: f32, level: f32) -> f32 {
        let s = x / level;
        let y = match clip {
            Clip::Gentle => inv_sinh(s),
            Clip::Normal => tanh78(s),
            Clip::Hard => foldback(s),
            Clip::Harsh => sine_tanh(s),
        };
        y * level
    }

    /// The saturation's end for one channel: after its bias filter's inverse, `post`; its scaled
    /// input `pre`; shelf memories from `i`.
    fn sat_out(l: &mut [f32; 102], i: usize, co: &Coefs, pre: f32, after: f32, post: f32) -> f32 {
        let post = post * after;
        let post = inv_sinh(10.0 * post) * 0.1;
        // shelf_gain
        let a = (pre * after * 6.0).abs();
        let b = (post * 6.0).abs() - a;
        let a = lp(&mut l[i], co.c20, b).abs() + 1.0;
        let a = (1.0 / f64::from(a)) as f32;
        let sq = a * a;
        let cb = sq * a;
        let x = hp(&mut l[i + 1], co.c4000, post) * sq + post;
        hp(&mut l[i + 2], co.c8000, x) * cb + x
    }

    fn noise_channel(
        l: &mut [f32; 102],
        m: usize,
        co: &Coefs,
        g: &[f32; 4],
        sr_scaled: f32,
        x: f32,
        noise: f32,
    ) -> f32 {
        let a = noise.min(1.0).max(-1.0);
        let filtered = lp(&mut l[m], co.c1000, a);
        let b = lp(&mut l[m + 1], co.c50, a);
        let c = lp(&mut l[m + 2], co.c50, b);
        let a = lp(&mut l[m + 3], co.c50, x);
        let b = x + a + c;
        let a = lp(&mut l[m + 4], co.c1000, b);
        let c = l[m + 5];
        l[m + 5] = a;
        let b = a - c;
        let c = b * sr_scaled;
        let b = (c.abs() - g[2]).max(0.0);
        let b = b * b * g[3];
        let a = lp(&mut l[m + 6], g[1], b);
        hp(&mut l[m + 7], co.c500, a * filtered)
    }

    fn age_chain(l: &mut [f32; 102], i: usize, co: &Coefs, g: &[f32; 4], x: f32) -> f32 {
        let (gain, gain_inv) = (g[0], -g[0]);
        let shelf = |h: f32, inv: f32, level: f32, x: f32| inv_sinh(inv * h) * level + x;
        let a = shelf(hp(&mut l[i], co.c3000, x) * gain_inv, 50.0, 0.02, x);
        let b = shelf(hp(&mut l[i + 1], co.c2000, a) * gain, 20.0, 0.05, a);
        let a = shelf(lp(&mut l[i + 2], co.c700, b) * gain_inv, (13.333_333_333_333_333_f64) as f32, 0.075, b);
        let b = shelf(lp(&mut l[i + 3], co.c1200, a) * gain, 25.0, 0.04, a);
        let a = lp(&mut l[i + 4], g[1], b);
        let b = hp(&mut l[i + 5], g[2], a);
        tanh78(b / g[3]) * g[3]
    }

    /// One sample, left and right; `c` is read at each block.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], c: &Controls) -> [f32; 2] {
        if self.k == 0 {
            self.control(c);
        }
        let co = self.c;
        let t = self.t;
        let l = &mut self.last;

        let gain_in = lp(&mut l[0], co.c20, t.gain_in);
        let gain_out = lp(&mut l[1], co.c20, t.gain_out);
        let mix = lp(&mut l[2], co.c20, t.mix);
        let hp_l = hp(&mut l[3], co.c10, x[0] * gain_in);
        let hp_r = hp(&mut l[4], co.c10, x[1] * gain_in);

        // The bass boost, from slot 5.
        let mut lerp = [0.0f32; 7];
        for (n, v) in lerp.iter_mut().enumerate() {
            *v = lp(&mut l[5 + n], co.c20, t.bass[n]);
        }
        let (bass_l, bass_r) = if self.mono_bass {
            let mid = (hp_l + hp_r) * 0.5;
            (Self::bass_chain(l, 12, &co, &lerp, mid) + hp_l, hp_r)
        } else {
            (Self::bass_chain(l, 12, &co, &lerp, hp_l) + hp_l, Self::bass_chain(l, 23, &co, &lerp, hp_r) + hp_r)
        };

        // The saturation, from slot 34.
        let after = lp(&mut l[35], co.c20, t.sat[0]);
        let level = lp(&mut l[36], co.c20, t.sat[1]);
        let pregain = lp(&mut l[37], co.c20, t.sat[2]);
        let (pre_l, pre_r) = (bass_l * pregain, bass_r * pregain);
        let (a, b) = match self.bias {
            Bias::PullMids => (Self::tilt4_pre(l, 38, &co, pre_l), Self::tilt4_pre(l, 42, &co, pre_r)),
            Bias::Tilt => (Self::tilt1_pre(l, 38, &co, pre_l), Self::tilt1_pre(l, 42, &co, pre_r)),
        };
        let (a, b) = (Self::clip_by(self.clip, a, level), Self::clip_by(self.clip, b, level));
        let (post_r, post_l) = match self.bias {
            Bias::PullMids => (Self::tilt4_post(l, 46, &co, b), Self::tilt4_post(l, 50, &co, a)),
            Bias::Tilt => (Self::tilt1_post(l, 46, &co, b), Self::tilt1_post(l, 50, &co, a)),
        };
        let sat_l = Self::sat_out(l, 54, &co, pre_l, after, post_l);
        let sat_r = Self::sat_out(l, 57, &co, pre_r, after, post_r);

        // The noise, from slot 60.
        let k = self.k;
        let mut n = [0.0f32; 2];
        for (ch, v) in n.iter_mut().enumerate() {
            let prev = self.noise[ch];
            self.noise[ch] = lcg(prev);
            *v = (4.656_700_025_584_826e-10 * f64::from(self.noise[ch] as f32)) as f32;
        }
        if k == BLOCK - 1 {
            l[60] = self.noise[0] as f32;
            l[61] = self.noise[1] as f32;
        }
        let half = n[1] * 0.5;
        let (noise_l, noise_r) = (n[0] + half, n[0] - half);
        let mut g = [0.0f32; 4];
        for (j, v) in g.iter_mut().enumerate() {
            *v = lp(&mut l[62 + j], co.c20, t.noise[j]);
        }
        let a = Self::noise_channel(l, 66, &co, &g, t.sr_scaled, sat_l, noise_l) * g[0];
        let a = tanh78(10.0 * a) * 0.1;
        let hiss_l = lp(&mut l[74], co.c2000, a);
        let out_l = sat_l + hiss_l;
        let b = Self::noise_channel(l, 75, &co, &g, t.sr_scaled, sat_r, noise_r) * g[0];
        let b = tanh78(10.0 * b) * 0.1;
        let hiss_r = lp(&mut l[83], co.c2000, b);
        let out_r = sat_r + hiss_r;

        // The dull, from slot 84.
        let mut g = [0.0f32; 4];
        for (j, v) in g.iter_mut().enumerate() {
            *v = lp(&mut l[84 + j], co.c20, t.age[j]);
        }
        let aged_l = Self::age_chain(l, 88, &co, &g, out_l);
        let aged_r = Self::age_chain(l, 94, &co, &g, out_r);
        let wet_l = hp(&mut l[100], co.c10, aged_l) * gain_out;
        let wet_r = hp(&mut l[101], co.c10, aged_r) * gain_out;

        self.k = (k + 1) % BLOCK;
        [(wet_l - x[0]) * mix + x[0], (wet_r - x[1]) * mix + x[1]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn controls() -> Controls {
        Controls {
            gain_in: 0.0,
            bass_boost: -6.0,
            bass_distort: 0.25,
            saturation: 0.5,
            noise_sensitivity: 0.5,
            noise_gain: 0.0,
            dull: 0.25,
            gain_out: 0.0,
            mix: 1.0,
        }
    }

    /// The RMS of each side over the last half of two seconds of a sine at `hertz`.
    fn level(b: &mut Bonsai, c: &Controls, hertz: f64, amp: f32) -> [f64; 2] {
        let mut sum = [0.0f64; 2];
        let n = 96_000;
        for i in 0..n {
            let x = amp * (std::f64::consts::TAU * hertz * i as f64 / RATE).sin() as f32;
            let y = b.next([x, x], c);
            assert!(y[0].is_finite() && y[1].is_finite());
            if i >= n / 2 {
                for ch in 0..2 {
                    sum[ch] += f64::from(y[ch]).powi(2);
                }
            }
        }
        sum.map(|s| (s / (n / 2) as f64).sqrt())
    }

    #[test]
    fn alpha_is_tan_over_one_plus_tan() {
        for f in [20.0f32, 200.0, 1000.0, 5000.0] {
            let t = (PI * f64::from(f) / RATE).tan();
            let want = t / (1.0 + t);
            assert!((f64::from(alpha(f, RATE as f32)) - want).abs() < 1e-4 * want.max(1e-3), "{f}");
        }
    }

    #[test]
    fn a_one_pole_is_three_decibels_down_at_its_frequency() {
        let coef = alpha(1000.0, RATE as f32);
        let mut s = 0.0;
        let mut sum = 0.0f64;
        for i in 0..96_000 {
            let x = (std::f64::consts::TAU * 1000.0 * i as f64 / RATE).sin() as f32;
            let y = lp(&mut s, coef, x);
            if i >= 48_000 {
                sum += f64::from(y).powi(2);
            }
        }
        let gain = (sum / 48_000.0).sqrt() * 2f64.sqrt();
        assert!((20.0 * gain.log10() + 3.01).abs() < 0.1, "{gain}");
    }

    #[test]
    fn the_bass_boost_lifts_the_lows_and_leaves_the_highs() {
        let quiet = Controls { saturation: 0.0, dull: 0.0, noise_gain: -24.0, bass_distort: 0.0, ..controls() };
        let ratio = |hertz: f64| {
            let flat = level(
                &mut Bonsai::new(false, Bias::Tilt, Clip::Gentle, RATE),
                &Controls { bass_boost: -72.0, ..quiet },
                hertz,
                0.1,
            )[0];
            let boosted = level(
                &mut Bonsai::new(false, Bias::Tilt, Clip::Gentle, RATE),
                &Controls { bass_boost: 12.0, ..quiet },
                hertz,
                0.1,
            )[0];
            20.0 * (boosted / flat).log10()
        };
        let low = ratio(60.0);
        let high = ratio(5000.0);
        assert!(low > 3.0, "60 Hz lifted {low} dB");
        assert!(high.abs() < 0.5, "5 kHz moved {high} dB");
    }

    #[test]
    fn in_mono_only_the_left_is_boosted() {
        let c = Controls { saturation: 0.0, dull: 0.0, noise_gain: -24.0, bass_boost: 12.0, ..controls() };
        let [l, r] = level(&mut Bonsai::new(true, Bias::Tilt, Clip::Gentle, RATE), &c, 60.0, 0.1);
        assert!(20.0 * (l / r).log10() > 3.0, "{l} {r}");
    }

    #[test]
    fn the_dull_takes_the_top_away() {
        let c = Controls { noise_gain: -24.0, ..controls() };
        let bright =
            level(&mut Bonsai::new(false, Bias::Tilt, Clip::Gentle, RATE), &Controls { dull: 0.0, ..c }, 10_000.0, 0.1)
                [0];
        let dull =
            level(&mut Bonsai::new(false, Bias::Tilt, Clip::Gentle, RATE), &Controls { dull: 1.0, ..c }, 10_000.0, 0.1)
                [0];
        assert!(20.0 * (bright / dull).log10() > 12.0, "{bright} {dull}");
    }

    #[test]
    fn the_noise_is_surges_lcg() {
        assert_eq!(lcg(1), 1_103_527_590);
        assert_eq!(lcg(1_103_527_590), (1_103_527_590u32.wrapping_mul(1_103_515_245).wrapping_add(12_345)) as i32);
        assert_eq!(to_int(2_147_483_648.0), i32::MIN);
    }

    #[test]
    fn every_type_and_extreme_stays_finite() {
        for bias in [Bias::Tilt, Bias::PullMids] {
            for clip in [Clip::Gentle, Clip::Normal, Clip::Hard, Clip::Harsh] {
                for mono in [false, true] {
                    let c = Controls {
                        gain_in: 24.0,
                        bass_boost: 72.0,
                        bass_distort: 1.0,
                        saturation: 1.0,
                        noise_sensitivity: 1.0,
                        noise_gain: 24.0,
                        dull: 1.0,
                        gain_out: 24.0,
                        mix: 1.0,
                    };
                    let mut b = Bonsai::new(mono, bias, clip, RATE);
                    level(&mut b, &c, 100.0, 1.0);
                    let nan = Controls { gain_in: f32::NAN, saturation: f32::INFINITY, ..c };
                    level(&mut b, &nan, 100.0, 1.0);
                }
            }
        }
    }
}

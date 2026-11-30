//! Iron Oxide, Airwindows' tape machine (IronOxide5), ported from Surge's copy
//! (libs/airwindows/src/IronOxide5.h, IronOxide5.cpp, IronOxide5Proc.cpp; MIT, Chris Johnson).
//!
//! The sound is wobbled in pitch by a short delay swept by a sine (the flutter), leaned out by a
//! one-pole high pass whose corner follows the tape's low speed, driven by the input gain into a
//! sine saturator, and then given the tape's response: a fast one-pole smoothing (the head, set
//! by the high speed) less a slow one fed by a sum of many taps at prime distances on a short
//! delay, halved in groups (a comb of the tape's low end), scaled, and saturated again. Then the
//! noise, which blends in a random share of the previous dry sample (so that it is only heard
//! where the sound moves), the output gain, and the mix, which goes from inverted through dry to
//! wet. Even and odd samples take turns through two copies of the filters.
//!
//! ```text
//! inputgain = 10^((36 A - 18) / 20)              -18 to 18 dB; outputgain likewise from F
//! ips = (B^4 148.5 + 1.5) 1.1                    tape high speed, B^4 in floats
//! lps = (C^4 148.5 + 1.5) 1.1                    tape low speed
//! highpass = lps / 430 / overallscale
//! fastTaper = 1 + ips / 15 / overallscale;  slowTaper = 1 + 2 / lps^2 / overallscale
//! depth = D^2 overallscale                       flutter, in samples of delay
//! noise = E / 2;  wet = 2 G - 1, dry = 1 - max(wet, 0)
//! ```
//!
//! Input gain and output gain are in dB, as the plugin shows them: `A = (dB + 18) / 36`. Tape
//! high and tape low are in inches per second, as it shows them, from 1.5 to 150:
//! `B = ((ips - 1.5) / 148.5)^(1/4)`.
//!
//! The plugin draws two numbers from the C library's `rand()` on every sample, one for the
//! flutter's next speed and one for the noise. A port draws them from Windows' own `rand()`
//! generator (`state = state 214013 + 2531011`, its bits 16 to 30), its own state from 1 for each
//! one made, so that it is the same every time. Surge's own `rand()` is not: its renders of Iron
//! Oxide differ from one run to the next where the noise or the flutter is up, so the port can
//! match it sample for sample only with both at 0.
//!
//! Surge's copy never moves the delay's counter (`gcount` stays at 0, where the constructor puts
//! it), so the taps of the slow smoothing read only places that are never written, and the low
//! end's comb is silent: what is heard is the fast smoothing alone. So it is here.
//!
//! Where it differs from the plugin: its arrays are cleared whole, where the constructor leaves
//! the last element of each (which is written before it is read).
//!
//! Tested here (its random numbers are Windows' first ones; at its defaults with no noise or
//! flutter a sine comes back as a sine; at mix 0.5 with no noise it is the dry sound) and with
//! every Airwindows kind in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter, Unit};

const DB: Unit = Unit::Natural {
    unit: "dB",
    lowest: -18.0,
    highest: 18.0,
    to_plain: |db| (db + 18.0) / 36.0,
    from_plain: |a| (a * 36.0) - 18.0,
};

const IPS: Unit = Unit::Natural {
    unit: "ips",
    lowest: 1.5,
    highest: 150.0,
    to_plain: |ips| libm::powf(((ips - 1.5) / 148.5).max(0.0), 0.25),
    from_plain: |v| ((v * v) * (v * v) * 148.5) + 1.5,
};

pub const INFO: Info = Info {
    key: "iron oxide",
    name: "Iron Oxide",
    title: "Iron Oxide",
    category: "airwindows/tape",
    order: 461,
    about: "Airwindows' Iron Oxide, ported directly from Surge XT. It's a tape machine with two speed controls. One sets how the head rounds off the highs, and the other sets how the low end bumps and thins. It also has saturation, flutter, and a dusty noise that follows the sound. Slow speeds sound worn and lo-fi, and fast speeds sound clean and tight.",
    parameters: &[
        Parameter {
            name: "input gain",
            rest: 0.5,
            unit: DB,
            about: "How hard the tape is driven, in dB, from -18 to 18.",
        },
        Parameter {
            name: "tape high",
            rest: 0.562341325190349,
            unit: IPS,
            about: "The tape speed for the highs, in inches per second, from 1.5 to 150. Slow is dull, and fast is bright.",
        },
        Parameter {
            name: "tape low",
            rest: 0.562341325190349,
            unit: IPS,
            about: "The tape speed for the lows, in inches per second, from 1.5 to 150. It sets how the low end bumps and thins.",
        },
        Parameter::plain("flutter", 0.5, "How deep the tape's pitch wobble is, from 0 (steady) to 1."),
        Parameter::plain(
            "noise",
            0.5,
            "How much dusty noise there is, from 0 to 1. The noise follows how much the sound moves.",
        ),
        Parameter {
            name: "output gain",
            rest: 0.5,
            unit: DB,
            about: "The level after the tape, in dB, from -18 to 18.",
        },
        Parameter::plain(
            "mix",
            1.0,
            "From 0 (the tape, inverted, mixed with the dry sound) through 0.5 (only the dry sound) to 1 (only the tape).",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(IronOxide::new(rate)),
    memory: |_| size_of::<IronOxide>(),
};

/// Windows' `rand()`: the state from 1, and each number its bits 16 to 30 after a step.
#[derive(Clone, Copy)]
pub(super) struct WindowsRand(pub(super) u32);

impl WindowsRand {
    pub(super) const MAX: f64 = 32767.0;

    pub(super) fn next(&mut self) -> i32 {
        self.0 = self.0.wrapping_mul(214013).wrapping_add(2531011);
        ((self.0 >> 16) & 0x7fff) as i32
    }
}

/// One channel's filters, A and B taking turns.
#[derive(Clone, Copy, Default)]
struct Channel {
    iir_sample_a: f64,
    iir_sample_b: f64,
    fast_iir_a: f64,
    fast_iir_b: f64,
    slow_iir_a: f64,
    slow_iir_b: f64,
    prev_input_sample: f64,
}

/// The plugin's state, in its names.
pub struct IronOxide {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
    g: f32,
    left: Channel,
    right: Channel,
    d_l: [f64; 264],
    d_r: [f64; 264],
    gcount: i32,
    flip: bool,
    fl_l: [f64; 100],
    fl_r: [f64; 100],
    fstoredcount: i32,
    rateof: f64,
    sweep: f64,
    nextmax: f64,
    rand: WindowsRand,
    // What `begin` works out for the loop.
    inputgain: f64,
    outputgain: f64,
    temp_randy: f64,
    iir_amount: f64,
    fast_taper: f64,
    slow_taper: f64,
    lowspeedscale: f64,
    depth: f64,
    fluttertrim: f64,
    sweeptrim: f64,
    newrate: f64,
    oldrate: f64,
    noise: f64,
    invdrywet: f64,
    dry: f64,
}

impl IronOxide {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.5,
            b: 0.562341325190349,
            c: 0.562341325190349,
            d: 0.5,
            e: 0.5,
            f: 0.5,
            g: 1.0,
            left: Channel::default(),
            right: Channel::default(),
            d_l: [0.0; 264],
            d_r: [0.0; 264],
            gcount: 0,
            flip: false,
            fl_l: [0.0; 100],
            fl_r: [0.0; 100],
            fstoredcount: 0,
            rateof: 0.5,
            sweep: 0.0,
            nextmax: 0.5,
            rand: WindowsRand(1),
            inputgain: 1.0,
            outputgain: 1.0,
            temp_randy: 0.0,
            iir_amount: 0.0,
            fast_taper: 1.0,
            slow_taper: 1.0,
            lowspeedscale: 1.0,
            depth: 0.0,
            fluttertrim: 0.0,
            sweeptrim: 0.0,
            newrate: 0.0,
            oldrate: 1.0,
            noise: 0.0,
            invdrywet: 1.0,
            dry: 0.0,
        }
    }
}

/// The plugin's sine saturator.
#[inline(always)]
fn saturate(x: f64) -> f64 {
    let mut bridgerectifier = x.abs();
    if bridgerectifier > 1.57079633 {
        bridgerectifier = 1.57079633;
    }
    bridgerectifier = libm::sin(bridgerectifier);
    if x > 0.0 { bridgerectifier } else { -bridgerectifier }
}

/// The sum of the delay's taps at `count` and the primes past it, halved in groups.
#[inline(always)]
fn taps(d: &[f64; 264], count: usize) -> f64 {
    let mut temp = d[count + 127];
    for k in [113, 109, 107, 103, 101, 97, 89, 83] {
        temp += d[count + k];
    }
    temp /= 2.0;
    for k in [79, 73, 71, 67, 61, 59, 53, 47, 43, 41, 37, 31, 29] {
        temp += d[count + k];
    }
    temp /= 2.0;
    for k in [23, 19, 17, 13, 11] {
        temp += d[count + k];
    }
    temp /= 2.0;
    for k in [7, 5, 3] {
        temp += d[count + k];
    }
    temp /= 2.0;
    temp += d[count + 2];
    temp += d[count + 1];
    temp
}

/// One channel's high pass for leaning out, on filter A or B.
#[inline(always)]
fn lean(ch: &mut Channel, flip: bool, x: f64, amount: f64) -> f64 {
    let iir = if flip { &mut ch.iir_sample_a } else { &mut ch.iir_sample_b };
    *iir = (*iir * (1.0 - amount)) + (x * amount);
    x - *iir
}

/// One channel's tape response, on filter A or B: `d` its delay, `count` where it was written.
#[inline(always)]
fn response(ch: &mut Channel, flip: bool, d: &[f64; 264], count: usize, fast_taper: f64, slow_taper: f64) -> f64 {
    let (fast, slow) =
        if flip { (&mut ch.fast_iir_a, &mut ch.slow_iir_a) } else { (&mut ch.fast_iir_b, &mut ch.slow_iir_b) };
    *fast /= fast_taper;
    *slow /= slow_taper;
    *fast += d[count];
    *slow += taps(d, count + 3) / 128.0;
    *fast - (*slow / slow_taper)
}

impl Effect for IronOxide {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            3 => self.d = value,
            4 => self.e = value,
            5 => self.f = value,
            6 => self.g = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let overallscale = super::common::overallscale(self.sample_rate);
        self.inputgain = libm::pow(10.0, ((f64::from(self.a) * 36.0) - 18.0) / 20.0);
        self.outputgain = libm::pow(10.0, ((f64::from(self.f) * 36.0) - 18.0) / 20.0);
        let (b, c) = (self.b, self.c);
        let mut ips = ((f64::from((b * b) * (b * b)) * 148.5) + 1.5) * 1.1;
        if !(1.0..=200.0).contains(&ips) {
            ips = 33.0;
        }
        self.temp_randy = 0.04 + (0.11 / libm::sqrt(ips));
        let mut lps = ((f64::from((c * c) * (c * c)) * 148.5) + 1.5) * 1.1;
        if !(1.0..=200.0).contains(&lps) {
            lps = 33.0;
        }
        let mut iir_amount = lps / 430.0;
        let mut fast_taper = ips / 15.0;
        let mut slow_taper = 2.0 / (lps * lps);
        let mut lowspeedscale = 5.0 / ips;
        self.depth = libm::pow(f64::from(self.d), 2.0) * overallscale;
        self.fluttertrim = 0.00581 / overallscale;
        self.sweeptrim = (0.0005 * self.depth) / overallscale;
        self.newrate = 0.006 / overallscale;
        self.oldrate = 1.0 - self.newrate;
        if overallscale == 0.0 {
            fast_taper += 1.0;
            slow_taper += 1.0;
        } else {
            iir_amount /= overallscale;
            lowspeedscale *= overallscale;
            fast_taper = 1.0 + (fast_taper / overallscale);
            slow_taper = 1.0 + (slow_taper / overallscale);
        }
        self.iir_amount = iir_amount;
        self.fast_taper = fast_taper;
        self.slow_taper = slow_taper;
        self.lowspeedscale = lowspeedscale;
        self.noise = f64::from(self.e) * 0.5;
        self.invdrywet = (f64::from(self.g) * 2.0) - 1.0;
        self.dry = 1.0;
        if self.invdrywet > 0.0 {
            self.dry -= self.invdrywet;
        }
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut dry_l = f64::from(left);
        let mut dry_r = f64::from(right);

        let flutterrandy = f64::from(self.rand.next()) / WindowsRand::MAX;
        if self.fstoredcount < 0 || self.fstoredcount > 30 {
            self.fstoredcount = 30;
        }
        let mut flutcount = self.fstoredcount as usize;
        self.fl_l[flutcount + 31] = dry_l;
        self.fl_l[flutcount] = dry_l;
        self.fl_r[flutcount + 31] = dry_r;
        self.fl_r[flutcount] = dry_r;
        let offset = (1.0 + libm::sin(self.sweep)) * self.depth;
        let flooroffset = offset - libm::floor(offset);
        flutcount += libm::floor(offset) as i32 as usize;
        let mut input_l = self.fl_l[flutcount] * (1.0 - flooroffset);
        let mut input_r = self.fl_r[flutcount] * (1.0 - flooroffset);
        input_l += self.fl_l[flutcount + 1] * flooroffset;
        input_r += self.fl_r[flutcount + 1] * flooroffset;
        self.rateof = (self.nextmax * self.newrate) + (self.rateof * self.oldrate);
        self.sweep += self.rateof * self.fluttertrim;
        self.sweep += self.sweep * self.sweeptrim;
        if self.sweep >= std::f64::consts::PI * 2.0 {
            self.sweep = 0.0;
            self.nextmax = 0.02 + (flutterrandy * 0.98);
        }
        self.fstoredcount -= 1;

        let flip = self.flip;
        input_l = lean(&mut self.left, flip, input_l, self.iir_amount);
        input_r = lean(&mut self.right, flip, input_r, self.iir_amount);

        input_l = saturate(input_l * self.inputgain);
        input_r = saturate(input_r * self.inputgain);

        if self.gcount < 0 || self.gcount > 131 {
            self.gcount = 131;
        }
        let count = self.gcount as usize;
        self.d_l[count + 131] = input_l;
        self.d_l[count] = input_l;
        self.d_r[count + 131] = input_r;
        self.d_r[count] = input_r;

        let (fast_taper, slow_taper) = (self.fast_taper, self.slow_taper);
        input_l = response(&mut self.left, flip, &self.d_l, count, fast_taper, slow_taper);
        input_r = response(&mut self.right, flip, &self.d_r, count, fast_taper, slow_taper);
        // Surge's copy never moves its counter: `gcount` stays where it is.

        input_l /= fast_taper;
        input_r /= fast_taper;
        input_l /= self.lowspeedscale;
        input_r /= self.lowspeedscale;
        input_l = saturate(input_l);
        input_r = saturate(input_r);

        let randy = (0.55 + self.temp_randy + ((f64::from(self.rand.next()) / WindowsRand::MAX) * self.temp_randy))
            * self.noise;
        input_l *= 1.0 - randy;
        input_l += self.left.prev_input_sample * randy;
        self.left.prev_input_sample = dry_l;
        input_r *= 1.0 - randy;
        input_r += self.right.prev_input_sample * randy;
        self.right.prev_input_sample = dry_r;

        self.flip = !self.flip;

        if self.outputgain != 1.0 {
            input_l *= self.outputgain;
            input_r *= self.outputgain;
        }
        if self.invdrywet != 1.0 {
            input_l *= self.invdrywet;
            input_r *= self.invdrywet;
        }
        if self.dry != 1.0 {
            dry_l *= self.dry;
            dry_r *= self.dry;
        }
        if dry_l.abs() > 0.0 {
            input_l += dry_l;
        }
        if dry_r.abs() > 0.0 {
            input_r += dry_r;
        }
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d, e, f, g) = (self.a, self.b, self.c, self.d, self.e, self.f, self.g);
        *self = Self::new(self.sample_rate);
        (self.a, self.b, self.c, self.d, self.e, self.f, self.g) = (a, b, c, d, e, f, g);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut IronOxide, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn its_random_numbers_are_windows_first() {
        let mut rand = WindowsRand(1);
        assert_eq!([rand.next(), rand.next(), rand.next(), rand.next()], [41, 18467, 6334, 26500]);
    }

    #[test]
    fn at_mix_half_with_no_noise_it_is_the_dry_sound() {
        let mut oxide = IronOxide::new(44_100.0);
        oxide.set(4, 0.0);
        oxide.set(6, 0.5);
        let input = |t: usize| libm::sinf(t as f32 * 0.03) * 0.5;
        for (t, s) in run(&mut oxide, input, 4800).iter().enumerate() {
            assert_eq!(s[0], input(t));
        }
    }

    #[test]
    fn with_no_noise_or_flutter_a_sine_comes_back_a_sine() {
        // Its filters are linear but for the saturators, so a quiet sine comes back with next
        // to nothing at its harmonics: its level at the frequency is nearly all of it.
        let mut oxide = IronOxide::new(44_100.0);
        oxide.set(3, 0.0);
        oxide.set(4, 0.0);
        let w = 0.05f64;
        let out = run(&mut oxide, |t| (libm::sin(t as f64 * w) * 0.05) as f32, 40_000);
        let (mut re, mut im, mut all) = (0.0, 0.0, 0.0);
        for (t, s) in out.iter().enumerate().skip(20_000) {
            let x = f64::from(s[0]);
            re += x * libm::cos(t as f64 * w);
            im += x * libm::sin(t as f64 * w);
            all += x * x;
        }
        let at = 2.0 * (re * re + im * im) / 20_000.0;
        assert!(all > 0.0 && at / all > 0.999, "{at} {all}");
    }
}

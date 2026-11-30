//! Compresaturator, Airwindows' saturator that turns into a compressor the longer it is pushed,
//! ported from Surge's copy (libs/airwindows/src/Compresaturator.h, Compresaturator.cpp,
//! CompresaturatorProc.cpp; MIT, Chris Johnson).
//!
//! Each sample is driven into a sine clip, and what the clip takes off (the overspill) is summed
//! over a window of past samples; that sum turns the drive down before the clip, so a sound held
//! hard into the clip is compressed instead of being distorted further. The window's length
//! wanders: it grows by a sample at a time towards the expand setting, chosen at random each
//! sample, and shrinks fast (towards 8 samples) while the input is past the clip.
//!
//! ```text
//! gain = 10^((24 A - 12) / 20) / max(1, 1 + pad / width * clamp')
//! clamp' = 2 B (1 + range / 3000);  range = max(50, int(C^3 5000)) samples
//! y = sin(min(|x gain|, pi/2)) with x's sign;  overspill = |x| - y
//! pad = the sum of the last `width` overspills times clamp'
//! ```
//!
//! Its drive is in dB, as the plugin shows it: `A = (dB + 12) / 24`; its expand in samples,
//! `C = cbrt(samples / 5000)` (0 to 5000; below 50 it is 50). Clamp and mix are from 0 to 1, and
//! so is output, which the plugin shows in dB as `20 log10(D)`.
//!
//! The plugin draws on `rand()` twice a sample to choose whether each window grows towards the
//! expand setting. A port draws numbers as Microsoft's C library's `rand()` makes them, from its
//! unseeded state, each instance its own. Surge seeds `rand()` with the time when it starts, so
//! its numbers are never the same twice, and where the window is still growing (an expand longer
//! than the window has yet reached; it starts at 500 samples) the port and Surge wander apart.
//! Where the window has settled they match: to 148 dB or more below Surge's level.
//!
//! Faithful to the plugin's slips: the overspill and the window's target written for both
//! channels are the right channel's, the left's being overwritten before they are used. Where it
//! differs: its arrays are cleared whole, where the constructor clears all but the last few
//! samples (which are never read).
//!
//! Tested here (quiet sound comes through as a gentle sine curve, a long loud one is turned down,
//! no mix is the dry sound) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter, Unit};

/// The length of each channel's array.
const LENGTH: usize = 11000;

pub const INFO: Info = Info {
    key: "compresaturator",
    name: "Compresaturator",
    title: "Compresaturator",
    category: "airwindows/dynamics",
    order: 40,
    about: "Airwindows' Compresaturator, ported directly from Surge XT. It's a soft sine saturator that switches to compression when it is pushed for a long time. Short peaks are rounded, and sustained notes are turned down instead of distorting. It's a way to get the loudness of clipping without its grit on sustained sound.",
    parameters: &[
        Parameter {
            name: "drive",
            rest: 0.5,
            unit: Unit::Natural {
                unit: "dB",
                lowest: -12.0,
                highest: 12.0,
                to_plain: |db| (db + 12.0) / 24.0,
                from_plain: |a| a * 24.0 - 12.0,
            },
            about: "How hard the sound is driven into the saturation, in dB, from -12 to 12.",
        },
        Parameter::plain(
            "clamp",
            0.5,
            "How strongly the clipped-off part of the sound turns the drive down, from 0 (a plain saturator) to 1.",
        ),
        Parameter {
            name: "expand",
            rest: 0.5,
            unit: Unit::Natural {
                unit: "samples",
                lowest: 0.0,
                highest: 5000.0,
                to_plain: |samples| libm::cbrtf((samples / 5000.0).max(0.0)),
                from_plain: |c| c * c * c * 5000.0,
            },
            about: "How long the compression remembers what was clipped, in samples, from 0 to 5000 (at least 50). Longer keeps the level down for longer and compresses more.",
        },
        Parameter::plain(
            "output",
            1.0,
            "The output level, from 0 to 1, as a gain. It is shown in dB as 20 log10 of the value, so 1 is 0 dB.",
        ),
        Parameter::plain("mix", 1.0, "How much of the effect is in the output, from 0 (dry) to 1."),
    ],
    flush_denormals: false,
    make: |_| Box::new(Compresaturator::new()),
    memory: |_| size_of::<Compresaturator>() + 2 * LENGTH * size_of::<f32>(),
};

/// Microsoft's C library's `rand()`: from 0 to 32767, each instance its own state, starting where
/// the library's does unseeded.
#[derive(Clone, Copy)]
struct Rand(u32);

impl Rand {
    const UNSEEDED: Self = Self(1);

    #[inline(always)]
    fn next(&mut self) -> i32 {
        self.0 = self.0.wrapping_mul(214013).wrapping_add(2531011);
        ((self.0 >> 16) & 0x7fff) as i32
    }
}

/// `RAND_MAX`.
const RAND_MAX: f64 = 32767.0;

/// The plugin's state, in its names.
pub struct Compresaturator {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    d_count: i32,
    d_l: Box<[f32]>,
    last_width_l: i32,
    pad_factor_l: f64,
    d_r: Box<[f32]>,
    last_width_r: i32,
    pad_factor_r: f64,
    rand: Rand,
    // What `begin` works out for the loop.
    inputgain: f64,
    sat_comp: f64,
    widest_range: i32,
    output: f64,
    wet: f64,
}

impl Compresaturator {
    pub fn new() -> Self {
        Self {
            d_l: vec![0.0; LENGTH].into_boxed_slice(),
            d_r: vec![0.0; LENGTH].into_boxed_slice(),
            ..Self::unbuffered()
        }
    }

    /// Everything as the constructor sets it but the arrays, which are empty.
    fn unbuffered() -> Self {
        Self {
            a: 0.5,
            b: 0.5,
            c: 0.5,
            d: 1.0,
            e: 1.0,
            d_count: 0,
            d_l: Box::default(),
            last_width_l: 500,
            pad_factor_l: 0.0,
            d_r: Box::default(),
            last_width_r: 500,
            pad_factor_r: 0.0,
            rand: Rand::UNSEEDED,
            inputgain: 1.0,
            sat_comp: 0.0,
            widest_range: 50,
            output: 1.0,
            wet: 1.0,
        }
    }
}

impl Default for Compresaturator {
    fn default() -> Self {
        Self::new()
    }
}

/// One channel's saturation, as the plugin works it: returns the sample and its overspill.
#[inline(always)]
fn saturate(input: f64, inputgain: f64, pad_factor: &mut f64, last_width: i32, sat_comp: f64) -> (f64, f64, bool) {
    let mut sample = input;
    let mut temp = sample;
    let mut vari_speed = 1.0 + ((*pad_factor / f64::from(last_width)) * sat_comp);
    if vari_speed < 1.0 {
        vari_speed = 1.0;
    }
    let totalgain = inputgain / vari_speed;
    if totalgain != 1.0 {
        sample *= totalgain;
        if totalgain < 1.0 {
            temp *= totalgain;
        }
    }
    let mut bridgerectifier = sample.abs();
    let mut overspill = 0.0;
    let mut past = false;
    if bridgerectifier < 0.01 {
        *pad_factor *= 0.9999;
    }
    if bridgerectifier > 1.57079633 {
        bridgerectifier = 1.57079633;
        past = true;
    }
    bridgerectifier = libm::sin(bridgerectifier);
    if sample > 0.0 {
        sample = bridgerectifier;
        overspill = temp - bridgerectifier;
    }
    if sample < 0.0 {
        sample = -bridgerectifier;
        overspill = (-temp) - bridgerectifier;
    }
    (sample, overspill, past)
}

/// One channel's window: its pad grown by the newest overspill and the window grown or shrunk.
#[inline(always)]
fn window(d: &[f32], d_count: usize, pad_factor: &mut f64, last_width: &mut i32, target_width: i32, randy: f64) {
    *pad_factor += f64::from(d[d_count]);
    if (f64::from(target_width) * randy) > f64::from(*last_width) {
        *last_width += 1;
    } else {
        *pad_factor -= f64::from(d[d_count + *last_width as usize]);
        if target_width < *last_width {
            *last_width -= 1;
            if *last_width < 2 {
                *last_width = 2;
            }
            *pad_factor -= f64::from(d[d_count + *last_width as usize]);
        }
    }
    if *pad_factor < 0.0 {
        *pad_factor = 0.0;
    }
}

impl Effect for Compresaturator {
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
        self.inputgain = libm::pow(10.0, ((f64::from(self.a) * 24.0) - 12.0) / 20.0);
        let mut sat_comp = f64::from(self.b) * 2.0;
        // In floats, as the plugin works it, then truncated.
        let mut widest_range = (self.c * self.c * self.c * 5000.0) as i32;
        if widest_range < 50 {
            widest_range = 50;
        }
        sat_comp += (f64::from(widest_range) / 3000.0) * sat_comp;
        self.sat_comp = sat_comp;
        self.widest_range = widest_range;
        self.output = f64::from(self.d);
        self.wet = f64::from(self.e);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let dry_sample_l = f64::from(left);
        let dry_sample_r = f64::from(right);
        if self.d_count < 1 || self.d_count > 5000 {
            self.d_count = 5000;
        }
        let (mut input_l, _, _) =
            saturate(dry_sample_l, self.inputgain, &mut self.pad_factor_l, self.last_width_l, self.sat_comp);
        // The right channel's overspill and target are the ones the plugin keeps for both.
        let (mut input_r, overspill, past) =
            saturate(dry_sample_r, self.inputgain, &mut self.pad_factor_r, self.last_width_r, self.sat_comp);
        let target_width = if past { 8 } else { self.widest_range };

        let at = self.d_count as usize;
        let value = (overspill * self.sat_comp) as f32;
        self.d_l[at] = value;
        self.d_l[at + 5000] = value;
        self.d_r[at] = value;
        self.d_r[at + 5000] = value;
        self.d_count -= 1;
        let at = self.d_count as usize;
        let randy = f64::from(self.rand.next()) / RAND_MAX;
        window(&self.d_l, at, &mut self.pad_factor_l, &mut self.last_width_l, target_width, randy);
        let randy = f64::from(self.rand.next()) / RAND_MAX;
        window(&self.d_r, at, &mut self.pad_factor_r, &mut self.last_width_r, target_width, randy);

        if self.output < 1.0 {
            input_l *= self.output;
            input_r *= self.output;
        }
        if self.wet < 1.0 {
            input_l = (input_l * self.wet) + (dry_sample_l * (1.0 - self.wet));
            input_r = (input_r * self.wet) + (dry_sample_r * (1.0 - self.wet));
        }
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered();
        std::mem::swap(&mut fresh.d_l, &mut self.d_l);
        std::mem::swap(&mut fresh.d_r, &mut self.d_r);
        fresh.d_l.fill(0.0);
        fresh.d_r.fill(0.0);
        (fresh.a, fresh.b, fresh.c, fresh.d, fresh.e) = (self.a, self.b, self.c, self.d, self.e);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut Compresaturator, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn a_quiet_sound_comes_through_the_sine_curve() {
        let mut effect = Compresaturator::new();
        effect.set(1, 0.0);
        let x = |t: usize| 0.2 * libm::sinf(t as f32 * 0.01);
        for (t, s) in run(&mut effect, x, 2000).iter().enumerate() {
            assert_eq!(s[0], libm::sin(f64::from(x(t))) as f32, "{t}");
        }
    }

    #[test]
    fn overs_are_turned_down_and_no_mix_is_dry() {
        // Past 1 the sine clip takes something off, and what it takes off turns the drive down.
        let mut effect = Compresaturator::new();
        effect.set(1, 1.0);
        let x = |t: usize| 2.0 * libm::sinf(t as f32 * 0.02);
        let out = run(&mut effect, x, 40_000);
        let peak = |s: &[[f32; 2]]| s.iter().fold(0.0f32, |m, s| m.max(s[0].abs()));
        assert!(peak(&out[..300]) == 1.0 && peak(&out[30_000..]) < 0.95, "{}", peak(&out[30_000..]));
        let mut effect = Compresaturator::new();
        effect.set(0, 1.0);
        effect.set(4, 0.0);
        for (t, s) in run(&mut effect, x, 5000).iter().enumerate() {
            assert_eq!(s[0], x(t));
        }
    }
}

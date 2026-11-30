//! Drum Slam, Airwindows' three-band drum crusher, ported from Surge's copy
//! (libs/airwindows/src/DrumSlam.h, DrumSlam.cpp, DrumSlamProc.cpp; MIT, Chris Johnson).
//!
//! The sound, driven, is split into three bands by two pairs of one-pole low passes (two sets of
//! them, taken on alternate samples, as many Airwindows plugins do): lows below a low pass,
//! highs above a higher one, and mids between. Lows and highs are each held to 1 and rounded
//! by a cubic; the mids go through a sine clip twice, skewed by how fast they change, which is
//! what makes the slam. The three are summed and the drive taken back out.
//!
//! ```text
//! drive = 3 A + 1
//! low = lowpass(lowpass(x drive, 0.0819)), high = x drive - lowpass(lowpass(x drive, 0.378))
//! low' = clamp(low) - clamp(low)^3 0.448^2, times drive;  high' likewise with 0.599
//! skew = sin(min(|mid - last mid|, pi)) pi, signed, times mid times 1.557
//! mid' = sin(min(sin(min(|mid| + skew, pi/2)) drive + skew, pi/2)), signed as mid
//! y = (low' + mid' + high') / drive times output
//! ```
//!
//! Its drive is in dB, as the plugin shows it, the gain `3 A + 1` in dB: `A = (10^(dB/20) - 1) /
//! 3`, from 0 to 12 dB (the plugin's display stops at 12.0 dB, where the gain is 3.983, though
//! the gain goes on to 4). Output (a gain, which the plugin shows in dB as `20 log10(B)`) and mix
//! are from 0 to 1.
//!
//! Tested here (no mix is the dry sound; a quiet low tone at no drive comes through nearly as
//! it went in) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter, Unit};

pub const INFO: Info = Info {
    key: "drum slam",
    name: "Drum Slam",
    title: "Drum Slam",
    category: "airwindows/dynamics",
    order: 46,
    about: "Airwindows' Drum Slam, ported directly from Surge XT. It's a heavy drum crusher. It splits the sound into lows, mids, and highs and saturates each one differently, with the mids hit hardest. It makes drums fat, loud, and aggressive: a dirty compression without any compressor.",
    parameters: &[
        Parameter {
            name: "drive",
            rest: 0.0,
            unit: Unit::Natural {
                unit: "dB",
                lowest: 0.0,
                highest: 12.041_2,
                to_plain: |db| (libm::powf(10.0, db / 20.0) - 1.0) / 3.0,
                from_plain: |a| 20.0 * libm::log10f(a * 3.0 + 1.0),
            },
            about: "How hard the drums are driven into the three saturations, in dB, from 0 to 12.",
        },
        Parameter::plain(
            "output",
            1.0,
            "The output level, from 0 to 1, as a gain. It is shown in dB as 20 log10 of the value, so 1 is 0 dB.",
        ),
        Parameter::plain("mix", 1.0, "How much of the effect is in the output, from 0 (dry) to 1."),
    ],
    flush_denormals: false,
    make: |rate| Box::new(DrumSlam::new(rate)),
    memory: |_| size_of::<DrumSlam>(),
};

/// One channel's filters, the plugin's `iirSampleAL` to `iirSampleHL` (and `R`), and its
/// `lastSampleL`.
#[derive(Clone, Copy, Default)]
struct Channel {
    iir: [f64; 8],
    last_sample: f64,
}

/// The plugin's state, in its names.
pub struct DrumSlam {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    left: Channel,
    right: Channel,
    fp_flip: bool,
    // What `begin` works out for the loop.
    iir_amount_l: f64,
    iir_amount_h: f64,
    drive: f64,
    out: f64,
    wet: f64,
    dry: f64,
}

impl DrumSlam {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.0,
            b: 1.0,
            c: 1.0,
            left: Channel::default(),
            right: Channel::default(),
            fp_flip: true,
            iir_amount_l: 0.0,
            iir_amount_h: 0.0,
            drive: 1.0,
            out: 1.0,
            wet: 1.0,
            dry: 0.0,
        }
    }
}

/// The plugin's filter indices: A, B, C, D, E, F, G, H.
const A: usize = 0;
const B: usize = 1;
const C: usize = 2;
const D: usize = 3;
const E: usize = 4;
const F: usize = 5;
const G: usize = 6;
const H: usize = 7;

/// The bands of one channel's driven sample: low, mid, high.
#[inline(always)]
fn bands(c: &mut Channel, x: f64, flip: bool, low: f64, high: f64) -> (f64, f64, f64) {
    let (a, b, e, f) = if flip { (A, B, E, F) } else { (C, D, G, H) };
    let iir = &mut c.iir;
    iir[a] = (iir[a] * (1.0 - low)) + (x * low);
    iir[b] = (iir[b] * (1.0 - low)) + (iir[a] * low);
    iir[e] = (iir[e] * (1.0 - high)) + (x * high);
    iir[f] = (iir[f] * (1.0 - high)) + (iir[e] * high);
    (iir[b], iir[f] - iir[b], x - iir[f])
}

/// One channel's three bands saturated and summed.
#[inline(always)]
fn slam(c: &mut Channel, mut low: f64, mut mid: f64, mut high: f64, drive: f64, out: f64) -> f64 {
    low = low.clamp(-1.0, 1.0);
    low -= low * (low.abs() * 0.448) * (low.abs() * 0.448);
    low *= drive;
    high = high.clamp(-1.0, 1.0);
    high -= high * (high.abs() * 0.599) * (high.abs() * 0.599);
    high *= drive;
    mid *= drive;
    let mut skew = mid - c.last_sample;
    c.last_sample = mid;
    let mut bridgerectifier = skew.abs();
    if bridgerectifier > 3.1415926 {
        bridgerectifier = 3.1415926;
    }
    bridgerectifier = libm::sin(bridgerectifier);
    if skew > 0.0 {
        skew = bridgerectifier * 3.1415926;
    } else {
        skew = -bridgerectifier * 3.1415926;
    }
    skew *= mid;
    skew *= 1.557079633;
    bridgerectifier = mid.abs();
    bridgerectifier += skew;
    if bridgerectifier > 1.57079633 {
        bridgerectifier = 1.57079633;
    }
    bridgerectifier = libm::sin(bridgerectifier);
    bridgerectifier *= drive;
    bridgerectifier += skew;
    if bridgerectifier > 1.57079633 {
        bridgerectifier = 1.57079633;
    }
    bridgerectifier = libm::sin(bridgerectifier);
    mid = if mid > 0.0 { bridgerectifier } else { -bridgerectifier };
    ((low + mid + high) / drive) * out
}

impl Effect for DrumSlam {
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
        let mut iir_amount_l = 0.0819;
        iir_amount_l /= overallscale;
        let mut iir_amount_h = 0.377933067;
        iir_amount_h /= overallscale;
        self.iir_amount_l = iir_amount_l;
        self.iir_amount_h = iir_amount_h;
        self.drive = (f64::from(self.a) * 3.0) + 1.0;
        self.out = f64::from(self.b);
        self.wet = f64::from(self.c);
        self.dry = 1.0 - self.wet;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let dry_sample_l = f64::from(left);
        let dry_sample_r = f64::from(right);
        let (low, high, drive, flip) = (self.iir_amount_l, self.iir_amount_h, self.drive, self.fp_flip);
        let (low_l, mid_l, high_l) = bands(&mut self.left, dry_sample_l * drive, flip, low, high);
        let (low_r, mid_r, high_r) = bands(&mut self.right, dry_sample_r * drive, flip, low, high);
        self.fp_flip = !self.fp_flip;
        let mut input_l = slam(&mut self.left, low_l, mid_l, high_l, drive, self.out);
        let mut input_r = slam(&mut self.right, low_r, mid_r, high_r, drive, self.out);
        if self.wet != 1.0 {
            input_l = (input_l * self.wet) + (dry_sample_l * self.dry);
            input_r = (input_r * self.wet) + (dry_sample_r * self.dry);
        }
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

    fn run(effect: &mut DrumSlam, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn no_mix_is_dry_and_a_quiet_low_tone_comes_through() {
        let x = |t: usize| 0.01 * libm::sinf(t as f32 * 0.005);
        let mut slam = DrumSlam::new(44_100.0);
        slam.set(0, 1.0);
        slam.set(2, 0.0);
        for (t, s) in run(&mut slam, x, 5000).iter().enumerate() {
            assert_eq!(*s, [x(t), -x(t)]);
        }
        // Quiet, the curves are nearly straight and the three bands sum back to the sound.
        let mut slam = DrumSlam::new(44_100.0);
        let out = run(&mut slam, x, 20_000);
        for (t, s) in out.iter().enumerate().skip(10_000) {
            assert!((s[0] - x(t)).abs() < 0.002, "{t} {} {}", s[0], x(t));
        }
    }
}

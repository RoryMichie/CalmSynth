//! Focus, Airwindows' saturation of the midrange alone, ported from Surge's copy
//! (libs/airwindows/src/Focus.h, Focus.cpp, FocusProc.cpp; MIT, Chris Johnson).
//!
//! The sound goes through a sine, a band pass fixed at 3.515775 kHz whose width is the focus
//! control, and an arcsine (Airwindows' Console5 encoding around the filter). The difference
//! between that and the sound is kept aside (UnBox); the band is raised by the boost and
//! saturated by one of five curves, set by the boost output, and the rest of the sound added
//! back. So only the focussed band is distorted.
//!
//! ```text
//! boost = 10^(12 A / 20)                      0 to 12 dB
//! q = (2 B^3)^2 + 0.0001                      the band's resonance: narrow at 1, wide at 0
//! band = asin(clamp(bandpass(sin x), -1, 1));  ground = x - band
//! y = curve(band boost) D + ground
//! curves: density sin(clamp(x, pi/2)); drive (x - x (0.6 |x|)^2) 1.6 after a clip at 1;
//!         spiral sin(x |x|) / |x| after a clip at 1.2533; mojo sin(x |x|^(1/4) pi/2) / |x|^(1/4)
//!         0.987654321; dyno sin(x x^4) / x^4 1.1654321
//! ```
//!
//! Boost is in dB, as the plugin shows it: `A = dB / 12`. Boost output is a plain level from 0
//! to 1 (the plugin shows it in dB, minus infinity at 0); it sets only the focussed band. Mode is
//! a choice.
//!
//! Tested here (with no boost and the density curve, a quiet sound comes back almost as it
//! went in; the output level turns down only the band) and with every Airwindows kind in
//! testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter, Unit};
use std::f64::consts::PI;

pub const INFO: Info = Info {
    key: "focus",
    name: "Focus",
    title: "Focus",
    category: "airwindows/saturation",
    order: 320,
    about: "Airwindows' Focus, ported directly from Surge XT. It saturates only a band of the midrange around 3.5 kHz, where the ear is most sensitive, and leaves the lows and highs clean. There are five types of distortion to choose from. It brings a sound forward in a mix without making it muddy or harsh.",
    parameters: &[
        Parameter {
            name: "boost",
            rest: 0.0,
            unit: Unit::Natural {
                unit: "dB",
                lowest: 0.0,
                highest: 12.0,
                to_plain: |db| db / 12.0,
                from_plain: |a| a * 12.0,
            },
            about: "How hard the focused band is driven into the curve, in dB, from 0 to 12.",
        },
        Parameter::plain("focus", 0.5, "How narrow the band is, from 0 (broad) to 1 (a narrow, ringing peak)."),
        Parameter::choice(
            "mode",
            0,
            &["density", "drive", "spiral", "mojo", "dyno"],
            "The curve that saturates the band: density is a sine, drive is a cubic, spiral is a softer sine, mojo is a flattening fold, and dyno raises the peaks.",
        ),
        Parameter::plain(
            "boost output",
            1.0,
            "The level of the focused band after the curve, from 0 (silent) to 1. The plugin shows it in dB.",
        ),
        Parameter::plain("mix", 1.0, "How much of the effect is in the output, from 0 (only the dry sound) to 1."),
    ],
    flush_denormals: false,
    make: |rate| Box::new(Focus::new(rate)),
    memory: |_| size_of::<Focus>(),
};

/// The plugin's state, in its names.
pub struct Focus {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    figure_l: [f64; 9],
    figure_r: [f64; 9],
    // What `begin` works out for the loop.
    boost: f64,
    mode: i32,
    output: f64,
    wet: f64,
}

impl Focus {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.0,
            b: 0.5,
            c: 0.0,
            d: 1.0,
            e: 1.0,
            figure_l: [0.0; 9],
            figure_r: [0.0; 9],
            boost: 1.0,
            mode: 0,
            output: 1.0,
            wet: 1.0,
        }
    }
}

/// The band pass, one sample, as the plugin interleaves it.
#[inline(always)]
fn band(f: &mut [f64; 9], x: f64) -> f64 {
    let temp = (x * f[2]) + f[7];
    f[7] = -(temp * f[5]) + f[8];
    f[8] = (x * f[4]) - (temp * f[6]);
    temp
}

/// The curve of `mode`.
#[inline(always)]
fn curve(mode: i32, x: f64) -> f64 {
    match mode {
        0 => libm::sin(x.clamp(-1.570796326794897, 1.570796326794897)),
        1 => {
            let mut x = x.clamp(-1.0, 1.0);
            x -= x * (x.abs() * 0.6) * (x.abs() * 0.6);
            x * 1.6
        }
        2 => {
            let x = x.clamp(-1.2533141373155, 1.2533141373155);
            libm::sin(x * x.abs()) / if x == 0.0 { 1.0 } else { x.abs() }
        }
        3 => {
            let mojo = libm::pow(x.abs(), 0.25);
            if mojo > 0.0 { (libm::sin(x * mojo * PI * 0.5) / mojo) * 0.987654321 } else { x }
        }
        4 => {
            let dyno = libm::pow(x.abs(), 4.0);
            if dyno > 0.0 { (libm::sin(x * dyno) / dyno) * 1.1654321 } else { x }
        }
        _ => x,
    }
}

impl Focus {
    #[inline(always)]
    fn channel(&self, f: &mut [f64; 9], dry: f64) -> f64 {
        let mut x = libm::sin(dry);
        x = band(f, x);
        x = libm::asin(x.clamp(-1.0, 1.0));
        let ground = dry - x;
        x *= self.boost;
        x = curve(self.mode, x);
        if self.output != 1.0 {
            x *= self.output;
        }
        x += ground;
        if self.wet != 1.0 {
            x = (x * self.wet) + (dry * (1.0 - self.wet));
        }
        x
    }
}

impl Effect for Focus {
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
        self.boost = libm::pow(10.0, (f64::from(self.a) * 12.0) / 20.0);
        let freq = 3515.775 / self.sample_rate;
        let q = libm::pow(libm::pow(f64::from(self.b), 3.0) * 2.0, 2.0) + 0.0001;
        self.mode = (f64::from(self.c) * 4.999) as i32;
        self.output = f64::from(self.d);
        self.wet = f64::from(self.e);
        let k = libm::tan(PI * freq);
        let norm = 1.0 / (1.0 + k / q + k * k);
        for f in [&mut self.figure_l, &mut self.figure_r] {
            f[0] = freq;
            f[1] = q;
            f[2] = k / q * norm;
            f[4] = -f[2];
            f[5] = 2.0 * (k * k - 1.0) * norm;
            f[6] = (1.0 - k / q + k * k) * norm;
        }
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let (mut fl, mut fr) = (self.figure_l, self.figure_r);
        let l = self.channel(&mut fl, f64::from(left));
        let r = self.channel(&mut fr, f64::from(right));
        (self.figure_l, self.figure_r) = (fl, fr);
        [l as f32, r as f32]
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

    fn run(focus: &mut Focus, input: impl Fn(usize) -> f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|t| {
                if t % 4 == 0 {
                    focus.begin();
                }
                focus.sample(input(t), input(t))[0]
            })
            .collect()
    }

    #[test]
    fn quiet_it_is_nearly_the_sound_and_the_output_takes_only_the_band() {
        // Quiet, the sines are near straight lines, and band + ground is the sound.
        let input = |t: usize| libm::sinf(t as f32 * 0.5) * 0.01;
        let out = run(&mut Focus::new(44_100.0), input, 4000);
        for (t, y) in out.iter().enumerate() {
            assert!((y - input(t)).abs() < 1e-6, "{t}");
        }
        // Narrow, with the band's output at 0, a tone at its centre is taken away and a low one
        // is left.
        let level = |w: f32| {
            let mut focus = Focus::new(44_100.0);
            focus.set(1, 1.0);
            focus.set(3, 0.0);
            let out = run(&mut focus, |t| libm::sinf(t as f32 * w) * 0.1, 40_000);
            out[20_000..].iter().map(|y| f64::from(*y).powi(2)).sum::<f64>() / 20_000.0
        };
        let centre = level((2.0 * PI * 3515.775 / 44_100.0) as f32);
        let low = level(0.005);
        assert!(centre < 0.005 * 0.1 && low > 0.005 * 0.9, "{centre} {low}");
    }
}

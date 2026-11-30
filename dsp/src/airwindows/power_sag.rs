//! Power Sag, Airwindows' sagging power supply, ported from Surge's copy
//! (libs/airwindows/src/PowerSag.h, PowerSag.cpp, PowerSagProc.cpp; MIT, Chris Johnson).
//!
//! A running mean of the level over a window, the sag, sets how the sound is shaped: with little
//! level it is fattened by a sine, and as the level sags the supply it is starved, thinned by
//! the curve 1 - cos, and past full sag turned down, as an amplifier's power supply droops under
//! a loud passage and recovers.
//!
//! ```text
//! intensity = 80 A^5; window = floor(3900 B^2) + 1 samples
//! control = mean of |x| intensity over the window, less 0.000001; held from 0 to 1, and past
//!     1 the sound turned down by as much (to half at most)
//! thickness = 1 - 2 control
//! shaped = sin(|x|) if thickness > 0, else 1 - cos(|x|), with x's sign (|x| at most pi / 2)
//! out = x (1 - |thickness|) + shaped |thickness|, times the turn down
//! ```
//!
//! Both parameters are from 0 to 1, as the plugin's percent: the depth sets how strongly the
//! level sags the supply (80 A^5), the speed how long the window is (up to 3901 samples, at any
//! rate), its default of 0.25 being 244 samples.
//!
//! Where it differs from the plugin: its buffers are cleared whole, where the plugin's
//! constructor leaves the last sample of each unset (which it never reaches).
//!
//! Tested here (with no depth it fattens by the sine, and a steady loud level starves it, turned down
//! by the overspill until its window is full) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::common::{self, zeros};
use super::{Effect, Info, Parameter};

/// The plugin's buffers' length.
const LENGTH: usize = 9000;

pub const INFO: Info = Info {
    key: "power sag",
    name: "Power Sag",
    title: "Power Sag",
    category: "airwindows/saturation",
    order: 362,
    about: "Airwindows' Power Sag, ported directly from Surge XT. It imitates an amplifier's power supply drooping under load. Quiet sound is fattened, loud passages are thinned and pulled down as the supply sags, and it recovers afterwards. Depth sets how much it sags, and speed sets how quickly it follows.",
    parameters: &[
        Parameter::plain("depth", 0.5, "How strongly loud sound sags the supply, from 0 (never) to 1."),
        Parameter::plain(
            "speed",
            0.25,
            "How long a stretch of sound the sag follows, from 0 (one sample, quick) to 1 (about 3900 samples, slow).",
        ),
    ],
    flush_denormals: false,
    make: |_| Box::new(PowerSag::new()),
    memory: |_| size_of::<PowerSag>() + 2 * LENGTH * size_of::<f64>(),
};

/// The plugin's state, in its names.
pub struct PowerSag {
    a: f32,
    b: f32,
    fpd_l: u32,
    fpd_r: u32,
    d_l: Box<[f64]>,
    d_r: Box<[f64]>,
    control_l: f64,
    control_r: f64,
    gcount: i32,
    // What `begin` works out for the loop.
    intensity: f64,
    offset_a: i32,
}

impl PowerSag {
    pub fn new() -> Self {
        Self { d_l: zeros(LENGTH), d_r: zeros(LENGTH), ..Self::unbuffered() }
    }

    /// Everything as the constructor sets it but the buffers, which are empty.
    fn unbuffered() -> Self {
        let (fpd_l, fpd_r) = common::seeds();
        Self {
            a: 0.5,
            b: 0.25,
            fpd_l,
            fpd_r,
            d_l: Box::default(),
            d_r: Box::default(),
            control_l: 0.0,
            control_r: 0.0,
            gcount: 0,
            intensity: 0.0,
            offset_a: 1,
        }
    }
}

impl Default for PowerSag {
    fn default() -> Self {
        Self::new()
    }
}

/// One channel: the sag moved, and the sound shaped by it.
#[inline(always)]
fn sag(d: &mut [f64], control: &mut f64, gcount: i32, offset_a: i32, intensity: f64, mut x: f64) -> f64 {
    let at = gcount as usize;
    d[at] = x.abs() * intensity;
    d[at + 4000] = d[at];
    let offset = f64::from(offset_a);
    *control += d[at] / offset;
    *control -= d[at + offset_a as usize] / offset;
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
    if x > 0.0 {
        x = (x * (1.0 - out)) + (bridgerectifier * out);
    } else {
        x = (x * (1.0 - out)) - (bridgerectifier * out);
    }
    x * clamp
}

impl Effect for PowerSag {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        self.intensity = libm::pow(f64::from(self.a), 5.0) * 80.0;
        let depth_a = libm::pow(f64::from(self.b), 2.0);
        self.offset_a = (depth_a * 3900.0) as i32 + 1;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        if input_l.abs() < 1.18e-23 {
            input_l = f64::from(self.fpd_l) * 1.18e-17;
        }
        if input_r.abs() < 1.18e-23 {
            input_r = f64::from(self.fpd_r) * 1.18e-17;
        }
        if self.gcount < 0 || self.gcount > 4000 {
            self.gcount = 4000;
        }
        let (gcount, offset_a, intensity) = (self.gcount, self.offset_a, self.intensity);
        input_l = sag(&mut self.d_l, &mut self.control_l, gcount, offset_a, intensity, input_l);
        input_r = sag(&mut self.d_r, &mut self.control_r, gcount, offset_a, intensity, input_r);
        self.gcount -= 1;
        input_l = common::stepped_dither(input_l, &mut self.fpd_l);
        input_r = common::stepped_dither(input_r, &mut self.fpd_r);
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered();
        std::mem::swap(&mut fresh.d_l, &mut self.d_l);
        std::mem::swap(&mut fresh.d_r, &mut self.d_r);
        fresh.d_l.fill(0.0);
        fresh.d_r.fill(0.0);
        (fresh.a, fresh.b) = (self.a, self.b);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut PowerSag, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn with_no_depth_it_fattens_by_the_sine() {
        let mut effect = PowerSag::new();
        effect.set(0, 0.0);
        let input = |t: usize| libm::sinf(t as f32 * 0.01) * 0.8;
        for (t, s) in run(&mut effect, input, 2000).iter().enumerate() {
            let x = f64::from(input(t));
            let expected = libm::sin(x.abs()) * x.signum();
            assert!((f64::from(s[0]) - expected).abs() < 1e-6, "{t}");
        }
    }

    #[test]
    fn a_steady_loud_level_starves_it_and_turns_it_down_until_the_window_fills() {
        // A steady 0.9 at full depth: each sample adds 72 / 244 to the sag, which is held at 1,
        // starving the sound to 1 - cos 0.9 and turning it down by the overspill, 1 - 72 / 244,
        // until the window is full; then what leaves it is what comes in, and it is only starved.
        let mut effect = PowerSag::new();
        effect.set(0, 1.0);
        let out = run(&mut effect, |_| 0.9, 2000);
        let starved = 1.0 - libm::cos(f64::from(0.9f32));
        let offset = 244.0;
        let overspill = f64::from(0.9f32) * 80.0 / offset;
        for (t, s) in out.iter().enumerate().take(200).skip(10) {
            assert!((f64::from(s[0]) - starved * (1.0 - overspill)).abs() < 1e-4, "{t} {}", s[0]);
        }
        // (Less a leak of 0.000001 a sample from the sag, which lets a little of the sound back.)
        for (t, s) in out.iter().enumerate().skip(400) {
            assert!((f64::from(s[0]) - starved).abs() < 2e-3, "{t} {}", s[0]);
        }
    }
}

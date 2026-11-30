//! Tape Dust, Airwindows' tape hiss and crackle that follows the sound, ported from Surge's copy
//! (libs/airwindows/src/TapeDust.h, TapeDust.cpp, TapeDustProc.cpp; MIT, Chris Johnson).
//!
//! Every sample the sound is turned down by a random amount, and a little random noise is added,
//! its sign flipped every sample so that it is bright, and quieter where the sound moves fast.
//!
//! ```text
//! range = 5 A^2; depth = rand() / RAND_MAX range + 0.4 range + 1       every sample
//! noise = (another rand() / RAND_MAX) (1 - |x - previous x|) 0.002 range, its sign flipped
//!     every other sample
//! out = noise + x / depth, then the mix B
//! ```
//!
//! The plugin means to keep the last ten samples and spread the sound over as many of them as
//! the depth reaches, a short moving average; but its loop to move them along counts down from 9
//! while the count is below 0, so it never runs, and only the newest sample is ever there. So the
//! moving average is the sample itself over the depth, and the "previous" sample is always 0. The
//! port does as the plugin does.
//!
//! Both parameters are from 0 to 1, as the plugin's percent. At an amount of 0 it is the sound,
//! with the plugin's floating-point dither.
//!
//! Where it differs from the plugin: the plugin draws its noise from C's rand(), whose state is
//! shared by everything in the process that calls it, so no two runs of Surge give the same
//! noise. The port draws it from its own copy of Windows' rand() (deck_wrecka.rs's `Rand`, the
//! same numbers and distribution), so that it is the same every time.
//!
//! Tested here (at 0 it is the sound but for the dither, and turned up it turns the sound down
//! and adds noise) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::deck_wrecka::Rand;
use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "tape dust",
    name: "Tape Dust",
    title: "Tape Dust",
    category: "airwindows/noise",
    order: 205,
    about: "Airwindows' Tape Dust, ported directly from Surge XT. It adds the hiss and grit of old tape: a bright noise and a random flutter in level, both of which follow the sound. A little ages a sound. At full, the sound is buried in dust.",
    parameters: &[
        Parameter::plain("amount", 0.5, "How much dust and flutter, from 0 (none) to 1."),
        Parameter::plain(
            "mix",
            0.5,
            "How much of the dusty sound is in the output compared with the clean sound, from 0 to 1.",
        ),
    ],
    flush_denormals: false,
    make: |_| Box::new(TapeDust::new()),
    memory: |_| size_of::<TapeDust>(),
};

/// The plugin's state, in its names.
pub struct TapeDust {
    a: f32,
    b: f32,
    fpd_l: u32,
    fpd_r: u32,
    fp_flip: bool,
    b_l: [f64; 11],
    f_l: [f64; 11],
    b_r: [f64; 11],
    f_r: [f64; 11],
    rand: Rand,
    // What `begin` works out for the loop.
    r_range: f64,
    xfuzz: f64,
    r_offset: f64,
    wet: f64,
}

impl TapeDust {
    pub fn new() -> Self {
        let (fpd_l, fpd_r) = common::seeds();
        Self {
            a: 0.5,
            b: 0.5,
            fpd_l,
            fpd_r,
            fp_flip: true,
            b_l: [0.0; 11],
            f_l: [0.0; 11],
            b_r: [0.0; 11],
            f_r: [0.0; 11],
            rand: Rand::new(),
            r_range: 0.0,
            xfuzz: 0.0,
            r_offset: 1.0,
            wet: 0.0,
        }
    }
}

impl Default for TapeDust {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for TapeDust {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        self.r_range = libm::pow(f64::from(self.a), 2.0) * 5.0;
        self.xfuzz = self.r_range * 0.002;
        self.r_offset = (self.r_range * 0.4) + 1.0;
        self.wet = f64::from(self.b);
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
        let dry_l = input_l;
        let dry_r = input_r;
        // The plugin's loop to move the samples along never runs (see the header).
        self.b_l[0] = input_l;
        self.b_r[0] = input_r;
        input_l = self.rand.unit();
        input_r = self.rand.unit();
        let r_depth_l = (input_l * self.r_range) + self.r_offset;
        let r_depth_r = (input_r * self.r_range) + self.r_offset;
        let (mut gain_l, mut gain_r) = (r_depth_l, r_depth_r);
        input_l *= (1.0 - (self.b_l[0] - self.b_l[1]).abs()) * self.xfuzz;
        input_r *= (1.0 - (self.b_r[0] - self.b_r[1]).abs()) * self.xfuzz;
        if self.fp_flip {
            input_l = -input_l;
            input_r = -input_r;
        }
        self.fp_flip = !self.fp_flip;
        for count in 0..9 {
            if gain_l > 1.0 {
                self.f_l[count] = 1.0;
                gain_l -= 1.0;
            } else {
                self.f_l[count] = gain_l;
                gain_l = 0.0;
            }
            if gain_r > 1.0 {
                self.f_r[count] = 1.0;
                gain_r -= 1.0;
            } else {
                self.f_r[count] = gain_r;
                gain_r = 0.0;
            }
            self.f_l[count] /= r_depth_l;
            self.f_r[count] /= r_depth_r;
            input_l += self.b_l[count] * self.f_l[count];
            input_r += self.b_r[count] * self.f_r[count];
        }
        if self.wet < 1.0 {
            input_l = (input_l * self.wet) + (dry_l * (1.0 - self.wet));
            input_r = (input_r * self.wet) + (dry_r * (1.0 - self.wet));
        }
        input_l = common::stepped_dither(input_l, &mut self.fpd_l);
        input_r = common::stepped_dither(input_r, &mut self.fpd_r);
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b) = (self.a, self.b);
        *self = Self::new();
        (self.a, self.b) = (a, b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut TapeDust, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn at_0_it_is_the_sound_but_for_the_dither() {
        let mut effect = TapeDust::new();
        effect.set(0, 0.0);
        let input = |t: usize| libm::sinf(t as f32 * 0.05) * 0.5;
        for (t, s) in run(&mut effect, input, 4800).iter().enumerate() {
            let x = input(t);
            // Silence is the plugin's tiny stand-in, its state times 1.18e-17, about 5e-8.
            assert!((s[0] - x).abs() <= x.abs() * 3e-7 + 1e-7, "{t}");
        }
    }

    #[test]
    fn turned_up_it_turns_the_sound_down_and_adds_noise() {
        let mut effect = TapeDust::new();
        effect.set(0, 1.0);
        effect.set(1, 1.0);
        let input = |t: usize| libm::sinf(t as f32 * 0.05) * 0.5;
        let out = run(&mut effect, input, 4800);
        // The depth is from 3 to 8 at full amount: the sound is a third to an eighth, give or
        // take the noise, at most 0.01.
        for (t, s) in out.iter().enumerate() {
            let x = f64::from(input(t));
            let y = f64::from(s[0]);
            assert!(y.abs() <= x.abs() / 3.0 + 0.0101, "{t} {x} {y}");
        }
        // In silence, the noise alone, flipping sign.
        let mut quiet = TapeDust::new();
        quiet.set(0, 1.0);
        quiet.set(1, 1.0);
        let out = run(&mut quiet, |_| 0.0, 4800);
        assert!(out[100..].iter().any(|s| s[0].abs() > 1e-3));
        assert!(out[1000..].windows(2).all(|w| w[0][0] * w[1][0] <= 1e-14));
    }
}

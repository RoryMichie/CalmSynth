//! Drive, Airwindows' simple overdrive, ported from Surge's copy (libs/airwindows/src/Drive.h,
//! Drive.cpp, DriveProc.cpp; MIT, Chris Johnson).
//!
//! The sound goes through a one-pole high pass (two taking turns on even and odd samples), is
//! clipped at 1, and is then bent by a cubic soft clip as many times as the drive needs: each
//! pass takes off `x |x|^2 g^2` and raises what is left by `1 + g`, with `g` at most 0.6, the
//! drive used up 0.6 at a time and the remainder in a last pass.
//!
//! ```text
//! out = (2 A)^2
//! while out > 0.6:  out -= 0.6;  x = (x - x (0.6 |x|)^2) 1.6
//! x = (x - x (out |x|)^2) (1 + out)
//! highpass = B^3 / overallscale
//! ```
//!
//! Then the output level (heard below 1) and the mix. Output is a plain level from 0 to 1 (the
//! plugin shows it in dB, minus infinity at 0).
//!
//! Tested here (with no drive, a sound under full scale passes untouched; with drive, a full
//! sine's peak is as the plugin's cubic passes give it) and with every Airwindows kind in
//! testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "drive",
    name: "Drive",
    title: "Drive",
    category: "airwindows/saturation",
    order: 310,
    about: "Airwindows' Drive, ported directly from Surge XT. It's a plain overdrive made of soft cubic clipping, applied more times as the drive goes up. It ranges from a little warmth to a thick, fuzzy roar. A high pass before it stops the lows from turning to mud.",
    parameters: &[
        Parameter::plain("drive", 0.0, "How hard it is driven, from 0 (clean) to 1 (heavy distortion)."),
        Parameter::plain(
            "highpass",
            0.0,
            "How much of the low end is removed before the drive, from 0 (none) to 1 (everything except the highs).",
        ),
        Parameter::plain(
            "output",
            1.0,
            "The output level, from 0 (silent) to 1 (unchanged). The plugin shows it in dB.",
        ),
        Parameter::plain("mix", 1.0, "How much of the driven sound is in the output, from 0 (dry) to 1."),
    ],
    flush_denormals: false,
    make: |rate| Box::new(Drive::new(rate)),
    memory: |_| size_of::<Drive>(),
};

/// The plugin's state, in its names.
pub struct Drive {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    iir_sample_al: f64,
    iir_sample_bl: f64,
    iir_sample_ar: f64,
    iir_sample_br: f64,
    fp_flip: bool,
    // What `begin` works out for the loop.
    driveone: f64,
    iir_amount: f64,
    output: f64,
    wet: f64,
    dry: f64,
}

impl Drive {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.0,
            b: 0.0,
            c: 1.0,
            d: 1.0,
            iir_sample_al: 0.0,
            iir_sample_bl: 0.0,
            iir_sample_ar: 0.0,
            iir_sample_br: 0.0,
            fp_flip: true,
            driveone: 0.0,
            iir_amount: 0.0,
            output: 1.0,
            wet: 1.0,
            dry: 0.0,
        }
    }
}

/// The plugin's cubic soft clip by `g`: `x - x (|x| g)^2`, raised by `1 + g`.
#[inline(always)]
fn bend(x: f64, g: f64) -> f64 {
    let mut x = x;
    x -= x * (x.abs() * g) * (x.abs() * g);
    x *= 1.0 + g;
    x
}

impl Effect for Drive {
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
        let overallscale = super::common::overallscale(self.sample_rate);
        self.driveone = libm::pow(f64::from(self.a) * 2.0, 2.0);
        self.iir_amount = libm::pow(f64::from(self.b), 3.0) / overallscale;
        self.output = f64::from(self.c);
        self.wet = f64::from(self.d);
        self.dry = 1.0 - self.wet;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        const GLITCH: f64 = 0.60;
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        let dry_l = input_l;
        let dry_r = input_r;
        let iir = self.iir_amount;

        if self.fp_flip {
            self.iir_sample_al = (self.iir_sample_al * (1.0 - iir)) + (input_l * iir);
            input_l -= self.iir_sample_al;
            self.iir_sample_ar = (self.iir_sample_ar * (1.0 - iir)) + (input_r * iir);
            input_r -= self.iir_sample_ar;
        } else {
            self.iir_sample_bl = (self.iir_sample_bl * (1.0 - iir)) + (input_l * iir);
            input_l -= self.iir_sample_bl;
            self.iir_sample_br = (self.iir_sample_br * (1.0 - iir)) + (input_r * iir);
            input_r -= self.iir_sample_br;
        }
        self.fp_flip = !self.fp_flip;

        input_l = input_l.clamp(-1.0, 1.0);
        input_r = input_r.clamp(-1.0, 1.0);

        let mut out = self.driveone;
        while out > GLITCH {
            out -= GLITCH;
            input_l = bend(input_l, GLITCH);
            input_r = bend(input_r, GLITCH);
        }
        input_l = bend(input_l, out);
        input_r = bend(input_r, out);

        if self.output < 1.0 {
            input_l *= self.output;
            input_r *= self.output;
        }
        if self.wet < 1.0 {
            input_l = (dry_l * self.dry) + (input_l * self.wet);
            input_r = (dry_r * self.dry) + (input_r * self.wet);
        }
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d) = (self.a, self.b, self.c, self.d);
        *self = Self::new(self.sample_rate);
        (self.a, self.b, self.c, self.d) = (a, b, c, d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_it_is_the_sound_and_driven_it_bends_as_the_plugin_does() {
        let mut drive = Drive::new(44_100.0);
        drive.begin();
        for x in [0.5f32, -0.25, 0.99] {
            assert_eq!(drive.sample(x, x), [x, x]);
        }
        // At full drive, out = 4: six passes at 0.6 and the 0.4 left over.
        let mut drive = Drive::new(44_100.0);
        drive.set(0, 1.0);
        drive.begin();
        let pass = |x: f64, g: f64| (x - x * (x.abs() * g).powi(2)) * (1.0 + g);
        let mut expected = 1.0f64;
        for _ in 0..6 {
            expected = pass(expected, 0.6);
        }
        expected = pass(expected, 4.0 - 6.0 * 0.6);
        assert!((f64::from(drive.sample(1.0, 1.0)[0]) - expected).abs() < 1e-6);
    }
}

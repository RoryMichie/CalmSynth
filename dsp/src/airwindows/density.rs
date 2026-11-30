//! Density, Airwindows' saturator that can make a sound denser or thinner, ported from Surge's
//! copy (libs/airwindows/src/Density.h, Density.cpp, DensityProc.cpp; MIT, Chris Johnson).
//!
//! After a one-pole high pass (two taking turns on even and odd samples), the sound is put
//! through a sine saturator once for each whole step of density past 1, and then blended with
//! one more pass by what is left: towards the sine where the density is above 0, which fattens,
//! and towards `1 - cos` where it is below, which starves the sound of its body and leaves it
//! thin and spiky.
//!
//! ```text
//! density = 5 A - 1                       from -1 to 4, 0 at A = 0.2
//! out = |density| less its whole part (at most 1)
//! passes while d |d| > 1, counting down:  x = sign(x) sin(min(|x| pi/2, pi/2))
//! b = sin(min(|x| pi/2, pi/2)) where density > 0, else 1 - cos(...)
//! x = x (1 - out) + sign(x) b out
//! highpass = B^3 / overallscale
//! ```
//!
//! Then the output level (heard below 1) and the mix. Output is a plain level from 0 to 1 (the
//! plugin shows it in dB, minus infinity at 0).
//!
//! Tested here (at its defaults it is the sound; at density 0.5, half the sine blended
//! in) and with
//! every Airwindows kind in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "density",
    name: "Density",
    title: "Density",
    category: "airwindows/saturation",
    order: 300,
    about: "Airwindows' Density, ported directly from Surge XT. It's a saturator. Turned up, it makes a sound denser and louder with sine-shaped soft clipping, applied repeatedly at extreme settings. Turned below its default, it thins the sound out into something lean and spiky. It's good on drums, bass, and anything that needs more weight.",
    parameters: &[
        Parameter::plain(
            "density",
            0.2,
            "How dense the sound is made, from 0 (thinned, -1x) through 0.2 (unchanged) to 1 (saturated four times, 4x).",
        ),
        Parameter::plain(
            "highpass",
            0.0,
            "How much of the low end is removed before the saturation, from 0 (none) to 1 (everything except the highs).",
        ),
        Parameter::plain(
            "output",
            1.0,
            "The output level, from 0 (silent) to 1 (unchanged). The plugin shows it in dB.",
        ),
        Parameter::plain("mix", 1.0, "How much of the effect is in the output, from 0 (dry) to 1."),
    ],
    flush_denormals: false,
    make: |rate| Box::new(Density::new(rate)),
    memory: |_| size_of::<Density>(),
};

/// The plugin's state, in its names.
pub struct Density {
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
    density: f64,
    out: f64,
    iir_amount: f64,
    output: f64,
    wet: f64,
    dry: f64,
}

impl Density {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.2,
            b: 0.0,
            c: 1.0,
            d: 1.0,
            iir_sample_al: 0.0,
            iir_sample_bl: 0.0,
            iir_sample_ar: 0.0,
            iir_sample_br: 0.0,
            fp_flip: true,
            density: 0.0,
            out: 0.0,
            iir_amount: 0.0,
            output: 1.0,
            wet: 1.0,
            dry: 0.0,
        }
    }
}

/// The sine saturator's full pass.
#[inline(always)]
fn pass(x: f64) -> f64 {
    let mut bridgerectifier = x.abs() * 1.57079633;
    if bridgerectifier > 1.57079633 {
        bridgerectifier = 1.57079633;
    }
    bridgerectifier = libm::sin(bridgerectifier);
    if x > 0.0 { bridgerectifier } else { -bridgerectifier }
}

/// The last pass, blended by `out`: the sine above 0 density, `1 - cos` below.
#[inline(always)]
fn blend(x: f64, density: f64, out: f64) -> f64 {
    let mut bridgerectifier = x.abs() * 1.57079633;
    if bridgerectifier > 1.57079633 {
        bridgerectifier = 1.57079633;
    }
    bridgerectifier = if density > 0.0 { libm::sin(bridgerectifier) } else { 1.0 - libm::cos(bridgerectifier) };
    if x > 0.0 { (x * (1.0 - out)) + (bridgerectifier * out) } else { (x * (1.0 - out)) - (bridgerectifier * out) }
}

impl Effect for Density {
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
        let density = (f64::from(self.a) * 5.0) - 1.0;
        self.iir_amount = libm::pow(f64::from(self.b), 3.0) / overallscale;
        self.output = f64::from(self.c);
        self.wet = f64::from(self.d);
        self.dry = 1.0 - self.wet;
        let mut out = density.abs();
        self.density = density * density.abs();
        // The plugin takes the whole part off in its loop; it is the same for every sample.
        while out > 1.0 {
            out -= 1.0;
        }
        self.out = out;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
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

        let mut count = self.density;
        while count > 1.0 {
            input_l = pass(input_l);
            input_r = pass(input_r);
            count -= 1.0;
        }

        input_l = blend(input_l, self.density, self.out);
        input_r = blend(input_r, self.density, self.out);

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
    fn at_its_defaults_it_is_the_sound_and_at_half_density_half_a_sine() {
        let mut density = Density::new(44_100.0);
        density.begin();
        for x in [0.5f32, -0.25, 0.9] {
            assert_eq!(density.sample(x, x), [x, x]);
        }
        // At A = 0.3, density 0.5: no whole passes, and half of the sine blended in.
        let mut density = Density::new(44_100.0);
        density.set(0, 0.3);
        density.begin();
        let a = f64::from(0.3f32) * 5.0 - 1.0;
        for x in [0.5f32, -0.25] {
            let x64 = f64::from(x);
            let expected = x64 * (1.0 - a) + x64.signum() * libm::sin(x64.abs() * 1.57079633) * a;
            assert_eq!(density.sample(x, x)[0], expected as f32);
        }
    }
}

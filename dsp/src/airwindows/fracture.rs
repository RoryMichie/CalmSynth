//! Fracture, Airwindows' wavefolder, ported from Surge's copy (libs/airwindows/src/Fracture.h,
//! Fracture.cpp, FractureProc.cpp; MIT, Chris Johnson).
//!
//! The sound, raised by the drive, goes through a sine whose argument is held at a limit of one
//! to four half-turns: past the first quarter-turn the sine folds the peaks back down, and with
//! more half-turns it folds them through zero and back again, more times the harder it is driven.
//!
//! ```text
//! density = (4 A) |4 A|                     the drive, squared: 1 at A = 0.25
//! fracture = (2.999 B + 1) pi               B as Surge hands it a choice: 0.005 + 0.99 k / 3
//! y = sign(x) sin(min(|x density| fracture, fracture)) C
//! y = dry (1 - D) + y D
//! ```
//!
//! Drive is a plain level from 0 to 1 (the plugin shows `4 A` in dB, up to 12 dB). Fracture is a
//! choice of one to four half-turns. Output is a plain level from 0 to 1 (the plugin shows it
//! in dB, minus infinity at 0).
//!
//! Tested here (at its defaults a quiet sample is the sine of its own size times pi; a full one
//! folds back to 0) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "fracture",
    name: "Fracture",
    title: "Fracture",
    category: "airwindows/saturation",
    order: 330,
    about: "Airwindows' Fracture, ported directly from Surge XT. It's a wavefolder: a sine curve that folds the loudest parts of a sound back over themselves, from one to four times. The result is a bright, metallic, buzzy distortion that changes as the sound gets louder or quieter.",
    parameters: &[
        Parameter::plain(
            "drive",
            0.25,
            "How hard the sound is driven into the folds, from 0 (silent) through 0.25 (unity gain) to 1 (a gain of 16). The plugin shows it in dB.",
        ),
        Parameter::choice(
            "fracture",
            0,
            &["1x", "2x", "3x", "4x"],
            "How many times the sine can fold the sound back: one to four half-turns.",
        ),
        Parameter::plain(
            "output",
            1.0,
            "The output level, from 0 (silent) to 1 (unity gain). The plugin shows it in dB.",
        ),
        Parameter::plain(
            "mix",
            1.0,
            "How much of the folded sound is in the output, from 0 (only the dry sound) to 1.",
        ),
    ],
    flush_denormals: false,
    make: |_| Box::new(Fracture::new()),
    memory: |_| size_of::<Fracture>(),
};

/// The plugin's state: its parameters alone.
pub struct Fracture {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    // What `begin` works out for the loop.
    density: f64,
    fracture: f64,
    output: f64,
    wet: f64,
    dry: f64,
}

impl Fracture {
    pub fn new() -> Self {
        Self { a: 0.25, b: 0.0, c: 1.0, d: 1.0, density: 1.0, fracture: 0.0, output: 1.0, wet: 1.0, dry: 0.0 }
    }

    #[inline(always)]
    fn fold(&self, dry: f64) -> f64 {
        let x = dry * self.density;
        let mut bridgerectifier = x.abs() * self.fracture;
        if bridgerectifier > self.fracture {
            bridgerectifier = self.fracture;
        }
        bridgerectifier = libm::sin(bridgerectifier);
        let mut y = if x > 0.0 { bridgerectifier } else { -bridgerectifier };
        y *= self.output;
        (dry * self.dry) + (y * self.wet)
    }
}

impl Default for Fracture {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for Fracture {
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
        let density = f64::from(self.a) * 4.0;
        self.fracture = ((f64::from(self.b) * 2.999) + 1.0) * 3.14159265358979;
        self.output = f64::from(self.c);
        self.wet = f64::from(self.d);
        self.dry = 1.0 - self.wet;
        self.density = density * density.abs();
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        [self.fold(f64::from(left)) as f32, self.fold(f64::from(right)) as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d) = (self.a, self.b, self.c, self.d);
        *self = Self::new();
        (self.a, self.b, self.c, self.d) = (a, b, c, d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_it_is_a_sine_of_pi_times_and_full_it_folds_to_nothing() {
        let mut fracture = Fracture::new();
        fracture.begin();
        let pi = 3.14159265358979;
        for x in [0.01f32, -0.1, 0.3] {
            let expected = libm::sin(f64::from(x).abs() * pi) * f64::from(x).signum();
            assert_eq!(fracture.sample(x, x)[0], expected as f32);
        }
        // At 1, the sine has gone a half-turn: back to 0.
        assert!(fracture.sample(1.0, 1.0)[0].abs() < 1e-6);
    }
}

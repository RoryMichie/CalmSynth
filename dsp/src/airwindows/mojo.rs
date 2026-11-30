//! Mojo, Airwindows' soft saturator that flattens out loud peaks very gently and, pushed, folds
//! them back, ported from Surge's copy (libs/airwindows/src/Mojo.h, Mojo.cpp, MojoProc.cpp; MIT,
//! Chris Johnson).
//!
//! ```text
//! gain = 10^((24 A - 12) / 20)                     the input gain, -12 to 12 dB
//! x = x gain
//! mojo = |x|^(1/4)
//! y = sin(x mojo pi / 2) / mojo * 0.987654321      where mojo > 0
//! ```
//!
//! A sine whose argument grows faster than the sample: near nothing at low levels, rounding loud
//! samples down, and past about 0.7 folding them back.
//!
//! Its one parameter is in dB, as the plugin shows it: `A = (dB + 12) / 24`.
//!
//! Tested here (its curve at known points) and with every Airwindows kind in
//! testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter, Unit};

pub const INFO: Info = Info {
    key: "mojo",
    name: "Mojo",
    title: "Mojo",
    category: "airwindows/saturation",
    order: 355,
    about: "Airwindows' Mojo, ported directly from Surge XT. It's a saturator that leaves quiet sound almost unchanged and rounds off loud peaks very softly. When driven harder, it folds the peaks back over for a brighter grit. It thickens a sound without the harshness of a clipper.",
    parameters: &[Parameter {
        name: "input gain",
        rest: 0.5,
        unit: Unit::Natural {
            unit: "dB",
            lowest: -12.0,
            highest: 12.0,
            to_plain: |db| (db + 12.0) / 24.0,
            from_plain: |a| a * 24.0 - 12.0,
        },
        about: "How hard the sound is driven into the curve, in dB, from -12 to 12.",
    }],
    flush_denormals: false,
    make: |_| Box::new(Mojo::new()),
    memory: |_| size_of::<Mojo>(),
};

pub struct Mojo {
    a: f32,
    gain: f64,
}

impl Mojo {
    pub fn new() -> Self {
        Self { a: 0.5, gain: 1.0 }
    }
}

impl Default for Mojo {
    fn default() -> Self {
        Self::new()
    }
}

/// One channel through the curve.
#[inline(always)]
fn curve(x: f64) -> f64 {
    let mojo = libm::pow(x.abs(), 0.25);
    if mojo > 0.0 { (libm::sin(x * mojo * std::f64::consts::PI * 0.5) / mojo) * 0.987654321 } else { x }
}

impl Effect for Mojo {
    fn set(&mut self, index: usize, value: f32) {
        if index == 0 {
            self.a = value;
        }
    }

    fn begin(&mut self) {
        self.gain = libm::pow(10.0, ((f64::from(self.a) * 24.0) - 12.0) / 20.0);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut l = f64::from(left);
        let mut r = f64::from(right);
        if self.gain != 1.0 {
            l *= self.gain;
            r *= self.gain;
        }
        [curve(l) as f32, curve(r) as f32]
    }

    fn clear(&mut self) {
        let a = self.a;
        *self = Self::new();
        self.a = a;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_is_the_plugins_at_known_points() {
        let mut mojo = Mojo::new();
        mojo.begin();
        // At 0 dB: sin(x^(5/4) pi / 2) / x^(1/4) * 0.987654321.
        for x in [0.1f32, 0.5, 1.0] {
            let expected = libm::sin(libm::pow(f64::from(x), 1.25) * std::f64::consts::PI / 2.0)
                / libm::pow(f64::from(x), 0.25)
                * 0.987654321;
            assert_eq!(mojo.sample(x, -x), [expected as f32, -expected as f32]);
        }
        // At 1, the peak of the sine: 0.987654321. And silence stays silence.
        assert_eq!(mojo.sample(1.0, 0.0), [0.987654321, 0.0]);
        // At +12 dB the sound is four times hotter: a half becomes about 2, folded back.
        mojo.set(0, 1.0);
        mojo.begin();
        let x = 0.5 * libm::pow(10.0, 12.0 / 20.0);
        let folded = libm::sin(libm::pow(x, 1.25) * std::f64::consts::PI / 2.0) / libm::pow(x, 0.25) * 0.987654321;
        assert_eq!(mojo.sample(0.5, 0.5)[0], folded as f32);
        assert!(folded < 0.5);
    }
}

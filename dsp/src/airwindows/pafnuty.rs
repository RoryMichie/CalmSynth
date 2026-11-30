//! Pafnuty, Airwindows' Chebyshev harmonic shaper, ported from Surge's copy
//! (libs/airwindows/src/Pafnuty.h, Pafnuty.cpp, PafnutyProc.cpp; MIT, Chris Johnson).
//!
//! The Chebyshev polynomial `T_n`, fed a full-scale sine, gives back the sine's nth harmonic
//! alone: `T_n(cos theta) = cos(n theta)`. Pafnuty (after Pafnuty Chebyshev) adds a weighted sum
//! of `T_2` to `T_11` of each sample to the sample itself, so that each parameter adds or, below
//! its centre, subtracts one harmonic: exactly so for a sine at full scale, more gently and
//! spread among lower ones for quieter sound.
//!
//! ```text
//! weight_n = s_n ((2 p_n - 1) k_n) |(2 p_n - 1) k_n|     signed square law, 0 at p_n = 0.5
//!     k = 1, 0.6, 0.6, 0.45, 0.45, 0.38, 0.38, 0.35, 0.35, 0.32 for the 2nd to 11th
//!     s = +, -, -, +, +, -, -, +, +, -
//! amount = (2 mix - 1) |2 mix - 1|
//! y = x + amount sum_n weight_n T_n(x)       each T_n skipped where its weight is 0
//! ```
//!
//! Mix is not a dry and wet blend but how much of the sum is added, from -1 (subtracted) through
//! 0 at its centre to 1 (added), as the plugin's display shows it, -100% to 100%. Every
//! parameter stays as the plugin takes it, 0 to 1.
//!
//! The plugin also has a twelfth and thirteenth harmonic, which Surge's copy leaves out of its
//! parameters (their weights, at 0.5, are 0 and so never added): as here. Silence is replaced
//! by the random state times 1.18e-17 before the polynomials, and the usual floating-point
//! dither ends the loop, as in the plugin.
//!
//! Tested here (at its centre it is the sound itself; one harmonic at full scale) and with every
//! Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "pafnuty",
    name: "Pafnuty",
    title: "Pafnuty",
    category: "airwindows/filter",
    order: 428,
    about: "Airwindows' Pafnuty, ported directly from Surge XT. It's a harmonic shaper built from Chebyshev polynomials, each of which turns a full-scale sine into one pure harmonic. Each control adds its harmonic, from the second to the eleventh, when set above its centre, and removes it when set below. Use it to tailor the overtones of a sound, or of a distortion placed before it.",
    parameters: &[
        Parameter::plain("second", 0.5, HARMONIC),
        Parameter::plain("third", 0.5, HARMONIC),
        Parameter::plain("fourth", 0.5, HARMONIC),
        Parameter::plain("fifth", 0.5, HARMONIC),
        Parameter::plain("sixth", 0.5, HARMONIC),
        Parameter::plain("seventh", 0.5, HARMONIC),
        Parameter::plain("eighth", 0.5, HARMONIC),
        Parameter::plain("ninth", 0.5, HARMONIC),
        Parameter::plain("tenth", 0.5, HARMONIC),
        Parameter::plain("eleventh", 0.5, HARMONIC),
        Parameter::plain(
            "mix",
            1.0,
            "How much of the harmonics is added. At 0 they are all removed instead, at 0.5 nothing changes, and at 1 they are all added. The effect grows with the square of the distance from the centre.",
        ),
    ],
    flush_denormals: false,
    make: |_| Box::new(Pafnuty::new()),
    memory: |_| size_of::<Pafnuty>(),
};

const HARMONIC: &str = "How much of this harmonic is added or removed. 0.5 is none, 1 adds the most, and 0 removes the most. The effect grows with the square of the distance from the centre, and higher harmonics are scaled down.";

/// The plugin's state, in its names: its parameters A to J and M, K and L being 0.5.
pub struct Pafnuty {
    /// A to J, then M.
    p: [f32; 11],
    fpd_l: u32,
    fpd_r: u32,
    /// What `begin` works out: the weights of the 2nd to 13th harmonics, and the amount.
    weights: [f64; 12],
    amount: f64,
}

impl Pafnuty {
    pub fn new() -> Self {
        let (fpd_l, fpd_r) = common::seeds();
        let mut p = [0.5; 11];
        p[10] = 1.0;
        Self { p, fpd_l, fpd_r, weights: [0.0; 12], amount: 0.0 }
    }
}

impl Default for Pafnuty {
    fn default() -> Self {
        Self::new()
    }
}

/// One channel's sum of the weighted polynomials, as the plugin works it out.
#[inline(always)]
fn effxct(x: f64, w: &[f64; 12]) -> f64 {
    let mut effxct = 0.0;
    let in_p2 = x * x;
    let in_p3 = in_p2 * x;
    let in_p4 = in_p3 * x;
    let in_p5 = in_p4 * x;
    let in_p6 = in_p5 * x;
    let in_p7 = in_p6 * x;
    let in_p8 = in_p7 * x;
    let in_p9 = in_p8 * x;
    let in_p10 = in_p9 * x;
    let in_p11 = in_p10 * x;
    let in_p12 = in_p11 * x;
    let in_p13 = in_p12 * x;
    if w[0] != 0.0 {
        let chebyshev = 2.0 * in_p2;
        effxct += chebyshev * w[0];
    }
    if w[1] != 0.0 {
        let chebyshev = (4.0 * in_p3) - (3.0 * x);
        effxct += chebyshev * w[1];
    }
    if w[2] != 0.0 {
        let chebyshev = (8.0 * in_p4) - (8.0 * in_p2);
        effxct += chebyshev * w[2];
    }
    if w[3] != 0.0 {
        let chebyshev = (16.0 * in_p5) - (20.0 * in_p3) + (5.0 * x);
        effxct += chebyshev * w[3];
    }
    if w[4] != 0.0 {
        let chebyshev = (32.0 * in_p6) - (48.0 * in_p4) + (18.0 * in_p2);
        effxct += chebyshev * w[4];
    }
    if w[5] != 0.0 {
        let chebyshev = (64.0 * in_p7) - (112.0 * in_p5) + (56.0 * in_p3) - (7.0 * x);
        effxct += chebyshev * w[5];
    }
    if w[6] != 0.0 {
        let chebyshev = (128.0 * in_p8) - (256.0 * in_p6) + (160.0 * in_p4) - (32.0 * in_p2);
        effxct += chebyshev * w[6];
    }
    if w[7] != 0.0 {
        let chebyshev = (256.0 * in_p9) - (576.0 * in_p7) + (432.0 * in_p5) - (120.0 * in_p3) + (9.0 * x);
        effxct += chebyshev * w[7];
    }
    if w[8] != 0.0 {
        let chebyshev = (512.0 * in_p10) - (1280.0 * in_p8) + (1120.0 * in_p6) - (400.0 * in_p4) + (50.0 * in_p2);
        effxct += chebyshev * w[8];
    }
    if w[9] != 0.0 {
        let chebyshev =
            (1024.0 * in_p11) - (2816.0 * in_p9) + (2816.0 * in_p7) - (1232.0 * in_p5) + (220.0 * in_p3) - (11.0 * x);
        effxct += chebyshev * w[9];
    }
    if w[10] != 0.0 {
        let chebyshev = (2048.0 * in_p12) - (6144.0 * in_p10) + (6912.0 * in_p8) - (3584.0 * in_p6) + (840.0 * in_p4)
            - (72.0 * in_p2);
        effxct += chebyshev * w[10];
    }
    if w[11] != 0.0 {
        let chebyshev = (4096.0 * in_p13) - (13312.0 * in_p11) + (16640.0 * in_p9) - (9984.0 * in_p7)
            + (2912.0 * in_p5)
            - (364.0 * in_p3)
            + (13.0 * x);
        effxct += chebyshev * w[11];
    }
    effxct
}

impl Effect for Pafnuty {
    fn set(&mut self, index: usize, value: f32) {
        if let Some(p) = self.p.get_mut(index) {
            *p = value;
        }
    }

    fn begin(&mut self) {
        // Each harmonic's scale and sign, the 12th and 13th's parameters (K and L) at 0.5.
        const SCALES: [f64; 12] = [1.0, -0.60, -0.60, 0.45, 0.45, -0.38, -0.38, 0.35, 0.35, -0.32, -0.32, 0.30];
        for (n, weight) in self.weights.iter_mut().enumerate() {
            let p = if n < 10 { f64::from(self.p[n]) } else { 0.5 };
            let scale = SCALES[n];
            // `-(((B * 2.0) - 1.0) * 0.60)` for the subtracted ones.
            let w = if scale < 0.0 { -(((p * 2.0) - 1.0) * -scale) } else { ((p * 2.0) - 1.0) * scale };
            *weight = w * w.abs();
        }
        let amount = (f64::from(self.p[10]) * 2.0) - 1.0;
        self.amount = amount * amount.abs();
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
        input_l += effxct(input_l, &self.weights) * self.amount;
        input_r += effxct(input_r, &self.weights) * self.amount;
        input_l = common::stepped_dither(input_l, &mut self.fpd_l);
        input_r = common::stepped_dither(input_r, &mut self.fpd_r);
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let p = self.p;
        *self = Self::new();
        self.p = p;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_its_centre_it_is_the_sound_itself() {
        let mut pafnuty = Pafnuty::new();
        pafnuty.begin();
        for x in [0.1f32, -0.5, 0.9] {
            let [l, r] = pafnuty.sample(x, -x);
            // Only the dither, far below the sample.
            assert!((l - x).abs() < 1e-6 && (r + x).abs() < 1e-6);
        }
    }

    #[test]
    fn the_second_at_full_turns_a_sine_into_its_octave() {
        // y = x + 2 x^2 = x + 1 + cos(2 theta) for x = cos(theta).
        let mut pafnuty = Pafnuty::new();
        pafnuty.set(0, 1.0);
        pafnuty.begin();
        for theta in [0.0f64, 0.4, 1.3, 2.9] {
            let x = libm::cos(theta) as f32;
            let expected = f64::from(x) + 2.0 * f64::from(x) * f64::from(x);
            assert!((f64::from(pafnuty.sample(x, x)[0]) - expected).abs() < 1e-6);
        }
        // At 0 the second is taken away instead: x - 2 x^2.
        pafnuty.set(0, 0.0);
        pafnuty.begin();
        let y = pafnuty.sample(0.5, 0.5)[0];
        assert!((y - (0.5 - 2.0 * 0.25)).abs() < 1e-6, "{y}");
    }
}

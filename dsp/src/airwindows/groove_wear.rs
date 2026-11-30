//! Groove Wear, Airwindows' softening of the highs as a worn record groove has, ported from
//! Surge's copy (libs/airwindows/src/GrooveWear.h, GrooveWear.cpp, GrooveWearProc.cpp; MIT,
//! Chris Johnson). Crunchy Groove Wear (crunchy_groove_wear.rs) is the same plugin with one
//! line changed, and is run by the same struct here.
//!
//! It averages the slew, the change from one sample to the next, over up to 20 samples, and
//! takes from the sound what the average smooths away: a low pass that bites hardest on the
//! steepest edges. Four such stages are added in turn as the mix is turned up.
//!
//! ```text
//! n = 19 A^2 + 1                         the length of the average, its last part a fraction
//! f[i] = 1 / n for the first floor(n) taps, the remainder / n for the next
//! for each stage with wet > 0, of four:
//!     slews[0] = x - previous x; previous x = x
//!     x -= slews[0] - sum(slews[i] f[i])
//!     x = x wet + (stage's input) (1 - wet)
//! mix 4 B: the first stage's wet from 0 to 1, then the second's, the third's and the fourth's
//! ```
//!
//! Groove Wear halves each stage's wet, so that every stage engaged is half the dry sound, which
//! darkens it; Crunchy Groove Wear does not, so that engaged stages take on an edge.
//!
//! Both parameters are from 0 to 1, as the plugin's percent. The plugin has no dither.
//!
//! Tested here (a low tone passes and a high one is softened, but by Crunchy Groove Wear, and at mix 0 it is the sound) and
//! with every Airwindows kind in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

/// The taps of the plugin's arrays, of which it uses 20.
const TAPS: usize = 21;

pub const INFO: Info = Info {
    key: "groove wear",
    name: "Groove Wear",
    title: "Groove Wear",
    category: "airwindows/lo-fi",
    order: 190,
    about: "Airwindows' Groove Wear, ported directly from Surge XT. It gives the dulled highs of a worn record groove. It softens the sharpest edges of the wave the most and leaves the body of the sound unchanged. It is darker and gentler than Crunchy Groove Wear.",
    parameters: &[
        Parameter::plain(
            "amount",
            0.064,
            "How worn the groove is, which is how much the highs are softened, from 0 to 1.",
        ),
        Parameter::plain(
            "mix",
            1.0,
            "How many of the four stages of wear are in the output, from 0 (only the dry sound) to 1 (all four). The stages are added one after another.",
        ),
    ],
    flush_denormals: false,
    make: |_| Box::new(GrooveWear::new(false)),
    memory: |_| size_of::<GrooveWear>(),
};

/// The plugin's state, in its names: the four stages' slews in each channel, and their last
/// samples.
pub struct GrooveWear {
    /// Crunchy Groove Wear: each stage's wet not halved.
    crunchy: bool,
    a: f32,
    b: f32,
    /// aMidL, bMidL, cMidL, dMidL; and the right's.
    mid_l: [[f64; TAPS]; 4],
    mid_r: [[f64; TAPS]; 4],
    /// aMidPrevL...; and the right's.
    mid_prev_l: [f64; 4],
    mid_prev_r: [f64; 4],
    f_mid: [f64; TAPS],
    // What `begin` works out for the loop: each stage's wet and dry.
    wet: [f64; 4],
    dry: [f64; 4],
}

impl GrooveWear {
    /// Groove Wear, or with `crunchy` Crunchy Groove Wear.
    pub fn new(crunchy: bool) -> Self {
        Self {
            crunchy,
            a: 0.064,
            b: 1.0,
            mid_l: [[0.0; TAPS]; 4],
            mid_r: [[0.0; TAPS]; 4],
            mid_prev_l: [0.0; 4],
            mid_prev_r: [0.0; 4],
            f_mid: [0.0; TAPS],
            wet: [0.0; 4],
            dry: [0.0; 4],
        }
    }
}

/// One stage in one channel: the average of the slews taken from the sound, and the stage's mix.
#[inline(always)]
fn stage(slews: &mut [f64; TAPS], prev: &mut f64, f: &[f64; TAPS], x: f64, wet: f64, dry: f64) -> f64 {
    let dry_sample = x;
    for i in (1..20).rev() {
        slews[i] = slews[i - 1];
    }
    let mut accumulator = x - *prev;
    slews[0] = accumulator;
    accumulator *= f[0];
    for i in 1..20 {
        accumulator += slews[i] * f[i];
    }
    let correction = (x - *prev) - accumulator;
    *prev = x;
    let mut x = x;
    x -= correction;
    (x * wet) + (dry_sample * dry)
}

impl Effect for GrooveWear {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let mut overallscale = (libm::pow(f64::from(self.a), 2.0) * 19.0) + 1.0;
        let mut gain = overallscale;
        for slot in self.f_mid.iter_mut().take(20) {
            if gain > 1.0 {
                *slot = 1.0;
                gain -= 1.0;
            } else {
                *slot = gain;
                gain = 0.0;
            }
        }
        if overallscale < 1.0 {
            overallscale = 1.0;
        }
        for slot in self.f_mid.iter_mut().take(20) {
            *slot /= overallscale;
        }

        let mut a_wet = 1.0;
        let mut b_wet = 1.0;
        let mut c_wet = 1.0;
        let mut d_wet = f64::from(self.b) * 4.0;
        if d_wet < 1.0 {
            a_wet = d_wet;
            b_wet = 0.0;
            c_wet = 0.0;
            d_wet = 0.0;
        } else if d_wet < 2.0 {
            b_wet = d_wet - 1.0;
            c_wet = 0.0;
            d_wet = 0.0;
        } else if d_wet < 3.0 {
            c_wet = d_wet - 2.0;
            d_wet = 0.0;
        } else {
            d_wet -= 3.0;
        }
        self.wet = [a_wet, b_wet, c_wet, d_wet];
        if !self.crunchy {
            for wet in &mut self.wet {
                *wet *= 0.5;
            }
        }
        self.dry = self.wet.map(|wet| 1.0 - wet);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        for s in 0..4 {
            let (wet, dry) = (self.wet[s], self.dry[s]);
            if wet > 0.0 {
                input_l = stage(&mut self.mid_l[s], &mut self.mid_prev_l[s], &self.f_mid, input_l, wet, dry);
                input_r = stage(&mut self.mid_r[s], &mut self.mid_prev_r[s], &self.f_mid, input_r, wet, dry);
            }
        }
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b) = (self.a, self.b);
        *self = Self::new(self.crunchy);
        (self.a, self.b) = (a, b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The level of a sine at `step` radians a sample after the effect, over its last half.
    pub(crate) fn level(effect: &mut GrooveWear, step: f32) -> f64 {
        let n = 9600;
        let mut sum = 0.0f64;
        for t in 0..n {
            if t % 4 == 0 {
                effect.begin();
            }
            let out = effect.sample(0.5 * libm::sinf(t as f32 * step), 0.0);
            if t >= n / 2 {
                sum += f64::from(out[0]).powi(2);
            }
        }
        (sum / (n / 2) as f64).sqrt() / (0.5 / 2f64.sqrt())
    }

    #[test]
    fn a_low_tone_passes_and_a_high_one_is_softened_unless_crunchy() {
        for crunchy in [false, true] {
            let mut low = GrooveWear::new(crunchy);
            let mut high = GrooveWear::new(crunchy);
            for effect in [&mut low, &mut high] {
                effect.set(0, 1.0);
            }
            // 100 Hz and 10 kHz at 48 kHz, worn through all four stages with 20 taps.
            let low = level(&mut low, 2.0 * std::f32::consts::PI * 100.0 / 48_000.0);
            let high = level(&mut high, 2.0 * std::f32::consts::PI * 10_000.0 / 48_000.0);
            assert!((low - 1.0).abs() < 0.05, "{crunchy} {low}");
            // Groove Wear's halves of each stage cancel a high tone; Crunchy Groove Wear's whole
            // stages are more nearly a sample's delay there, its edge.
            if crunchy {
                assert!(high > 0.5, "{high}");
            } else {
                assert!(high < 0.5, "{high}");
            }
        }
    }

    #[test]
    fn at_mix_0_it_is_the_sound() {
        let mut effect = GrooveWear::new(false);
        effect.set(1, 0.0);
        effect.begin();
        for t in 0..1000 {
            let x = libm::sinf(t as f32 * 0.7) * 0.5;
            assert_eq!(effect.sample(x, -x), [x, -x]);
        }
    }
}

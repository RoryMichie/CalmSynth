//! NC-17, Airwindows' loudness maximiser and distortion (NCSeventeen), ported from Surge's copy
//! (libs/airwindows/src/NCSeventeen.h, NCSeventeen.cpp, NCSeventeenProc.cpp; MIT, Chris
//! Johnson).
//!
//! The sound, raised by the gain, is split into lows and highs by a one-pole low pass at a tenth
//! (two of them taking turns on even and odd samples), and each band goes through a sine
//! saturator with its own "ShortBuss", a level that rises while the band is clipping and falls
//! back slowly otherwise. The level turns the band down as it rises and adds a second harmonic in
//! proportion to it; the two bands are summed and go through the same again as a whole, and then
//! the output level and a hard clip at 0.95.
//!
//! ```text
//! each stage, x a band and lev its level:
//!     cheby = 2 min(x^2, 1) lev
//!     lev moves towards 0 by its scaleback
//!     d = sign(x) sin(min(|x|, pi/2))
//!     lev rises by (x - d) or falls by (x + d), held to the stage's maxfeed, times its buss
//!         where |x| is past d, held to -1..1
//!     x = d / (1 + |lev limiting|) + cheby
//! ```
//!
//! The rates are the plugin's at 44.1 kHz, scaled down with the sample rate. Louder is in dB, as
//! the plugin shows it, from 0 to 24: `A = dB / 24`. Output is a plain level from 0 to 1 (the
//! plugin shows it in dB, minus infinity at 0), heard only below 1.
//!
//! Tested here (a quiet sine comes through near its own shape; a loud one never passes 0.95)
//! and with every Airwindows kind in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter, Unit};

pub const INFO: Info = Info {
    key: "nc-17",
    name: "NC-Seventeen",
    title: "NC-17",
    category: "airwindows/saturation",
    order: 360,
    about: "Airwindows' NC-17, ported directly from Surge XT. It's a loudness maximiser and distortion. It saturates the lows and highs separately and then together. The harder each stage is driven, the more it holds back and the more second harmonic it adds. At high settings it makes a sound dense, loud and dirty. At low settings it adds a gentle warmth.",
    parameters: &[
        Parameter {
            name: "louder",
            rest: 0.0,
            unit: Unit::Natural {
                unit: "dB",
                lowest: 0.0,
                highest: 24.0,
                to_plain: |db| db / 24.0,
                from_plain: |a| a * 24.0,
            },
            about: "How hard the sound is driven into the saturation, in dB, from 0 to 24.",
        },
        Parameter::plain(
            "output",
            1.0,
            "The output level, from 0 (silent) to 1 (unity gain). The plugin shows it in dB.",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(NcSeventeen::new(rate)),
    memory: |_| size_of::<NcSeventeen>(),
};

/// The plugin's state, in its names.
pub struct NcSeventeen {
    sample_rate: f64,
    a: f32,
    b: f32,
    iir_sample_al: f64,
    iir_sample_bl: f64,
    basslev_l: f64,
    treblev_l: f64,
    cheblev_l: f64,
    iir_sample_ar: f64,
    iir_sample_br: f64,
    basslev_r: f64,
    treblev_r: f64,
    cheblev_r: f64,
    flip: bool,
    // What `begin` works out for the loop.
    iir_scaleback: f64,
    bass_scaleback: f64,
    treble_scaleback: f64,
    add_bass_buss: f64,
    add_treb_buss: f64,
    add_short_buss: f64,
    gain: f64,
    outlevel: f64,
}

impl NcSeventeen {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.0,
            b: 1.0,
            iir_sample_al: 0.0,
            iir_sample_bl: 0.0,
            basslev_l: 0.0,
            treblev_l: 0.0,
            cheblev_l: 0.0,
            iir_sample_ar: 0.0,
            iir_sample_br: 0.0,
            basslev_r: 0.0,
            treblev_r: 0.0,
            cheblev_r: 0.0,
            flip: false,
            iir_scaleback: 0.0,
            bass_scaleback: 0.0,
            treble_scaleback: 0.0,
            add_bass_buss: 0.0,
            add_treb_buss: 0.0,
            add_short_buss: 0.0,
            gain: 1.0,
            outlevel: 1.0,
        }
    }
}

/// One stage, `x` through the saturator with its level `lev`.
#[inline(always)]
fn stage(x: f64, lev: &mut f64, scaleback: f64, add_buss: f64, maxfeed: f64, limiting: f64) -> f64 {
    let mut in_p2 = x * x;
    if in_p2 > 1.0 {
        in_p2 = 1.0;
    }
    if in_p2 < -1.0 {
        in_p2 = -1.0;
    }
    let mut chebyshev = 2.0 * in_p2;
    chebyshev *= *lev;
    if *lev > 0.0 {
        *lev -= scaleback;
    }
    if *lev < 0.0 {
        *lev += scaleback;
    }
    let mut bridgerectifier = x.abs();
    if bridgerectifier > 1.57079633 {
        bridgerectifier = 1.57079633;
    }
    bridgerectifier = libm::sin(bridgerectifier);
    let dist = if x > 0.0 { bridgerectifier } else { -bridgerectifier };
    let mut minus = x - dist;
    let mut plus = x + dist;
    if minus > maxfeed {
        minus = maxfeed;
    }
    if plus > maxfeed {
        plus = maxfeed;
    }
    if plus < -maxfeed {
        plus = -maxfeed;
    }
    if minus < -maxfeed {
        minus = -maxfeed;
    }
    if x > dist {
        *lev += minus * add_buss;
    }
    if x < -dist {
        *lev -= plus * add_buss;
    }
    if *lev > 1.0 {
        *lev = 1.0;
    }
    if *lev < -1.0 {
        *lev = -1.0;
    }
    // The same sine again, as the plugin works it out a second time.
    let mut x = dist;
    x /= 1.0 + (*lev * limiting).abs();
    x += chebyshev;
    x
}

impl Effect for NcSeventeen {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let overallscale = super::common::overallscale(self.sample_rate);
        self.iir_scaleback = 0.0004716 / overallscale;
        self.bass_scaleback = 0.0002364 / overallscale;
        self.treble_scaleback = 0.0005484 / overallscale;
        self.add_bass_buss = 0.000243 / overallscale;
        self.add_treb_buss = 0.000407 / overallscale;
        self.add_short_buss = 0.000326 / overallscale;
        self.gain = libm::pow(10.0, (f64::from(self.a) * 24.0) / 20.0);
        self.outlevel = f64::from(self.b);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        const LIMITING_BASS: f64 = 0.39;
        const LIMITING_TREB: f64 = 0.6;
        const LIMITING: f64 = 0.36;
        const MAXFEED_BASS: f64 = 0.972;
        const MAXFEED_TREB: f64 = 0.972;
        const MAXFEED: f64 = 0.975;
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        input_l *= self.gain;
        input_r *= self.gain;

        let (low_l, low_r);
        if self.flip {
            self.iir_sample_al = (self.iir_sample_al * 0.9) + (input_l * 0.1);
            low_l = self.iir_sample_al;
            self.iir_sample_ar = (self.iir_sample_ar * 0.9) + (input_r * 0.1);
            low_r = self.iir_sample_ar;
        } else {
            self.iir_sample_bl = (self.iir_sample_bl * 0.9) + (input_l * 0.1);
            low_l = self.iir_sample_bl;
            self.iir_sample_br = (self.iir_sample_br * 0.9) + (input_r * 0.1);
            low_r = self.iir_sample_br;
        }
        let high_l = input_l - low_l;
        let high_r = input_r - low_r;
        self.flip = !self.flip;

        let (bs, ts, bb, tb) = (self.bass_scaleback, self.treble_scaleback, self.add_bass_buss, self.add_treb_buss);
        let low_l = stage(low_l, &mut self.basslev_l, bs, bb, MAXFEED_BASS, LIMITING_BASS);
        let low_r = stage(low_r, &mut self.basslev_r, bs, bb, MAXFEED_BASS, LIMITING_BASS);
        let high_l = stage(high_l, &mut self.treblev_l, ts, tb, MAXFEED_TREB, LIMITING_TREB);
        let high_r = stage(high_r, &mut self.treblev_r, ts, tb, MAXFEED_TREB, LIMITING_TREB);

        input_l = low_l + high_l;
        input_r = low_r + high_r;
        input_l = stage(input_l, &mut self.cheblev_l, self.iir_scaleback, self.add_short_buss, MAXFEED, LIMITING);
        input_r = stage(input_r, &mut self.cheblev_r, self.iir_scaleback, self.add_short_buss, MAXFEED, LIMITING);

        if self.outlevel < 1.0 {
            input_l *= self.outlevel;
            input_r *= self.outlevel;
        }
        input_l = input_l.clamp(-0.95, 0.95);
        input_r = input_r.clamp(-0.95, 0.95);
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b) = (self.a, self.b);
        *self = Self::new(self.sample_rate);
        (self.a, self.b) = (a, b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut NcSeventeen, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn a_quiet_sine_keeps_its_shape_and_a_loud_one_is_held_under_the_bar() {
        // Quiet, the sine saturators are near straight lines: sin(x) is x less x^3 / 6.
        let mut nc = NcSeventeen::new(44_100.0);
        let input = |t: usize| libm::sinf(t as f32 * 0.02) * 0.01;
        let out = run(&mut nc, input, 20_000);
        let (mut diff, mut level) = (0.0f64, 0.0f64);
        for (t, s) in out.iter().enumerate().skip(10_000) {
            diff += f64::from(s[0] - input(t)).powi(2);
            level += f64::from(input(t)).powi(2);
        }
        assert!(diff < level * 1e-4, "{diff} {level}");
        // At 24 dB louder, a full-scale sine is held to 0.95, and its level rises to meet it.
        let mut nc = NcSeventeen::new(44_100.0);
        nc.set(0, 1.0);
        let out = run(&mut nc, |t| libm::sinf(t as f32 * 0.02), 20_000);
        assert!(out.iter().all(|s| s[0].abs() <= 0.95));
        assert!(nc.cheblev_l != 0.0 && nc.basslev_l != 0.0);
    }
}

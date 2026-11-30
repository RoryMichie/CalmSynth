//! MackEQ, Airwindows' Mackity with a three-band tone stack between its stages, ported from
//! Surge's copy (libs/airwindows/src/MackEQ.h, MackEQ.cpp, MackEQProc.cpp; MIT, Chris Johnson).
//!
//! It runs Mackity's input stage (mackity.rs: DC block, trim, low pass, the fifth-power drive, low
//! pass, a second DC block), then splits the sound by one-pole filters into bass, mid and high:
//! the bass and the high each driven by their own gain into the same curve and filtered once more,
//! the mid left clean. The three are summed and driven once more between two low passes.
//!
//! ```text
//! x = Mackity's input stage (x), the trim (10 A)^2
//! bass = one-pole (0.159 / overallscale) of x; mid = x - bass
//! bass = one-pole (curve(bass 4 C^2))
//! high = mid - one-pole (0.236 / overallscale) of mid; mid = that one-pole
//! high = curve((high less one more one-pole of it) 4 B^2)
//! x = (bass sqrt(C) + mid + high sqrt(B)) 4
//! x = biquad low pass at 19160 Hz, Q 1.0762 (curve(biquad low pass at 19160 Hz, Q 0.6570 (x)))
//! x = x D, then mix E
//! curve(x) = clamp(x, -1, 1) - clamp(x, -1, 1)^5 0.1768
//! ```
//!
//! All five parameters are from 0 to 1, as the plugin's percent: the trim's gain is `(10 A)^2`
//! (0.1 is unity), the hi and lo set each band's drive (`4 B^2`) and its level (`sqrt B`), the gain
//! is a plain gain, and the mix is the share of the effect. The plugin has no dither in the path
//! Surge uses.
//!
//! Tested here (fully dry it is the sound, and the hi and lo turn their bands up and down) and
//! with every Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::mackity::{biquad, drive, high_pass, lowpass};
use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "mackeq",
    name: "MackEQ",
    title: "MackEQ",
    category: "airwindows/filter",
    order: 425,
    about: "Airwindows' MackEQ, ported directly from Surge XT. It's the drive of a Mackie mixer's channel with a simple treble and bass control inside it. Each band is driven into its own warm saturation as you turn it up. It's a tone control with grit, for shaping and thickening a sound.",
    parameters: &[
        Parameter::plain(
            "trim",
            0.1,
            "How hard the channel is driven, from 0 to 1. The gain is (10 times this value) squared, so 0.1 is unity gain.",
        ),
        Parameter::plain(
            "hi",
            0.5,
            "The treble, from 0 to 1. Lower values cut it and higher values drive it. It is flat near 0.5.",
        ),
        Parameter::plain(
            "lo",
            0.5,
            "The bass, from 0 to 1. Lower values cut it and higher values drive it. It is flat near 0.5.",
        ),
        Parameter::plain("gain", 1.0, "The output level, as a gain from 0 to 1."),
        Parameter::plain("mix", 1.0, "How much of the effect is in the output, from 0 (only the dry sound) to 1."),
    ],
    flush_denormals: false,
    make: |rate| Box::new(MackEq::new(rate)),
    memory: |_| size_of::<MackEq>(),
};

/// The plugin's state, in its names.
pub struct MackEq {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    /// iirSampleAL to iirSampleFL; and the right's.
    iir_l: [f64; 6],
    iir_r: [f64; 6],
    biquad_a: [f64; 15],
    biquad_b: [f64; 15],
    biquad_c: [f64; 15],
    biquad_d: [f64; 15],
    // What `begin` works out for the loop.
    in_trim: f64,
    gain_high: f64,
    out_high: f64,
    gain_bass: f64,
    out_bass: f64,
    out_pad: f64,
    wet: f64,
    iir_amount_a: f64,
    iir_amount_b: f64,
    iir_bass_mid: f64,
    iir_mid_high: f64,
}

impl MackEq {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.1,
            b: 0.5,
            c: 0.5,
            d: 1.0,
            e: 1.0,
            iir_l: [0.0; 6],
            iir_r: [0.0; 6],
            biquad_a: [0.0; 15],
            biquad_b: [0.0; 15],
            biquad_c: [0.0; 15],
            biquad_d: [0.0; 15],
            in_trim: 1.0,
            gain_high: 1.0,
            out_high: 1.0,
            gain_bass: 1.0,
            out_bass: 1.0,
            out_pad: 1.0,
            wet: 1.0,
            iir_amount_a: 0.0,
            iir_amount_b: 0.0,
            iir_bass_mid: 0.0,
            iir_mid_high: 0.0,
        }
    }

    /// One channel, `at` 7 for the left's biquad history or 11 for the right's.
    #[inline(always)]
    fn channel(&mut self, x: f64, right: bool) -> f64 {
        let at = if right { 11 } else { 7 };
        let iir = if right { &mut self.iir_r } else { &mut self.iir_l };
        let dry = x;
        let mut x = high_pass(&mut iir[0], self.iir_amount_a, x);
        if self.in_trim != 1.0 {
            x *= self.in_trim;
        }
        x = biquad(&mut self.biquad_a, at, x);
        x = drive(x);
        x = biquad(&mut self.biquad_b, at, x);
        x = high_pass(&mut iir[1], self.iir_amount_b, x);

        let mut bass = one_pole(&mut iir[2], self.iir_bass_mid, x);
        let mut mid = x - bass;
        if self.gain_bass != 1.0 {
            bass *= self.gain_bass;
        }
        bass = drive(bass);
        bass = one_pole(&mut iir[3], self.iir_bass_mid, bass);

        let low_mid = one_pole(&mut iir[4], self.iir_mid_high, mid);
        let mut high = mid - low_mid;
        mid = low_mid;
        high -= one_pole(&mut iir[5], self.iir_mid_high, high);
        if self.gain_high != 1.0 {
            high *= self.gain_high;
        }
        high = drive(high);
        x = ((bass * self.out_bass) + mid + (high * self.out_high)) * 4.0;

        x = biquad(&mut self.biquad_c, at, x);
        x = drive(x);
        x = biquad(&mut self.biquad_d, at, x);
        if self.out_pad != 1.0 {
            x *= self.out_pad;
        }
        if self.wet != 1.0 {
            x = (x * self.wet) + (dry * (1.0 - self.wet));
        }
        x
    }
}

/// A one-pole low pass of `x`, giving its state.
#[inline(always)]
fn one_pole(iir: &mut f64, amount: f64, x: f64) -> f64 {
    if iir.abs() < 1.18e-37 {
        *iir = 0.0;
    }
    *iir = (*iir * (1.0 - amount)) + (x * amount);
    *iir
}

impl Effect for MackEq {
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
        let overallscale = common::overallscale(self.sample_rate);
        let mut in_trim = f64::from(self.a) * 10.0;
        in_trim *= in_trim;
        self.in_trim = in_trim;
        self.gain_high = libm::pow(f64::from(self.b), 2.0) * 4.0;
        self.out_high = f64::from(libm::sqrtf(self.b));
        self.gain_bass = libm::pow(f64::from(self.c), 2.0) * 4.0;
        self.out_bass = f64::from(libm::sqrtf(self.c));
        self.out_pad = f64::from(self.d);
        self.wet = f64::from(self.e);
        self.iir_amount_a = 0.001860867 / overallscale;
        self.iir_amount_b = 0.000287496 / overallscale;
        self.iir_bass_mid = 0.159 / overallscale;
        self.iir_mid_high = 0.236 / overallscale;
        let frequency = 19160.0 / self.sample_rate;
        for (biquad, q) in [
            (&mut self.biquad_a, 0.431684981684982),
            (&mut self.biquad_b, 1.1582298),
            (&mut self.biquad_c, 0.657027382751269),
            (&mut self.biquad_d, 1.076210852946577),
        ] {
            biquad[0] = frequency;
            biquad[1] = q;
            lowpass(biquad);
        }
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        // The plugin runs the channels side by side, each stage left then right; they share
        // nothing, so one after the other is the same.
        let l = self.channel(f64::from(left), false);
        let r = self.channel(f64::from(right), true);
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

    /// The RMS of a sine at `hz` through it, over its last half second.
    fn level(effect: &mut MackEq, hz: f32) -> f64 {
        let n = 48_000;
        let mut sum = 0.0;
        for t in 0..n {
            if t % 4 == 0 {
                effect.begin();
            }
            let x = 0.02 * libm::sinf(t as f32 * 2.0 * std::f32::consts::PI * hz / 48_000.0);
            let out = effect.sample(x, x)[0];
            if t >= n / 2 {
                sum += f64::from(out).powi(2);
            }
        }
        (sum / (n / 2) as f64).sqrt()
    }

    #[test]
    fn fully_dry_it_is_the_sound() {
        let mut effect = MackEq::new(48_000.0);
        effect.set(4, 0.0);
        effect.begin();
        for t in 0..2000 {
            let x = libm::sinf(t as f32 * 0.05) * 0.5;
            assert_eq!(effect.sample(x, -x), [x, -x]);
        }
    }

    #[test]
    fn the_hi_and_lo_turn_their_bands_up_and_down() {
        let at = |b: f32, c: f32, hz: f32| {
            let mut effect = MackEq::new(48_000.0);
            effect.set(1, b);
            effect.set(2, c);
            level(&mut effect, hz)
        };
        // 50 Hz is in the bass, 8 kHz in the highs.
        assert!(at(0.5, 1.0, 50.0) > 1.5 * at(0.5, 0.1, 50.0));
        assert!(at(1.0, 0.5, 8000.0) > 1.5 * at(0.1, 0.5, 8000.0));
        // And each leaves the other's band nearly alone.
        assert!((at(0.5, 1.0, 8000.0) / at(0.5, 0.1, 8000.0) - 1.0).abs() < 0.2);
    }
}

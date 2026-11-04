//! Surge XT's EQ and Graphic EQ, ported from Surge's ParametricEQ3BandEffect.cpp and
//! GraphicEQ11BandEffect.cpp (GPL-3.0-or-later; CREDITS.md, section 1).
//!
//! The EQ is three peaking bands one after the other, each Orfanidis's band (fx.rs) at its own
//! frequency, bandwidth in octaves, and gain in dB, each of which may be switched off; then a
//! gain, and a mix of the result with the sound. The Graphic EQ is eleven such bands at fixed
//! frequencies (30, 60, 120, 250, 500 Hz, 1, 2, 4, 8, 12, and 16 kHz), each half an octave wide,
//! and a gain.
//!
//! ```text
//! every 8 blocks of 32:  each band's coefficients from its frequency, bandwidth, and gain
//! each block:            gain_target = gain_target / 4 * 3 + db_to_linear(gain) / 4
//!                        mix_target  = mix_target / 4 * 3 + clamp(mix, -1, 1) / 4
//! each sample:           y = bands(x); y *= gain line; out = x (1 - mix line) + y mix line
//! ```
//!
//! Each band's coefficients glide to their new values by 0.004 a sample (sst-filters' biquad);
//! the first values are taken at once. A band switched off stands still, its coefficients not
//! gliding, as Surge's does. The gain and mix are Surge's lipols, starting at 1.
//!
//! Surge works out its controls once a block of 32 and its bands once every eight blocks; so
//! does this, at its own count of samples from when it was made, so that it is the same whatever
//! the host's blocks.
//!
//! Where it differs from Surge: Surge's `calc_omega` reads its frequency through a table of
//! 2^(n / 12); here the frequency is in hertz and taken as it is. Surge stops processing an
//! effect a while after its input falls silent; this one always runs.
//!
//! Tested below: a band boosts by its gain at its frequency once settled; a band switched off,
//! or at 0 dB, passes the sound; the graphic EQ's 1 kHz band at -12 dB cuts 1 kHz by 12 dB.

use super::BLOCK;
use super::blocks::SurgeBiquad;
use super::fx_tone::{LipolBlock, db_to_linear, omega, peak_eq};

/// Surge's `slowrate`: the bands are worked out once in this many blocks.
const SLOWRATE: usize = 8;

/// One band: frequency in hertz, bandwidth in octaves, gain in dB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub frequency: f32,
    pub bandwidth: f32,
    pub gain: f32,
}

/// The bands of an EQ, each over the sound in turn, with its gain and mix.
#[derive(Clone, Copy, Debug)]
struct Bands<const N: usize> {
    filters: [SurgeBiquad; N],
    on: [bool; N],
    gain: LipolBlock,
    mix: LipolBlock,
    rate: f64,
    /// The sample within Surge's block, and the block within its eight.
    k: usize,
    bi: usize,
}

impl<const N: usize> Bands<N> {
    fn new(on: [bool; N], rate: f64) -> Self {
        let mut gain = LipolBlock::default();
        gain.set_target(1.0);
        gain.instantize();
        let mix = gain;
        Self { filters: [SurgeBiquad::default(); N], on, gain, mix, rate, k: 0, bi: 0 }
    }

    /// One sample through the bands, with `bands` read every eight blocks and the gain (dB) and
    /// mix each block.
    #[inline]
    fn next(&mut self, x: [f32; 2], bands: impl Fn(usize) -> Band, gain: f32, mix: Option<f32>) -> [f32; 2] {
        if self.k == 0 {
            if self.bi == 0 {
                for (i, filter) in self.filters.iter_mut().enumerate() {
                    let b = bands(i);
                    let frequency = if b.frequency.is_finite() { f64::from(b.frequency).max(0.0) } else { 440.0 };
                    let bandwidth = if b.bandwidth.is_finite() { f64::from(b.bandwidth) } else { 1.0 };
                    let gain = if b.gain.is_finite() { b.gain } else { 0.0 };
                    let (a, c) = peak_eq(omega(frequency, self.rate), bandwidth, gain);
                    filter.set_coefficients(a, c);
                }
            }
            self.bi = (self.bi + 1) & (SLOWRATE - 1);
            self.gain.set_target_smoothed(db_to_linear(gain));
            if let Some(mix) = mix {
                let mix = if mix.is_finite() { mix.clamp(-1.0, 1.0) } else { 1.0 };
                self.mix.set_target_smoothed(mix);
            }
        }
        let [mut l, mut r] = x;
        for (filter, &on) in self.filters.iter_mut().zip(&self.on) {
            if on {
                filter.step();
                l = filter.run(0, l);
                r = filter.run(1, r);
            }
        }
        let g = self.gain.at(self.k);
        let (l, r) = (l * g, r * g);
        let out = match mix {
            Some(_) => {
                let m = self.mix.at(self.k);
                [x[0] * (1.0 - m) + l * m, x[1] * (1.0 - m) + r * m]
            }
            None => [l, r],
        };
        self.k += 1;
        if self.k == BLOCK {
            self.k = 0;
            for (filter, &on) in self.filters.iter_mut().zip(&self.on) {
                if on {
                    filter.flush();
                }
            }
        }
        out
    }
}

/// What the EQ is set to, read at each block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqControls {
    pub bands: [Band; 3],
    /// The gain after the bands, in dB.
    pub gain: f32,
    /// The mix, -1 to 1: 1 is the EQ alone, 0 the sound alone, -1 twice the sound less the EQ.
    pub mix: f32,
}

/// Surge's EQ: three bands, a gain, and a mix.
#[derive(Clone, Copy, Debug)]
pub struct ParametricEq {
    bands: Bands<3>,
}

impl ParametricEq {
    /// An EQ with the bands `on` that are, at `rate`.
    pub fn new(on: [bool; 3], rate: f64) -> Self {
        Self { bands: Bands::new(on, rate) }
    }

    /// The same EQ begun afresh, as Surge's when it is suspended.
    pub fn fresh(&self) -> Self {
        Self::new(self.bands.on, self.bands.rate)
    }

    /// One sample of the EQ, left and right.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], c: &EqControls) -> [f32; 2] {
        self.bands.next(x, |i| c.bands[i], c.gain, Some(c.mix))
    }
}

/// The Graphic EQ's bands' frequencies.
pub const GRAPHIC_FREQUENCIES: [f32; 11] =
    [30.0, 60.0, 120.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 12_000.0, 16_000.0];

/// Surge's Graphic EQ: eleven bands half an octave wide and a gain.
#[derive(Clone, Copy, Debug)]
pub struct GraphicEq {
    bands: Bands<11>,
}

impl GraphicEq {
    /// A graphic EQ with the bands `on` that are, at `rate`.
    pub fn new(on: [bool; 11], rate: f64) -> Self {
        Self { bands: Bands::new(on, rate) }
    }

    /// The same graphic EQ begun afresh.
    pub fn fresh(&self) -> Self {
        Self::new(self.bands.on, self.bands.rate)
    }

    /// One sample of the graphic EQ, left and right, of each band's gain in dB and the gain after.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], gains: &[f32; 11], gain: f32) -> [f32; 2] {
        self.bands.next(x, |i| Band { frequency: GRAPHIC_FREQUENCIES[i], bandwidth: 0.5, gain: gains[i] }, gain, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(mut process: impl FnMut(f32) -> f32, hertz: f64) -> f64 {
        let rate = 48_000.0;
        let mut peak = 0.0f32;
        for k in 0..96_000 {
            let x = (std::f64::consts::TAU * hertz * k as f64 / rate).sin() as f32;
            let y = process(x);
            if k > 72_000 {
                peak = peak.max(y.abs());
            }
        }
        20.0 * f64::from(peak).log10()
    }

    fn controls(gain: f32) -> EqControls {
        EqControls {
            bands: [
                Band { frequency: 200.0, bandwidth: 1.0, gain: 0.0 },
                Band { frequency: 1000.0, bandwidth: 1.0, gain },
                Band { frequency: 8000.0, bandwidth: 1.0, gain: 0.0 },
            ],
            gain: 0.0,
            mix: 1.0,
        }
    }

    #[test]
    fn a_band_boosts_by_its_gain_at_its_frequency() {
        let c = controls(9.0);
        let mut eq = ParametricEq::new([true; 3], 48_000.0);
        let db = level(|x| eq.next([x, x], &c)[0], 1000.0);
        assert!((db - 9.0).abs() < 0.05, "{db}");
    }

    #[test]
    fn a_band_off_or_flat_passes_the_sound() {
        let c = controls(9.0);
        let mut eq = ParametricEq::new([true, false, true], 48_000.0);
        let db = level(|x| eq.next([x, x], &c)[0], 1000.0);
        assert!(db.abs() < 0.01, "{db}");
        let c = controls(0.0);
        let mut eq = ParametricEq::new([true; 3], 48_000.0);
        let db = level(|x| eq.next([x, x], &c)[0], 1000.0);
        assert!(db.abs() < 0.01, "{db}");
    }

    #[test]
    fn the_graphic_eq_cuts_its_band() {
        let mut gains = [0.0f32; 11];
        gains[5] = -12.0;
        let mut eq = GraphicEq::new([true; 11], 48_000.0);
        let db = level(|x| eq.next([x, x], &gains, 0.0)[0], 1000.0);
        assert!((db + 12.0).abs() < 0.1, "{db}");
    }
}

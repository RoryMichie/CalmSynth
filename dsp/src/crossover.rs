//! Splitting sound into bands by frequency, so that the bands added together are the sound again.
//!
//! Two ways, as a splitter's setting chooses.
//!
//! Exact: each band is a one-pole low pass of what the bands below it left, and the last band is
//! what is left after them all:
//!
//! ```text
//! r = x
//! for each crossover f, lowest first:
//!     band = lowpass1(f, r)
//!     r = r - band
//! last band = r
//! ```
//!
//! so the bands add up to x by construction, to rounding, and each pair either side of a crossover
//! is the one-pole low pass and its exact complement, the one-pole high pass: 6 dB an octave,
//! both 3 dB down at the crossover, and no bump. No filter with no latency can do better and still
//! add up to its input exactly: a complement of anything steeper falls 6 dB an octave on one side
//! and rises above 0 dB near the crossover.
//!
//! Linkwitz-Riley: each crossover is a fourth-order Linkwitz-Riley pair, two Butterworth sections
//! of Q 1/sqrt(2) in series, low pass and high pass, 24 dB an octave and each 6 dB down at the
//! crossover. The pair adds up not to the sound but to a second-order allpass at the crossover,
//!
//! ```text
//! (1 + s^4) / (s^2 + sqrt(2) s + 1)^2 = (s^2 - sqrt(2) s + 1) / (s^2 + sqrt(2) s + 1),
//! ```
//!
//! so every band below a crossover is put through that allpass too, and the bands add up to the
//! sound through the allpasses of every crossover in turn: its level flat at every frequency, its
//! phase turned. Both are bilinear transforms at the same warped frequency, so the identity holds
//! in the digital filters as it does in the analog ones.

use crate::svf::fast_tan;

/// The most bands a splitter makes.
pub const MOST_BANDS: usize = 8;
/// The most crossovers, one fewer than the bands.
pub const MOST_CROSSOVERS: usize = MOST_BANDS - 1;

/// How the bands are made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split {
    /// One-pole bands that add up to the sound exactly.
    Exact,
    /// Fourth-order Linkwitz-Riley bands that add up to the sound turned in phase.
    LinkwitzRiley,
}

/// Butterworth's damping, 1 / Q for a Q of 1 / sqrt(2).
const BUTTERWORTH: f32 = std::f32::consts::SQRT_2;

/// What a cutoff in hertz is to the filters: tan(pi f / rate), the cutoff held from nothing to
/// 0.499 of the rate.
#[inline(always)]
pub fn warped(hertz: f32, period: f32) -> f32 {
    fast_tan(std::f32::consts::PI * (hertz * period).clamp(0.0, 0.499))
}

/// A two-pole state-variable section of Butterworth's Q in Simper's form, as calmsynth's filter
/// is: its two integrators, advanced by one sample by a warped cutoff g, giving the band pass
/// before its damping and the low pass.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Section {
    ic1: f32,
    ic2: f32,
}

impl Section {
    #[inline(always)]
    fn tick(&mut self, x: f32, g: f32) -> (f32, f32) {
        let a1 = 1.0 / (1.0 + g * (g + BUTTERWORTH));
        let (a2, a3) = (g * a1, g * g * a1);
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v1, v2)
    }

    #[inline(always)]
    pub fn low_pass(&mut self, x: f32, g: f32) -> f32 {
        self.tick(x, g).1
    }

    #[inline(always)]
    pub fn high_pass(&mut self, x: f32, g: f32) -> f32 {
        let (v1, v2) = self.tick(x, g);
        x - BUTTERWORTH * v1 - v2
    }

    #[inline(always)]
    pub fn all_pass(&mut self, x: f32, g: f32) -> f32 {
        let (v1, _) = self.tick(x, g);
        x - 2.0 * BUTTERWORTH * v1
    }
}

/// One channel of a splitter: the filters of every crossover, and the allpasses that line the
/// lower bands up with the higher.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Splitter {
    /// A one-pole low pass for each crossover, in the exact split: its state.
    poles: [f32; MOST_CROSSOVERS],
    /// Two low-pass and two high-pass sections for each crossover, Linkwitz-Riley.
    lows: [[Section; 2]; MOST_CROSSOVERS],
    highs: [[Section; 2]; MOST_CROSSOVERS],
    /// For band i, the allpass of crossover j above it.
    passes: [[Section; MOST_CROSSOVERS]; MOST_CROSSOVERS],
}

impl Splitter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Splits one sample into `bands.len()` bands, lowest first, at the crossovers whose warped
    /// frequencies are `g`, one fewer than the bands.
    #[inline]
    pub fn split(&mut self, split: Split, x: f32, g: &[f32], bands: &mut [f32]) {
        let crossovers = bands.len() - 1;
        debug_assert_eq!(g.len(), crossovers);
        match split {
            Split::Exact => {
                let mut left = x;
                for (j, (&g, band)) in g.iter().zip(bands.iter_mut()).enumerate() {
                    // A one-pole low pass by trapezoidal integration, as a zero-delay filter.
                    let v = (left - self.poles[j]) * (g / (1.0 + g));
                    let low = v + self.poles[j];
                    self.poles[j] = low + v;
                    *band = low;
                    left -= low;
                }
                bands[crossovers] = left;
            }
            Split::LinkwitzRiley => {
                let mut high = x;
                for (j, &g) in g.iter().enumerate() {
                    let [low_a, low_b] = &mut self.lows[j];
                    let low = low_b.low_pass(low_a.low_pass(high, g), g);
                    let [high_a, high_b] = &mut self.highs[j];
                    high = high_b.high_pass(high_a.high_pass(high, g), g);
                    for (i, band) in bands[..j].iter_mut().enumerate() {
                        *band = self.passes[i][j].all_pass(*band, g);
                    }
                    bands[j] = low;
                }
                bands[crossovers] = high;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn sine(frequency: f64, samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|n| (2.0 * std::f64::consts::PI * frequency * n as f64 / RATE).sin() as f32)
            .collect()
    }

    /// Each band, and their sum, of `input` split at `crossovers`.
    fn split(how: Split, crossovers: &[f32], input: &[f32]) -> (Vec<Vec<f32>>, Vec<f32>) {
        let period = (1.0 / RATE) as f32;
        let g: Vec<f32> = crossovers.iter().map(|&f| warped(f, period)).collect();
        let mut splitter = Splitter::new();
        let mut bands = vec![Vec::new(); crossovers.len() + 1];
        let mut sum = Vec::new();
        let mut here = vec![0.0; crossovers.len() + 1];
        for &x in input {
            splitter.split(how, x, &g, &mut here);
            for (band, &value) in bands.iter_mut().zip(&here) {
                band.push(value);
            }
            sum.push(here.iter().sum());
        }
        (bands, sum)
    }

    /// The level of the second half, once settled, as a root mean square over that of a sine.
    fn level(samples: &[f32]) -> f64 {
        let half = &samples[samples.len() / 2..];
        let power: f64 = half.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / half.len() as f64;
        (2.0 * power).sqrt()
    }

    fn decibels(level: f64) -> f64 {
        20.0 * level.log10()
    }

    #[test]
    fn exact_bands_add_up_to_the_sound() {
        let input: Vec<f32> = (0..4800)
            .map(|n| ((n * 7919) % 1000) as f32 / 500.0 - 1.0)
            .collect();
        let (_, sum) = split(Split::Exact, &[150.0, 900.0, 4000.0, 12_000.0], &input);
        let worst = sum
            .iter()
            .zip(&input)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(worst < 1e-6, "{worst}");
    }

    #[test]
    fn exact_bands_are_three_db_down_at_the_crossover_and_six_an_octave_beyond() {
        let (bands, _) = split(Split::Exact, &[1000.0], &sine(1000.0, 48_000));
        for band in &bands {
            assert!((decibels(level(band)) + 3.01).abs() < 0.05, "{}", decibels(level(band)));
        }
        // Four octaves above, the low band is about 24 dB down; four below, the high band.
        let (above, _) = split(Split::Exact, &[1000.0], &sine(16_000.0, 48_000));
        let (below, _) = split(Split::Exact, &[1000.0], &sine(62.5, 48_000));
        assert!(decibels(level(&above[0])) < -23.0);
        assert!(decibels(level(&below[1])) < -23.0);
    }

    #[test]
    fn linkwitz_riley_bands_add_up_to_the_sound_in_level_at_every_frequency() {
        for frequency in [40.0, 180.0, 700.0, 1000.0, 2500.0, 9000.0, 17_000.0] {
            let input = sine(frequency, 48_000);
            let (_, sum) = split(Split::LinkwitzRiley, &[200.0, 1000.0, 5000.0], &input);
            let gain = decibels(level(&sum));
            assert!(gain.abs() < 0.01, "{frequency} Hz: {gain} dB");
        }
    }

    #[test]
    fn linkwitz_riley_bands_are_six_db_down_at_the_crossover_and_twenty_four_an_octave_beyond() {
        let (bands, _) = split(Split::LinkwitzRiley, &[1000.0], &sine(1000.0, 48_000));
        for band in &bands {
            assert!((decibels(level(band)) + 6.02).abs() < 0.05, "{}", decibels(level(band)));
        }
        let (above, _) = split(Split::LinkwitzRiley, &[1000.0], &sine(4000.0, 48_000));
        assert!(decibels(level(&above[0])) < -46.0, "{}", decibels(level(&above[0])));
    }
}

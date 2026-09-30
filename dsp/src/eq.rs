//! An equalizer's band: a bell, a low shelf, or a high shelf, in Andrew Simper's form, from his
//! "Linear trap SVF" notes as Surge's CytomicSVF has them. Each is the state-variable filter with
//! its input, its band pass before damping v1, and its low pass v2 mixed, with A = 10^(dB / 40):
//!
//! ```text
//! bell        g = tan(pi f / rate),           k = 1 / (Q A)   y = x + k (A^2 - 1) v1
//! low shelf   g = tan(pi f / rate) / sqrt A,  k = 1 / Q       y = x + k (A - 1) v1 + (A^2 - 1) v2
//! high shelf  g = tan(pi f / rate) * sqrt A,  k = 1 / Q       y = A^2 x + k (1 - A) A v1 + (1 - A^2) v2
//! ```
//! The bell is the gain at its frequency and 0 dB far
//! from it; the low shelf the gain at nothing and 0 dB at the top, half the gain in dB at its
//! frequency; the high shelf the other way round.

use crate::svf::{LEAST_Q, MOST_Q, Svf, fast_tan};

/// Which band.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Band {
    Bell,
    LowShelf,
    HighShelf,
}

/// The most gain either way, in dB.
pub const MOST_GAIN: f32 = 36.0;

/// One channel of a band.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Equalizer {
    svf: Svf,
}

impl Equalizer {
    pub fn new() -> Self {
        Self::default()
    }

    /// The next sample of `x` through the band at `hertz`, `gain` dB, and `q`, `period` one over
    /// the rate.
    #[inline]
    pub fn next(&mut self, band: Band, x: f32, hertz: f32, gain: f32, q: f32, period: f32) -> f32 {
        let a = libm::powf(10.0, gain.clamp(-MOST_GAIN, MOST_GAIN) / 40.0);
        let tan = fast_tan(std::f32::consts::PI * (hertz * period).clamp(0.0, 0.499));
        let q = q.clamp(LEAST_Q, MOST_Q);
        match band {
            Band::Bell => {
                let k = 1.0 / (q * a);
                let (v1, _) = self.svf.tick(x, tan, k);
                x + k * (a * a - 1.0) * v1
            }
            Band::LowShelf => {
                let k = 1.0 / q;
                let (v1, v2) = self.svf.tick(x, tan / a.sqrt(), k);
                x + k * (a - 1.0) * v1 + (a * a - 1.0) * v2
            }
            Band::HighShelf => {
                let k = 1.0 / q;
                let (v1, v2) = self.svf.tick(x, tan * a.sqrt(), k);
                a * a * x + k * (1.0 - a) * a * v1 + (1.0 - a * a) * v2
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The gain in dB of a sine at `frequency` through `band`.
    fn gain_at(band: Band, frequency: f64, hertz: f32, decibels: f32, q: f32) -> f64 {
        let rate = 48_000.0;
        let mut eq = Equalizer::new();
        let n = 48_000;
        let mut power = 0.0;
        for k in 0..n {
            let x = (std::f64::consts::TAU * frequency * k as f64 / rate).sin() as f32;
            let y = eq.next(band, x, hertz, decibels, q, (1.0 / rate) as f32);
            if k >= n / 2 {
                power += f64::from(y).powi(2);
            }
        }
        10.0 * (power / (n / 2) as f64 * 2.0).log10()
    }

    #[test]
    fn a_bell_is_its_gain_at_its_frequency_and_flat_far_off() {
        for decibels in [-12.0f32, 6.0] {
            let at = gain_at(Band::Bell, 1000.0, 1000.0, decibels, 1.0);
            assert!((at - f64::from(decibels)).abs() < 0.1, "{at}");
            let far = gain_at(Band::Bell, 50.0, 1000.0, decibels, 1.0);
            assert!(far.abs() < 0.2, "{far}");
        }
    }

    #[test]
    fn shelves_are_their_gain_at_one_end_and_half_of_it_at_their_frequency() {
        let low = gain_at(Band::LowShelf, 20.0, 1000.0, 12.0, 0.7071);
        let low_top = gain_at(Band::LowShelf, 16_000.0, 1000.0, 12.0, 0.7071);
        let low_middle = gain_at(Band::LowShelf, 1000.0, 1000.0, 12.0, 0.7071);
        assert!((low - 12.0).abs() < 0.1 && low_top.abs() < 0.1, "{low} {low_top}");
        assert!((low_middle - 6.0).abs() < 0.1, "{low_middle}");
        let high = gain_at(Band::HighShelf, 16_000.0, 1000.0, -9.0, 0.7071);
        let high_bottom = gain_at(Band::HighShelf, 20.0, 1000.0, -9.0, 0.7071);
        let high_middle = gain_at(Band::HighShelf, 1000.0, 1000.0, -9.0, 0.7071);
        assert!((high + 9.0).abs() < 0.2 && high_bottom.abs() < 0.1, "{high} {high_bottom}");
        assert!((high_middle + 4.5).abs() < 0.1, "{high_middle}");
    }
}

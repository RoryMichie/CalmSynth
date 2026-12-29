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
    /// What its coefficients were last worked out from, and them: worked out again only when
    /// one of those changes, which a band held still never does, with the same arithmetic as
    /// every sample would, so the same samples.
    known: Option<Known>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Known {
    band: Band,
    hertz: f32,
    gain: f32,
    q: f32,
    period: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    /// What the sound, the band pass, and the low pass are each multiplied by in the output.
    dry: f32,
    v1: f32,
    v2: f32,
}

impl Known {
    fn new(band: Band, hertz: f32, gain: f32, q: f32, period: f32) -> Self {
        let a = libm::powf(10.0, gain.clamp(-MOST_GAIN, MOST_GAIN) / 40.0);
        let tan = fast_tan(std::f32::consts::PI * (hertz * period).clamp(0.0, 0.499));
        let clamped = q.clamp(LEAST_Q, MOST_Q);
        let (g, k, dry, v1, v2) = match band {
            Band::Bell => {
                let k = 1.0 / (clamped * a);
                (tan, k, 1.0, k * (a * a - 1.0), 0.0)
            }
            Band::LowShelf => {
                let k = 1.0 / clamped;
                (tan / a.sqrt(), k, 1.0, k * (a - 1.0), a * a - 1.0)
            }
            Band::HighShelf => {
                let k = 1.0 / clamped;
                (tan * a.sqrt(), k, a * a, k * (1.0 - a) * a, 1.0 - a * a)
            }
        };
        // As Svf::tick works them out.
        let a1 = 1.0 / (1.0 + g * (g + k));
        let (a2, a3) = (g * a1, g * g * a1);
        Self { band, hertz, gain, q, period, a1, a2, a3, dry, v1, v2 }
    }
}

impl Equalizer {
    pub fn new() -> Self {
        Self::default()
    }

    /// The next sample of `x` through the band at `hertz`, `gain` dB, and `q`, `period` one over
    /// the rate.
    #[inline]
    pub fn next(&mut self, band: Band, x: f32, hertz: f32, gain: f32, q: f32, period: f32) -> f32 {
        let c = match self.known {
            Some(c) if c.band == band && c.hertz == hertz && c.gain == gain && c.q == q && c.period == period => c,
            _ => {
                let c = Known::new(band, hertz, gain, q, period);
                self.known = Some(c);
                c
            }
        };
        let (v1, v2) = self.svf.tick_with(x, c.a1, c.a2, c.a3);
        match band {
            Band::Bell => x + c.v1 * v1,
            Band::LowShelf => x + c.v1 * v1 + c.v2 * v2,
            Band::HighShelf => c.dry * x + c.v1 * v1 + c.v2 * v2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The coefficients kept between samples give the very samples working them out every
    /// sample gave, with the inputs held and moving.
    #[test]
    fn kept_coefficients_give_the_same_samples() {
        fn every_sample(svf: &mut Svf, band: Band, x: f32, hertz: f32, gain: f32, q: f32, period: f32) -> f32 {
            let a = libm::powf(10.0, gain.clamp(-MOST_GAIN, MOST_GAIN) / 40.0);
            let tan = fast_tan(std::f32::consts::PI * (hertz * period).clamp(0.0, 0.499));
            let q = q.clamp(LEAST_Q, MOST_Q);
            match band {
                Band::Bell => {
                    let k = 1.0 / (q * a);
                    let (v1, _) = svf.tick(x, tan, k);
                    x + k * (a * a - 1.0) * v1
                }
                Band::LowShelf => {
                    let k = 1.0 / q;
                    let (v1, v2) = svf.tick(x, tan / a.sqrt(), k);
                    x + k * (a - 1.0) * v1 + (a * a - 1.0) * v2
                }
                Band::HighShelf => {
                    let k = 1.0 / q;
                    let (v1, v2) = svf.tick(x, tan * a.sqrt(), k);
                    a * a * x + k * (1.0 - a) * a * v1 + (1.0 - a * a) * v2
                }
            }
        }
        for band in [Band::Bell, Band::LowShelf, Band::HighShelf] {
            let (mut kept, mut svf) = (Equalizer::new(), Svf::default());
            for n in 0..4000 {
                let x = ((n as f32) * 0.37).sin() + 0.3 * ((n as f32) * 0.011).cos();
                // Held for a while, then swept.
                let hertz = if n < 2000 { 1000.0 } else { 200.0 + n as f32 };
                let gain = if n < 1000 { 6.0 } else { -9.0 + (n % 7) as f32 };
                let a = kept.next(band, x, hertz, gain, 1.4, 1.0 / 44_100.0);
                let b = every_sample(&mut svf, band, x, hertz, gain, 1.4, 1.0 / 44_100.0);
                assert_eq!(a.to_bits(), b.to_bits(), "{band:?} at {n}");
            }
        }
    }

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

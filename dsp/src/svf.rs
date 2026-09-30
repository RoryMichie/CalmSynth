//! The state-variable filter, in Andrew Simper's form: trapezoidal integration, the loop solved as
//! it runs, so that no sample waits on the one before it ("zero delay feedback"). It is linear and
//! stays well behaved however fast its cutoff moves, which is why Surge XT and Vital build on it;
//! reference/ladder-filters.md, section 6, has Surge's. The analog filter it follows is
//!
//! ```text
//! D(s) = s^2 + k s + 1,   k = 1 / Q,   s in units of the cutoff
//! low pass   1 / D
//! band pass  k s / D          (0 dB at its centre, whatever the Q)
//! high pass  s^2 / D
//! notch      (s^2 + 1) / D
//! peak       (1 - s^2) / D    (the low pass less the high pass)
//! ```
//!
//! and, being the bilinear transform of it, it has that response exactly at the frequency
//! tan(pi f / rate) / tan(pi cutoff / rate) of the cutoff.

/// Which of its responses a filter gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Response {
    LowPass,
    BandPass,
    HighPass,
    Notch,
    Peak,
}

/// The least and most Q: below 0.1 the filter is all but flat, and above 25 it rings for seconds.
pub const LEAST_Q: f32 = 0.1;
pub const MOST_Q: f32 = 25.0;

/// tan(x), for x from 0 up to pi / 2, as Surge's sst-basic-blocks has it: Lambert's continued
/// fraction taken to seven terms. In single precision it is within 1e-5 of tan up to 0.49 of the
/// sample rate and 5e-5 up to 0.499, most of that the rounding of x itself where tan is steep.
#[inline(always)]
pub fn fast_tan(x: f32) -> f32 {
    let x2 = x * x;
    x * (-135_135.0 + x2 * (17_325.0 + x2 * (-378.0 + x2)))
        / (-135_135.0 + x2 * (62_370.0 + x2 * (-3_150.0 + x2 * 28.0)))
}

/// One channel of the filter: its two integrators' state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    pub const fn new() -> Self {
        Self { ic1: 0.0, ic2: 0.0 }
    }

    /// Advances by one sample of `x`, the cutoff warped as g = tan(pi f / rate) and the damping
    /// k = 1 / Q, and gives the band pass before its damping, v1, and the low pass, v2: the
    /// high pass is x - k v1 - v2.
    #[inline(always)]
    pub fn tick(&mut self, x: f32, g: f32, k: f32) -> (f32, f32) {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let (a2, a3) = (g * a1, g * g * a1);
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v1, v2)
    }

    /// Filters `input` into `output`, a sample at a time, with the cutoff in hertz times `scale`
    /// and the Q as they are at each sample. `period` is one over the sample rate. A cutoff at or
    /// below nothing holds the filter still; one past 0.499 of the rate is taken as that.
    #[inline(always)]
    pub fn run(
        &mut self,
        response: Response,
        input: &[f32],
        cutoff: &[f32],
        scale: f32,
        q: &[f32],
        period: f32,
        output: &mut [f32],
    ) {
        let (mut ic1, mut ic2) = (self.ic1, self.ic2);
        let samples = input.iter().zip(cutoff).zip(q).zip(output.iter_mut());
        for (((&x, &hertz), &q), out) in samples {
            let along = (hertz * scale * period).clamp(0.0, 0.499);
            let g = fast_tan(std::f32::consts::PI * along);
            let k = 1.0 / q.clamp(LEAST_Q, MOST_Q);
            let a1 = 1.0 / (1.0 + g * (g + k));
            let (a2, a3) = (g * a1, g * g * a1);
            let v3 = x - ic2;
            let v1 = a1 * ic1 + a2 * v3;
            let v2 = ic2 + a2 * ic1 + a3 * v3;
            ic1 = 2.0 * v1 - ic1;
            ic2 = 2.0 * v2 - ic2;
            *out = match response {
                Response::LowPass => v2,
                Response::BandPass => k * v1,
                Response::HighPass => x - k * v1 - v2,
                Response::Notch => x - k * v1,
                Response::Peak => x - k * v1 - 2.0 * v2,
            };
        }
        (self.ic1, self.ic2) = (ic1, ic2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_tan_is_tan_to_a_hundred_thousandth_below_the_nyquist() {
        for n in 1..=998 {
            let along = n as f64 / 2000.0;
            let x = std::f64::consts::PI * along;
            let error = (f64::from(fast_tan(x as f32)) / x.tan() - 1.0).abs();
            let bound = if along <= 0.49 { 1e-5 } else { 5e-5 };
            assert!(error < bound, "at {along} of the rate, {error}");
        }
    }

    /// The analog response at w, in units of the cutoff.
    fn analog(response: Response, w: f64, q: f64) -> f64 {
        let k = 1.0 / q;
        let (re, im) = (1.0 - w * w, k * w);
        let d = (re * re + im * im).sqrt();
        match response {
            Response::LowPass => 1.0 / d,
            Response::BandPass => k * w / d,
            Response::HighPass => w * w / d,
            Response::Notch => (1.0 - w * w).abs() / d,
            Response::Peak => (1.0 + w * w) / d,
        }
    }

    #[test]
    fn every_response_is_the_analog_one_at_the_warped_frequency() {
        let rate = 48_000.0f64;
        let period = (1.0 / rate) as f32;
        let responses = [
            Response::LowPass,
            Response::BandPass,
            Response::HighPass,
            Response::Notch,
            Response::Peak,
        ];
        for response in responses {
            for (cutoff, q) in [(1000.0f32, 0.7071f32), (300.0, 4.0), (5000.0, 0.5)] {
                for frequency in [50.0f64, 700.0, 1000.0, 3100.0, 12_000.0] {
                    // A second of the sine, and its level measured over the last half, once the
                    // filter has settled.
                    let samples = 48_000;
                    let input: Vec<f32> = (0..samples)
                        .map(|n| (2.0 * std::f64::consts::PI * frequency * n as f64 / rate).sin() as f32)
                        .collect();
                    let mut output = vec![0.0; samples];
                    Svf::new().run(
                        response,
                        &input,
                        &vec![cutoff; samples],
                        1.0,
                        &vec![q; samples],
                        period,
                        &mut output,
                    );
                    let tail = &output[samples / 2..];
                    let level = (tail.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>()
                        / tail.len() as f64
                        * 2.0)
                        .sqrt();
                    let w = (std::f64::consts::PI * frequency / rate).tan()
                        / (std::f64::consts::PI * f64::from(cutoff) / rate).tan();
                    let expected = analog(response, w, f64::from(q));
                    let db = |x: f64| 20.0 * x.max(1e-9).log10();
                    // Within a twentieth of a decibel, where the level is above -80 dB.
                    if expected > 1e-4 {
                        assert!(
                            (db(level) - db(expected)).abs() < 0.05,
                            "{response:?} at {cutoff} Hz, Q {q}: {frequency} Hz is {:.3} dB, not {:.3}",
                            db(level),
                            db(expected)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn it_stays_finite_under_a_cutoff_swept_at_audio_rate() {
        let samples = 48_000;
        let input: Vec<f32> = (0..samples).map(|n| ((n * 7919) % 97) as f32 / 48.0 - 1.0).collect();
        let cutoff: Vec<f32> = (0..samples)
            .map(|n| 12_000.0 * (1.0 + (n as f32 * 0.37).sin()))
            .collect();
        let q: Vec<f32> = (0..samples).map(|n| if n % 2 == 0 { MOST_Q } else { 0.0 }).collect();
        let mut output = vec![0.0; samples];
        Svf::new().run(Response::LowPass, &input, &cutoff, 1.0, &q, 1.0 / 48_000.0, &mut output);
        assert!(output.iter().all(|s| s.is_finite() && s.abs() < 1000.0));
    }
}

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
//! allpass    (s^2 - k s + 1) / D   (the sound less twice the band pass)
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
    /// A one-pole low pass, 6 dB an octave, the bilinear transform of 1 / (1 + s): no Q.
    LowPass6,
    /// A one-pole high pass, 6 dB an octave: the sound less the one-pole low pass.
    HighPass6,
}

/// The least and most Q: below 0.1 the filter is all but flat, and above 25 it rings for seconds.
/// The core filter's run takes Q further, to [`LOSSLESS_Q`]; the coefficients the disperser and
/// the equalizer use stop here.
pub const LEAST_Q: f32 = 0.1;
pub const MOST_Q: f32 = 25.0;

/// The most Q of the core filter's run: so little damping that a tone set ringing at 20 Hz takes
/// about a day to fall 60 dB (T60 = 6.91 Q / (pi f)), so the filter rings until the note ends,
/// as Serum's do at full resonance, their Q being 2 / (1 - resonance).
pub const LOSSLESS_Q: f32 = 1.0e6;

/// tan(x), for x from 0 up to pi / 2, as Surge's sst-basic-blocks has it: Lambert's continued
/// fraction taken to seven terms. In single precision it is within 1e-5 of tan up to 0.49 of the
/// sample rate and 5e-5 up to 0.499, most of that the rounding of x itself where tan is steep.
#[inline(always)]
pub fn fast_tan(x: f32) -> f32 {
    let x2 = x * x;
    x * (-135_135.0 + x2 * (17_325.0 + x2 * (-378.0 + x2)))
        / (-135_135.0 + x2 * (62_370.0 + x2 * (-3_150.0 + x2 * 28.0)))
}

/// What a sample of the filter needs of its cutoff and Q, worked out once and shared by every
/// filter at the same cutoff and Q, as a chain of allpasses all at one frequency.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coefficients {
    a1: f32,
    a2: f32,
    a3: f32,
    twice_k: f32,
}

impl Coefficients {
    /// For the cutoff warped as g = tan(pi f / rate), and the Q, held from [`LEAST_Q`] to
    /// [`MOST_Q`].
    #[inline(always)]
    pub fn new(g: f32, q: f32) -> Self {
        let k = 1.0 / q.clamp(LEAST_Q, MOST_Q);
        let a1 = 1.0 / (1.0 + g * (g + k));
        Self { a1, a2: g * a1, a3: g * g * a1, twice_k: 2.0 * k }
    }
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

    /// As [`Svf::tick`], with its three coefficients worked out already, as `tick` works them
    /// out from `g` and `k`: the same arithmetic, so the same samples.
    #[inline(always)]
    pub fn tick_with(&mut self, x: f32, a1: f32, a2: f32, a3: f32) -> (f32, f32) {
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v1, v2)
    }

    /// Advances by one sample of `x` as an allpass, (s^2 - k s + 1) / D: the sound less twice
    /// the band pass, its level 1 at every frequency and its phase turned by a half cycle at the
    /// cutoff. The coefficients are worked out once for every filter that shares them.
    #[inline(always)]
    pub fn allpass(&mut self, x: f32, c: &Coefficients) -> f32 {
        let v3 = x - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        x - c.twice_k * v1
    }

    /// Filters `input` into `output`, a sample at a time, with the cutoff in hertz times `scale`
    /// and the Q, held from [`LEAST_Q`] to [`LOSSLESS_Q`], as they are at each sample. `period` is one over the sample rate. A cutoff at or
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
        if matches!(response, Response::LowPass6 | Response::HighPass6) {
            // The one-pole in the same trapezoidal form, its one state the first integrator's:
            // v = (x - s) g / (1 + g), the low pass v + s, and s moved on to the low pass plus v.
            let mut state = self.ic1;
            let high = response == Response::HighPass6;
            for ((&x, &hertz), out) in input.iter().zip(cutoff).zip(output.iter_mut()) {
                let along = (hertz * scale * period).clamp(0.0, 0.499);
                let g = fast_tan(std::f32::consts::PI * along);
                let v = (x - state) * g / (1.0 + g);
                let low = v + state;
                state = low + v;
                *out = if high { x - low } else { low };
            }
            self.ic1 = state;
            return;
        }
        let (mut ic1, mut ic2) = (self.ic1, self.ic2);
        let samples = input.iter().zip(cutoff).zip(q).zip(output.iter_mut());
        for (((&x, &hertz), &q), out) in samples {
            let along = (hertz * scale * period).clamp(0.0, 0.499);
            let g = fast_tan(std::f32::consts::PI * along);
            let k = 1.0 / q.clamp(LEAST_Q, LOSSLESS_Q);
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
                Response::LowPass6 | Response::HighPass6 => unreachable!(),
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
            Response::LowPass6 => 1.0 / (1.0 + w * w).sqrt(),
            Response::HighPass6 => w / (1.0 + w * w).sqrt(),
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
            Response::LowPass6,
            Response::HighPass6,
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
                    let level =
                        (tail.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>() / tail.len() as f64 * 2.0).sqrt();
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

    /// The allpass's response at w, from 0 to pi, by the transform of its impulse response.
    fn allpass_response(g: f32, q: f32, w: f64) -> (f64, f64) {
        let c = Coefficients::new(g, q);
        let mut filter = Svf::new();
        let (mut re, mut im) = (0.0, 0.0);
        for n in 0..200_000 {
            let y = f64::from(filter.allpass(if n == 0 { 1.0 } else { 0.0 }, &c));
            re += y * (w * n as f64).cos();
            im -= y * (w * n as f64).sin();
        }
        (re, im)
    }

    #[test]
    fn the_allpass_is_level_everywhere_and_delays_most_at_its_cutoff() {
        let rate = 48_000.0f64;
        for (cutoff, q) in [(1000.0f64, 0.7071f32), (300.0, 4.0), (5000.0, 0.5)] {
            let w0 = 2.0 * std::f64::consts::PI * cutoff / rate;
            let g = (w0 / 2.0).tan() as f32;
            for f in [50.0f64, 300.0, 1000.0, 3100.0, 12_000.0, 20_000.0] {
                let (re, im) = allpass_response(g, q, 2.0 * std::f64::consts::PI * f / rate);
                let level = (re * re + im * im).sqrt();
                assert!((level - 1.0).abs() < 1e-4, "{cutoff} Hz, Q {q}: {f} Hz is {level}");
            }
            // The group delay at the cutoff, 4 Q / sin(w0) samples, the analog 4 Q / w0 brought
            // through the bilinear transform: by the phase a little either side.
            let dw = 1e-4;
            let phase = |w: f64| {
                let (re, im) = allpass_response(g, q, w);
                im.atan2(re)
            };
            let mut turned = phase(w0 + dw) - phase(w0 - dw);
            if turned > std::f64::consts::PI {
                turned -= 2.0 * std::f64::consts::PI;
            }
            let delay = -turned / (2.0 * dw);
            let expected = 4.0 * f64::from(q) / w0.sin();
            assert!((delay / expected - 1.0).abs() < 1e-3, "{cutoff} Hz, Q {q}: {delay} samples, not {expected}");
        }
    }

    #[test]
    fn it_stays_finite_under_a_cutoff_swept_at_audio_rate() {
        let samples = 48_000;
        let input: Vec<f32> = (0..samples).map(|n| ((n * 7919) % 97) as f32 / 48.0 - 1.0).collect();
        let cutoff: Vec<f32> = (0..samples).map(|n| 12_000.0 * (1.0 + (n as f32 * 0.37).sin())).collect();
        let q: Vec<f32> = (0..samples).map(|n| if n % 2 == 0 { MOST_Q } else { 0.0 }).collect();
        let mut output = vec![0.0; samples];
        Svf::new().run(Response::LowPass, &input, &cutoff, 1.0, &q, 1.0 / 48_000.0, &mut output);
        assert!(output.iter().all(|s| s.is_finite() && s.abs() < 1000.0));
        // Lossless, swept likewise, it stays finite; how far it rings up is the input's doing.
        let q = vec![LOSSLESS_Q; samples];
        Svf::new().run(Response::LowPass, &input, &cutoff, 1.0, &q, 1.0 / 48_000.0, &mut output);
        let most = output.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(output.iter().all(|s| s.is_finite()), "most {most}");
    }

    #[test]
    fn at_the_lossless_q_a_struck_filter_rings_on_without_falling() {
        // A click into a band pass at 1 kHz, then a second of silence: the ring's level over its
        // last tenth of a second is within 0.1 dB of its level over its first (Q 1e6 falls 0.03 dB
        // a second at 1 kHz, and single precision a little more).
        let rate = 48_000;
        let mut input = vec![0.0f32; rate];
        input[0] = 1.0;
        let cutoff = vec![1000.0f32; rate];
        let q = vec![LOSSLESS_Q; rate];
        let mut output = vec![0.0; rate];
        Svf::new().run(Response::BandPass, &input, &cutoff, 1.0, &q, 1.0 / rate as f32, &mut output);
        let power = |s: &[f32]| s.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>();
        let fell = 10.0 * (power(&output[100..4_900]) / power(&output[rate - 4_800..])).log10();
        assert!(fell.abs() < 0.1, "fell {fell} dB");
        // At Serum's resonance of 0.99, Q 200, it falls 60 dB in 6.91 Q / (pi f) = 0.44 s.
        let q = vec![200.0f32; rate];
        Svf::new().run(Response::BandPass, &input, &cutoff, 1.0, &q, 1.0 / rate as f32, &mut output);
        let fell = 10.0 * (power(&output[100..4_900]) / power(&output[21_000..25_800])).log10();
        let expected = 60.0 * (21_000.0 - 100.0) / 48_000.0 / 0.44;
        assert!((fell - expected).abs() < 1.0, "fell {fell} dB in 0.44 s, not {expected}");
    }
}

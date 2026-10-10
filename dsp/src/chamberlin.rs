//! Hal Chamberlin's state-variable filter, as Serum runs its own (reference/serum-filter.md): the
//! sound through a cubic soft clip, then the filter at four steps a sample, its band's integrator
//! saturating, brought back to the rate. With low l, band b, a frequency coefficient f, and a
//! damping q (one over the pole's Q), each step of an input x is
//!
//! ```text
//! l = l + f b
//! h = x - q b - l
//! b = b + clamp(f h, -5/6, 5/6)
//! b = b - (f / 2) b^3
//! ```
//!
//! Small sounds meet the textbook filter, f = 2 sin(pi cutoff / (4 rate)); a resonance ringing loud
//! is held back by the clamp and the cubic, so that at no damping at all it rings on and on at a
//! level of its own rather than without end. The band is not brought to 0 dB: at the centre it is
//! the input times the Q, as Chamberlin's is, and so is the peak, the input plus (1 - q) b.

/// Which of its responses the filter gives: what Serum's types take from the same steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChamberlinResponse {
    LowPass,
    BandPass,
    HighPass,
    /// The input less q b: the low and high passes together.
    Notch,
    /// The input plus (1 - q) b: the input with the band pass at its Q added.
    Peak,
    /// Serum's 6 dB low pass: a one-pole on the same frequency coefficient, its first step of a
    /// pair driven by the input before and its second by the input now, which no Q touches.
    LowPass6,
    /// The input now less that one-pole's low.
    HighPass6,
}

impl ChamberlinResponse {
    /// Whether it is the one-pole, which has no resonance.
    pub fn one_pole(self) -> bool {
        matches!(self, ChamberlinResponse::LowPass6 | ChamberlinResponse::HighPass6)
    }
}

/// The least Q either way, Chamberlin's damping of 2, two equal real poles, nearer nothing than
/// which the filter at four steps a sample is not sure to be stable near the top of the range. A Q
/// is one over the damping, so a negative Q is a damping below nothing: the filter rings up of
/// itself until the saturation holds it, at a level of its own, as Serum's does at full resonance,
/// its damping -0.00002 (a Q of -49,200). A Q of 0 is no damping at all.
pub const LEAST_Q: f32 = 0.5;

/// The steps a sample: Serum runs its voices at twice the rate and its filter twice a sample there.
pub const STEPS: usize = 4;

/// The most a band moves in a step.
const MOST_STEP: f32 = 5.0 / 6.0;

/// Serum's soft clip: held to 1.5 either way, then s - (4 / 27) s^3, which leaves small sounds as
/// they are and meets 1 with a flat top at 1.5.
#[inline(always)]
pub fn soft_clip(x: f32) -> f32 {
    let s = x.clamp(-1.5, 1.5);
    s - (4.0 / 27.0) * s * s * s
}

/// 2 sin(x) for x from 0 to 0.38, by its Taylor series to the fifth power: within 2e-7.
#[inline(always)]
fn twice_sin(x: f32) -> f32 {
    let x2 = x * x;
    2.0 * x * (1.0 - x2 * (1.0 / 6.0 - x2 * (1.0 / 120.0)))
}

/// One channel's filter: its low and band, the output its last step gave, and the input before.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Chamberlin {
    low: f32,
    band: f32,
    last: f32,
    previous: f32,
}

impl Chamberlin {
    pub fn new() -> Self {
        Self::default()
    }

    /// One step of `x`, giving the response's output after it.
    #[inline(always)]
    fn step(&mut self, response: ChamberlinResponse, x: f32, f: f32, q: f32) -> f32 {
        let before = x - q * self.band;
        self.low += f * self.band;
        let high = before - self.low;
        let band = self.band + (f * high).clamp(-MOST_STEP, MOST_STEP);
        self.band = band - 0.5 * f * band * band * band;
        match response {
            ChamberlinResponse::LowPass => self.low,
            ChamberlinResponse::BandPass => self.band,
            ChamberlinResponse::HighPass => high,
            ChamberlinResponse::Notch => before,
            ChamberlinResponse::Peak => self.band + before,
            ChamberlinResponse::LowPass6 | ChamberlinResponse::HighPass6 => unreachable!(),
        }
    }

    /// One step of the one-pole, driven by `driving`, giving its low or `x` less it.
    #[inline(always)]
    fn pole(&mut self, response: ChamberlinResponse, driving: f32, x: f32, f: f32) -> f32 {
        self.low += f * (driving - self.low);
        if response == ChamberlinResponse::LowPass6 { self.low } else { x - self.low }
    }

    /// Filters `input` into `output`, a sample at a time: each sample times `drive`, through the
    /// soft clip, times `level`, into the filter at the cutoff in hertz times `scale` and the Q,
    /// held [`LEAST_Q`] or more from nothing either way, or nothing. `period` is one over the sample rate. Of the four
    /// steps' outputs, each pair is brought to one as Serum brings its two to its rate, a quarter
    /// of the output before, half the first, and a quarter the second, and the two pairs are
    /// averaged. The cutoff is held to 0.48 of the rate.
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &mut self,
        response: ChamberlinResponse,
        input: &[f32],
        cutoff: &[f32],
        scale: f32,
        q: &[f32],
        drive: &[f32],
        level: &[f32],
        period: f32,
        output: &mut [f32],
    ) {
        let samples = input.iter().zip(cutoff).zip(q).zip(drive).zip(level).zip(output.iter_mut());
        for (((((&x, &hertz), &q), &drive), &level), out) in samples {
            let along = (hertz * scale * period).clamp(0.0, 0.48);
            let f = twice_sin(std::f32::consts::PI * along / STEPS as f32);
            let q = if q == 0.0 { 0.0 } else { 1.0 / q.abs().max(LEAST_Q).copysign(q) };
            let x = soft_clip(x * drive) * level;
            let mut sum = 0.0;
            for _ in 0..STEPS / 2 {
                let before = self.last;
                let (first, second) = if response.one_pole() {
                    let first = self.pole(response, self.previous, x, f);
                    (first, self.pole(response, x, x, f))
                } else {
                    let first = self.step(response, x, f, q);
                    (first, self.step(response, x, f, q))
                };
                self.previous = x;
                sum += 0.25 * before + 0.5 * first + 0.25 * second;
                self.last = second;
            }
            *out = sum / (STEPS / 2) as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(response: ChamberlinResponse, input: &[f32], hertz: f32, q: f32, drive: f32) -> Vec<f32> {
        let n = input.len();
        let mut out = vec![0.0; n];
        Chamberlin::new().run(response, input, &vec![hertz; n], 1.0, &vec![q; n], &vec![drive; n], &vec![1.0; n], 1.0 / 48_000.0, &mut out);
        out
    }

    fn sine(hertz: f32, amplitude: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| amplitude * (std::f32::consts::TAU * hertz * i as f32 / 48_000.0).sin()).collect()
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt()
    }

    #[test]
    fn the_soft_clip_leaves_small_sounds_and_flattens_at_one() {
        assert!((soft_clip(0.01) - 0.01).abs() < 1e-6);
        assert_eq!(soft_clip(1.5), 1.0);
        assert_eq!(soft_clip(7.0), 1.0);
        assert_eq!(soft_clip(-7.0), -1.0);
    }

    #[test]
    fn a_quiet_sound_meets_the_textbook_filter() {
        // A quiet sine at the cutoff: the low pass is the input times the Q there, the band the
        // same, and an octave above the low pass falls by about 12 dB.
        let n = 48_000;
        for q in [0.7071f32, 2.0, 8.0] {
            let at = run(ChamberlinResponse::LowPass, &sine(1000.0, 0.01, n), 1000.0, q, 1.0);
            let gain = rms(&at[n / 2..]) / rms(&sine(1000.0, 0.01, n)[n / 2..]);
            assert!((gain / q - 1.0).abs() < 0.03, "Q {q}: the low pass at its cutoff is {gain}");
            let band = run(ChamberlinResponse::BandPass, &sine(1000.0, 0.01, n), 1000.0, q, 1.0);
            let gain = rms(&band[n / 2..]) / rms(&sine(1000.0, 0.01, n)[n / 2..]);
            assert!((gain / q - 1.0).abs() < 0.03, "Q {q}: the band at its centre is {gain}");
        }
        let above = run(ChamberlinResponse::LowPass, &sine(4000.0, 0.01, n), 1000.0, 0.7071, 1.0);
        let fell = 20.0 * (rms(&above[n / 2..]) / 0.01 * std::f32::consts::SQRT_2).log10();
        assert!((fell + 24.0).abs() < 1.0, "two octaves up the low pass is {fell} dB");
    }

    #[test]
    fn with_no_damping_a_ring_falls_only_as_its_saturation_takes_it() {
        // A click, then silence, at no damping: it rings on for seconds, falling only by the
        // band's cubic, which takes more the louder it rings.
        let n = 96_000;
        let mut click = vec![0.0; n];
        click[0] = 1.5;
        let out = run(ChamberlinResponse::BandPass, &click, 500.0, 0.0, 1.0);
        let (early, late) = (rms(&out[4_800..9_600]), rms(&out[n - 4_800..]));
        assert!(late < early && late > 0.2 * early, "{early} then {late}");
    }

    #[test]
    fn with_a_negative_q_it_rings_up_of_itself_to_a_level_of_its_own() {
        // Serum's full resonance: a quiet click grows to a steady ring, and a loud one falls to
        // the same, the saturation holding both.
        let n = 192_000;
        let level = |strike: f32| {
            let mut click = vec![0.0; n];
            click[0] = strike;
            let out = run(ChamberlinResponse::BandPass, &click, 500.0, -50.0, 1.0);
            assert!(out.iter().all(|s| s.is_finite()));
            rms(&out[n - 9_600..])
        };
        let (quiet, loud) = (level(0.01), level(50.0));
        assert!(quiet > 0.05 && (quiet / loud - 1.0).abs() < 0.05, "a quiet click rings at {quiet}, a loud one at {loud}");
    }

    #[test]
    fn it_stays_finite_under_a_cutoff_swept_at_audio_rate() {
        let n = 48_000;
        let input: Vec<f32> = (0..n).map(|i| ((i * 7919) % 97) as f32 / 48.0 - 1.0).collect();
        let cutoff: Vec<f32> = (0..n).map(|i| 12_000.0 * (1.0 + (i as f32 * 0.37).sin())).collect();
        let q: Vec<f32> = (0..n).map(|i| [-1.0e6, 0.0, 0.5, 1.0e6][i % 4]).collect();
        let mut out = vec![0.0; n];
        for response in [ChamberlinResponse::LowPass, ChamberlinResponse::BandPass, ChamberlinResponse::HighPass, ChamberlinResponse::Notch, ChamberlinResponse::Peak] {
            Chamberlin::new().run(response, &input, &cutoff, 1.0, &q, &vec![4.0; n], &vec![1.0; n], 1.0 / 48_000.0, &mut out);
            assert!(out.iter().all(|s| s.is_finite() && s.abs() < 1e4), "{response:?}");
        }
    }

    #[test]
    fn the_one_pole_falls_6_db_an_octave_and_its_high_pass_is_what_its_low_leaves() {
        // Well above the cutoff a low one-pole halves for each doubling; its high and low sum to
        // the sound.
        let n = 48_000;
        let level = |hertz: f32, response| rms(&run(response, &sine(hertz, 0.1, n), 200.0, 0.707, 1.0)[n / 2..]);
        let ratio = level(2_000.0, ChamberlinResponse::LowPass6) / level(4_000.0, ChamberlinResponse::LowPass6);
        assert!((ratio - 2.0).abs() < 0.1, "{ratio}");
        let x = sine(700.0, 0.1, n);
        let low = run(ChamberlinResponse::LowPass6, &x, 200.0, 0.707, 1.0);
        let high = run(ChamberlinResponse::HighPass6, &x, 200.0, 0.707, 1.0);
        let clipped: Vec<f32> = x.iter().map(|&v| soft_clip(v)).collect();
        let worst = (0..n).map(|i| (low[i] + high[i] - clipped[i]).abs()).fold(0.0f32, f32::max);
        assert!(worst < 0.02, "{worst}");
    }
}

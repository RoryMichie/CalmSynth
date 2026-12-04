//! Serum's German LP filter type, as its code builds it (serum-notes/serum-filter.md, section 4):
//! Teemu Voipio's cheap nonlinear zero-delay Moog ladder, each stage's gain bent by tanh(s) / s
//! of its state and the input's by that of the input less the feedback, the bent gains held for
//! the step so the feedback solves as a linear ladder's. Each step of an input x, with f the
//! frequency coefficient, k the feedback, and t(v) = tanh(v) / v by its Pade approximant:
//!
//! ```text
//! t0 = t((x + x') / 2 - k s4),  t1..t4 = t(s1..s4)
//! g_i = 1 / (1 + f t_(i+1)),  i = 0 to 3
//! f3 = f t3 g3,  f2 = f t2 g2 f3,  f1 = f t1 g1 f2,  f0 = f t0 g0 f1
//! y4 = (g3 s4 + f3 g2 s3 + f2 g1 s2 + f1 g0 s1 + f0 x) / (1 + k f0)
//! u = t0 (x - k y4);  y1 = t1 g0 (s1 + f u);  y2 = t2 g1 (s2 + f y1);  y3 = t3 g2 (s3 + f y2)
//! s1 += 2 f (u - y1);  s2 += 2 f (y1 - y2);  s3 += 2 f (y2 - y3);  s4 += 2 f (y3 - t4 y4)
//! out = y4
//! ```
//!
//! The input comes through Serum's drive and soft clip first. Serum runs it once a voice sample,
//! at twice the rate; here twice a sample, brought back to the rate as the Chamberlin filter is.

use crate::chamberlin::soft_clip;
use libm::tanf;

/// tanh(x) / x, by the Pade approximant Serum uses, in double precision as Serum works it.
#[inline(always)]
fn tanh_over(x: f32) -> f32 {
    let x2 = f64::from(x) * f64::from(x);
    (((x2 + 105.0) * x2 + 945.0) / ((15.0 * x2 + 420.0) * x2 + 945.0)) as f32
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SaturatingLadder {
    s: [f32; 4],
    previous: f32,
    last: f32,
    /// The cutoff the coefficient was last worked out for, and it.
    cutoff: f32,
    f: f32,
}

impl SaturatingLadder {
    pub fn new() -> Self {
        Self { cutoff: -1.0, ..Self::default() }
    }

    #[inline(always)]
    fn step(&mut self, x: f32, f: f32, k: f32) -> f32 {
        let [s1, s2, s3, s4] = self.s;
        let t0 = tanh_over(0.5 * (x + self.previous) - k * s4);
        self.previous = x;
        let (t1, t2, t3, t4) = (tanh_over(s1), tanh_over(s2), tanh_over(s3), tanh_over(s4));
        let g0 = 1.0 / (1.0 + f * t1);
        let g1 = 1.0 / (1.0 + f * t2);
        let g2 = 1.0 / (1.0 + f * t3);
        let g3 = 1.0 / (1.0 + f * t4);
        let f3 = f * t3 * g3;
        let f2 = f * t2 * g2 * f3;
        let f1 = f * t1 * g1 * f2;
        let f0 = f * t0 * g0 * f1;
        let y4 = (g3 * s4 + f3 * g2 * s3 + f2 * g1 * s2 + f1 * g0 * s1 + f0 * x) / (1.0 + k * f0);
        let u = t0 * (x - k * y4);
        let y1 = t1 * g0 * (s1 + f * u);
        let y2 = t2 * g1 * (s2 + f * y1);
        let y3 = t3 * g2 * (s3 + f * y2);
        let twice = 2.0 * f;
        self.s = [s1 + twice * (u - y1), s2 + twice * (y1 - y2), s3 + twice * (y2 - y3), s4 + twice * (y3 - t4 * y4)];
        y4
    }

    /// Filters `input` into `output` a sample at a time: each sample times `drive`, through the
    /// soft clip, into the ladder at the cutoff in hertz times `scale` and the feedback, twice,
    /// and out as `wet` times it and `dry` times the sound as it came. `period` is one over the
    /// sample rate.
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &mut self,
        input: &[f32],
        cutoff: &[f32],
        scale: f32,
        feedback: &[f32],
        drive: &[f32],
        dry: &[f32],
        wet: &[f32],
        period: f32,
        output: &mut [f32],
    ) {
        let samples = input.iter().zip(cutoff).zip(feedback).zip(drive).zip(dry).zip(wet).zip(output.iter_mut());
        for ((((((&raw, &hertz), &k), &drive), &dry), &wet), out) in samples {
            let hertz = hertz * scale;
            if hertz != self.cutoff {
                // At Serum's twice the rate, held to 1, which is a quarter of the rate here.
                self.cutoff = hertz;
                self.f = tanf(std::f32::consts::PI * (hertz * period * 0.5).clamp(0.0, 0.25)).min(1.0);
            }
            let x = soft_clip(raw * drive);
            let k = k.clamp(0.0, 5.0);
            let before = self.last;
            let first = self.step(x, self.f, k);
            let second = self.step(x, self.f, k);
            self.last = second;
            *out = wet * (0.25 * before + 0.5 * first + 0.25 * second) + dry * raw;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(input: &[f32], hertz: f32, k: f32) -> Vec<f32> {
        let n = input.len();
        let mut out = vec![0.0; n];
        SaturatingLadder::new().run(
            input,
            &vec![hertz; n],
            1.0,
            &vec![k; n],
            &vec![1.0; n],
            &vec![0.0; n],
            &vec![1.0; n],
            1.0 / 44_100.0,
            &mut out,
        );
        out
    }

    fn sine(hertz: f32, amplitude: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| amplitude * (std::f32::consts::TAU * hertz * i as f32 / 44_100.0).sin()).collect()
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt()
    }

    #[test]
    fn the_pade_approximant_is_tanh_over_x() {
        for x in [0.0f32, 0.1, 0.5, 1.0, 2.0] {
            let exact = if x == 0.0 { 1.0 } else { x.tanh() / x };
            assert!((tanh_over(x) - exact).abs() < 2e-3, "{x}: {} against {exact}", tanh_over(x));
        }
    }

    #[test]
    fn a_quiet_sound_passes_below_the_cutoff_and_falls_24_db_an_octave_above() {
        let n = 44_100;
        let below = run(&sine(100.0, 0.01, n), 2000.0, 0.0);
        let gain = rms(&below[n / 2..]) / rms(&sine(100.0, 0.01, n)[n / 2..]);
        assert!((gain - 1.0).abs() < 0.02, "{gain}");
        let (one, two) = (run(&sine(1000.0, 0.01, n), 250.0, 0.0), run(&sine(2000.0, 0.01, n), 250.0, 0.0));
        let fell = 20.0 * (rms(&two[n / 2..]) / rms(&one[n / 2..])).log10();
        assert!(fell < -20.0 && fell > -28.0, "an octave up {fell} dB");
    }

    #[test]
    fn at_full_feedback_it_rings_and_a_loud_sound_is_held_by_its_saturation() {
        let n = 88_200;
        let mut click = vec![0.0; n];
        click[0] = 1.0;
        let rang = run(&click, 800.0, 4.44);
        assert!(rang.iter().all(|s| s.is_finite()));
        assert!(rms(&rang[n - 4410..]) > 1e-3, "it rings on");
        let loud = run(&sine(200.0, 1.4, n), 800.0, 4.44);
        assert!(loud.iter().all(|s| s.is_finite() && s.abs() < 4.0));
    }

    #[test]
    fn finite_under_a_cutoff_swept_at_audio_rate() {
        let n = 44_100;
        let input: Vec<f32> = (0..n).map(|i| ((i * 7919) % 97) as f32 / 48.0 - 1.0).collect();
        let cutoff: Vec<f32> = (0..n).map(|i| 11_000.0 * (1.0 + (i as f32 * 0.37).sin())).collect();
        let mut out = vec![0.0; n];
        SaturatingLadder::new().run(
            &input,
            &cutoff,
            1.0,
            &vec![5.0; n],
            &vec![16.0; n],
            &vec![0.0; n],
            &vec![1.0; n],
            1.0 / 44_100.0,
            &mut out,
        );
        assert!(out.iter().all(|s| s.is_finite() && s.abs() < 10.0));
    }
}

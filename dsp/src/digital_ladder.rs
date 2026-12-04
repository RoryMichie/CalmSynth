//! Serum's ladder, its MG filters, as its code builds it (serum-notes/serum-filter.md, section 4):
//! the sound times its drive through Serum's soft clip, times its level, into four one-poles in a
//! loop fed back from the last stage a step late, at four steps a sample, brought back to the rate
//! as the Chamberlin filter is. Each step of an input x, with feedback k:
//!
//! ```text
//! u = clamp(x - k y4, -5/3, 5/3)
//! each stage i, its input v (u, then the stage before's new output):
//!   y_i = a (v + 0.29 v_before) + c y_i,     v_before the stage's input at the step before
//! c = e^(-2 pi cutoff / (4 rate)),  a = (1 - c) / 1.29
//! ```
//!
//! Each stage passes its input whole at no frequency, and its zero at -0.29 tilts the top. At a
//! feedback of 4 it rings on; the clamp holds it.

use crate::chamberlin::{STEPS, soft_clip};

/// Which stage's output the ladder gives: 6 dB an octave a stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigitalLadderResponse {
    LowPass6,
    LowPass12,
    LowPass18,
    LowPass24,
}

/// The most the loop's input may be either way.
const MOST_INTO: f32 = 5.0 / 3.0;

/// The share of a stage's input before that it adds to its input now.
const ZERO: f32 = 0.29;

/// One channel's ladder: its stages' outputs and inputs at the step before, and the output its
/// last step gave.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DigitalLadder {
    outputs: [f32; 4],
    inputs: [f32; 4],
    last: f32,
}

impl DigitalLadder {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline(always)]
    fn step(&mut self, response: DigitalLadderResponse, x: f32, a: f32, c: f32, k: f32) -> f32 {
        let mut v = (x - k * self.outputs[3]).clamp(-MOST_INTO, MOST_INTO);
        for stage in 0..4 {
            let y = a * (v + ZERO * self.inputs[stage]) + c * self.outputs[stage];
            self.inputs[stage] = v;
            self.outputs[stage] = y;
            v = y;
        }
        self.outputs[response as usize]
    }

    /// Filters `input` into `output`, a sample at a time: each sample times `drive`, through the
    /// soft clip, times `level`, into the ladder at the cutoff in hertz times `scale`, held to half
    /// the rate, with the `feedback` held to 0 to 5. `period` is one over the sample rate. Of the
    /// four steps' outputs each pair is brought to one as Serum brings its two to its rate, a
    /// quarter of the output before, half the first, and a quarter the second, and the two pairs
    /// averaged.
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &mut self,
        response: DigitalLadderResponse,
        input: &[f32],
        cutoff: &[f32],
        scale: f32,
        feedback: &[f32],
        drive: &[f32],
        level: &[f32],
        period: f32,
        output: &mut [f32],
    ) {
        let samples = input.iter().zip(cutoff).zip(feedback).zip(drive).zip(level).zip(output.iter_mut());
        for (((((&x, &hertz), &k), &drive), &level), out) in samples {
            let along = (hertz * scale * period).clamp(0.0, 0.5);
            let c = (-std::f32::consts::TAU * along / STEPS as f32).exp();
            let a = (1.0 - c) / (1.0 + ZERO);
            let k = k.clamp(0.0, 5.0);
            let x = soft_clip(x * drive) * level;
            let mut sum = 0.0;
            for _ in 0..STEPS / 2 {
                let before = self.last;
                let first = self.step(response, x, a, c, k);
                let second = self.step(response, x, a, c, k);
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

    fn run(response: DigitalLadderResponse, input: &[f32], hertz: f32, k: f32) -> Vec<f32> {
        let n = input.len();
        let mut out = vec![0.0; n];
        DigitalLadder::new().run(
            response,
            input,
            &vec![hertz; n],
            1.0,
            &vec![k; n],
            &vec![1.0; n],
            &vec![1.0; n],
            1.0 / 48_000.0,
            &mut out,
        );
        out
    }

    fn sine(hertz: f32, amplitude: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| amplitude * (std::f32::consts::TAU * hertz * i as f32 / 48_000.0).sin()).collect()
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt()
    }

    #[test]
    fn with_no_feedback_it_passes_the_lows_whole_and_falls_6_db_a_stage_above() {
        let n = 48_000;
        let low = rms(&run(DigitalLadderResponse::LowPass24, &sine(20.0, 0.01, n), 2_000.0, 0.0)[n / 2..]);
        assert!((low / (0.01 / 2f32.sqrt()) - 1.0).abs() < 0.01, "{low}");
        // Two octaves above a 500 Hz cutoff each stage takes about 12 dB; four stages about 48.
        for (response, stages) in [(DigitalLadderResponse::LowPass6, 1.0), (DigitalLadderResponse::LowPass24, 4.0)] {
            let high = rms(&run(response, &sine(2_000.0, 0.01, n), 500.0, 0.0)[n / 2..]) / (0.01 / 2f32.sqrt());
            let db = 20.0 * high.log10();
            assert!((db / stages + 12.3).abs() < 1.0, "{response:?}: {db}");
        }
    }

    #[test]
    fn the_feedback_takes_the_passband_down_by_one_more_than_itself() {
        let n = 48_000;
        let level = rms(&run(DigitalLadderResponse::LowPass24, &sine(20.0, 0.01, n), 2_000.0, 3.0)[n / 2..])
            / (0.01 / 2f32.sqrt());
        assert!((level * 4.0 - 1.0).abs() < 0.02, "{level}");
    }

    #[test]
    fn at_a_feedback_of_four_and_more_it_rings_and_the_clamp_holds_it() {
        let n = 96_000;
        let mut click = vec![0.0f32; n];
        click[0] = 0.5;
        let out = run(DigitalLadderResponse::LowPass24, &click, 1_000.0, 4.5);
        let late = rms(&out[n - 4_800..]);
        assert!(late > 0.05 && out.iter().all(|v| v.is_finite() && v.abs() < 2.0), "{late}");
    }
}

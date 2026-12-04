//! Serum's filter phasers, Phs 12 to Phs 48HL6-, as its code builds them (serum-notes/serum-
//! filter.md, section 4): the sound through Serum's soft clip and a filter before the chain (the
//! comb's: a 1 Hz blocker, or a 6 dB low or high pass, or both, dsp/src/feedback_comb.rs), plus the
//! last stage's output a step before times the feedback, held to 5/6 either way, through 2, 4, 6,
//! or 8 first-order allpasses on one coefficient. It runs at twice the rate, as Serum's voices do,
//! the two steps of a sample averaged. Each step:
//!
//! ```text
//! u = clamp(pre(x) + feedback y_last, -5/6, 5/6)
//! each stage, its input v and v' a step before, its output y and y' a step before:
//!   y = a (v - y') + v'
//! a = tan(2 pi frequency / (4 rate)) - 1,  the frequency held to half the rate
//! out = wet y_last + dry x
//! ```

use crate::chamberlin::soft_clip;
use crate::feedback_comb::{BLOCKER, CombLoop, Pole};

/// The most stages.
pub const MOST_STAGES: usize = 8;

#[derive(Clone, Copy, Debug)]
pub struct StagePhaserSettings {
    pub frequency: f32,
    pub feedback: f32,
    /// The pre-filter's place in octaves, as the feedback comb's loop filter's.
    pub filter: f32,
    pub drive: f32,
    pub dry: f32,
    pub wet: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StagePhaser {
    inputs: [f32; MOST_STAGES],
    outputs: [f32; MOST_STAGES],
    last: f32,
    blocker: Pole,
    high: Pole,
    low: Pole,
}

impl StagePhaser {
    pub fn new() -> Self {
        Self::default()
    }

    fn coefficient(hertz: f32, rate: f32) -> f32 {
        let along = (hertz / (4.0 * rate)).clamp(0.0, 0.25);
        2.0 * (std::f32::consts::PI * along).sin()
    }

    pub fn next(&mut self, x: f32, s: &StagePhaserSettings, kind: CombLoop, stages: usize, rate: f32) -> f32 {
        let stages = stages.clamp(1, MOST_STAGES);
        let x = soft_clip(x * s.drive);
        let w = (std::f32::consts::TAU * s.frequency.clamp(0.0, 0.5 * rate) / (4.0 * rate)).min(1.5);
        let a = w.tan() - 1.0;
        let k = s.feedback.clamp(-1.0, 1.0);
        let blocker = BLOCKER * 44_100.0 / rate;
        let (f_high, f_low) = match kind {
            CombLoop::Plain => (0.0, 0.0),
            CombLoop::LowPass => (0.0, Self::coefficient(s.frequency * s.filter.exp2(), rate)),
            CombLoop::HighPass => (Self::coefficient(s.frequency * s.filter.exp2(), rate), 0.0),
            CombLoop::Both => (
                Self::coefficient(s.frequency * (-s.filter).exp2(), rate),
                Self::coefficient(s.frequency * s.filter.exp2(), rate),
            ),
        };
        let mut sum = 0.0;
        for _ in 0..2 {
            let pre = match kind {
                CombLoop::Plain => self.blocker.block(x, blocker),
                CombLoop::LowPass => {
                    let h = self.blocker.block(x, blocker);
                    self.low.low_pass(h, f_low)
                }
                CombLoop::HighPass => self.high.high_pass(x, f_high),
                CombLoop::Both => {
                    let h = self.high.high_pass(x, f_high);
                    self.low.low_pass(h, f_low)
                }
            };
            let mut v = (pre + k * self.last).clamp(-5.0 / 6.0, 5.0 / 6.0);
            for i in 0..stages {
                let y = a * (v - self.outputs[i]) + self.inputs[i];
                self.inputs[i] = v;
                self.outputs[i] = y;
                v = y;
            }
            self.last = v;
            sum += s.wet * v + s.dry * x;
        }
        0.5 * sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_no_feedback_its_stages_pass_every_frequency_at_its_level() {
        for hz in [200.0f32, 2_000.0, 8_000.0] {
            let mut p = StagePhaser::new();
            let s =
                StagePhaserSettings { frequency: 1_000.0, feedback: 0.0, filter: 0.0, drive: 1.0, dry: 0.0, wet: 1.0 };
            let (mut a, mut b) = (0.0f64, 0.0f64);
            for i in 0..48_000 {
                let x = 0.01 * (std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin();
                let y = p.next(x, &s, CombLoop::Plain, 8, 48_000.0);
                if i >= 24_000 {
                    a += f64::from(x * x);
                    b += f64::from(y * y);
                }
            }
            assert!((b / a).sqrt() > 0.9 && (b / a).sqrt() < 1.05, "{hz} Hz: {}", (b / a).sqrt());
        }
    }

    #[test]
    fn dry_and_wet_alike_cut_a_notch() {
        let mut quietest = f32::MAX;
        for k in 0..60 {
            let hz = 50.0 * 1.1f32.powi(k);
            let mut p = StagePhaser::new();
            let s =
                StagePhaserSettings { frequency: 1_000.0, feedback: 0.0, filter: 0.0, drive: 1.0, dry: 0.5, wet: 0.5 };
            let mut e = 0.0;
            for i in 0..24_000 {
                let y = p.next(
                    0.01 * (std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin(),
                    &s,
                    CombLoop::Plain,
                    2,
                    48_000.0,
                );
                if i >= 12_000 {
                    e += y * y;
                }
            }
            quietest = quietest.min((e / 12_000.0).sqrt() / (0.01 / 2f32.sqrt()));
        }
        assert!(quietest < 0.1, "{quietest}");
    }

    #[test]
    fn it_stays_finite_with_everything_at_its_most() {
        for kind in [CombLoop::Plain, CombLoop::LowPass, CombLoop::HighPass, CombLoop::Both] {
            let mut p = StagePhaser::new();
            let s = StagePhaserSettings {
                frequency: 24_000.0,
                feedback: 1.0,
                filter: 3.0,
                drive: 16.0,
                dry: 1.0,
                wet: 1.0,
            };
            for i in 0..50_000 {
                let y = p.next(if i % 37 < 18 { 1.0 } else { -1.0 }, &s, kind, 8, 48_000.0);
                assert!(y.is_finite() && y.abs() < 10.0, "{kind:?} at {i}: {y}");
            }
        }
    }
}

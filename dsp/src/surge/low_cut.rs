//! Surge XT's scene low cut, the high pass on a scene's output after its voices are summed, ported
//! from SurgeSynthesizer.cpp's `hpA` and `hpB` (GPL-3.0-or-later; CREDITS.md, section 1).
//!
//! At the host's rate, in blocks of 32: at each block's start every stage the slope uses is set to
//! sst-filters' coeff_HP (the RBJ high pass, [`SurgeBiquad`]) at the frequency, Q 0.4, and the
//! block runs through them one after another, each stage's coefficients gliding to their new values
//! a sample at a time (a new stage's first taken at once):
//!
//! ```text
//! for i in 0..=slope:          slope 0 to 3: 12, 24, 36, 48 dB an octave
//!     hp[i].coeff_HP(2 pi f / rate, 0.4); hp[i].process_block(left, right)
//! ```
//!
//! Stages past the slope stand still, keeping what they held, as Surge's do.
//!
//! Where it differs from Surge: the frequency comes in hertz, Surge's `440 * 2^(v / 12)` of its
//! semitones from 440 (its note_to_pitch_ignoring_tuning, the same in equal temperament).
//!
//! Tested below: the response at the corner, well below it, and well above it for each slope;
//! testing/tests/kinds.rs holds the module the same whatever the host's blocks.

use super::BLOCK;
use super::blocks::SurgeBiquad;

/// The most stages, Surge's n_hpBQ.
pub const STAGES: usize = 4;

/// The scene's low cut: up to four high passes in series, stereo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LowCut {
    /// 0 to 3: one stage more than this, 12 dB an octave each.
    pub slope: usize,
    stages: [SurgeBiquad; STAGES],
    rate: f64,
    k: usize,
}

impl LowCut {
    pub fn new(slope: usize, sample_rate: f64) -> Self {
        Self { slope: slope.min(STAGES - 1), stages: [SurgeBiquad::default(); STAGES], rate: sample_rate, k: 0 }
    }

    /// Everything forgotten, a block beginning.
    pub fn reset(&mut self) {
        *self = Self::new(self.slope, self.rate);
    }

    /// Whether the next sample begins a block of 32, when [`Self::begin_block`] is due.
    #[inline]
    pub fn at_block_start(&self) -> bool {
        self.k == 0
    }

    /// The block's frequency in hertz.
    pub fn begin_block(&mut self, hertz: f32) {
        let hertz = if hertz.is_finite() { f64::from(hertz).max(0.0) } else { 0.0 };
        let omega = 2.0 * std::f64::consts::PI * hertz / self.rate;
        for stage in &mut self.stages[..=self.slope] {
            stage.high_pass(omega, 0.4);
        }
    }

    /// The next sample, left and right.
    #[inline]
    pub fn next(&mut self, x: [f32; 2]) -> [f32; 2] {
        let mut y = x;
        for stage in &mut self.stages[..=self.slope] {
            stage.step();
            y = [stage.run(0, y[0]), stage.run(1, y[1])];
        }
        self.k += 1;
        if self.k == BLOCK {
            self.k = 0;
            for stage in &mut self.stages[..=self.slope] {
                stage.flush();
            }
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// The gain in dB of a sine at `hertz` through the cut set to `corner`, after it settles.
    fn gain(slope: usize, corner: f32, hertz: f64) -> f64 {
        let mut cut = LowCut::new(slope, RATE);
        let n = 96_000;
        let mut power = 0.0f64;
        for t in 0..n {
            if cut.at_block_start() {
                cut.begin_block(corner);
            }
            let x = (std::f64::consts::TAU * hertz * t as f64 / RATE).sin() as f32;
            let y = cut.next([x, x]);
            if t > n / 2 {
                power += f64::from(y[0]).powi(2);
            }
        }
        10.0 * (2.0 * power / (n / 2 - 1) as f64).log10()
    }

    /// At Q 0.4 one stage is 20 log10(0.4) = -7.96 dB at its corner, and each stage multiplies;
    /// three octaves below, each stage has fallen past 30 dB; at twenty times the corner each is
    /// within 0.06 dB of nothing (an RBJ high pass at Q 0.4 is still -0.046 dB there).
    #[test]
    fn the_slope_sets_the_stages() {
        for slope in 0..STAGES {
            let stages = (slope + 1) as f64;
            let at = gain(slope, 400.0, 400.0);
            assert!((at - stages * 20.0 * 0.4f64.log10()).abs() < 0.1, "slope {slope}: {at}");
            let far = gain(slope, 400.0, 50.0);
            assert!(far < stages * -30.0, "slope {slope}: {far}");
            let above = gain(slope, 400.0, 8_000.0);
            assert!(above < 0.01 && above > stages * -0.06, "slope {slope}: {above}");
        }
    }
}

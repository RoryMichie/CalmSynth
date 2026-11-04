//! What Surge XT's two effects by Jatin Chowdhury, Tape and CHOW, share: chowdsp's smoothed value
//! (shared/SmoothedValue.h, JUCE's SmoothedValue as chowdsp keeps it) and its oversampling
//! (shared/Oversampling.h), ported from Surge's src/common/dsp/effects/chowdsp/ (GPL-3.0-or-later;
//! CREDITS.md, section 1).
//!
//! * The smoothed value moves to each new target over a fixed number of steps, one step each
//!   time it is read: in a straight line (linear), or by a fixed ratio each step
//!   (multiplicative), so that a gain or frequency moves evenly in decibels or octaves.
//! * The oversampling is chowdsp's `Oversampling<2, BLOCK_SIZE>`: four times the rate, reached by
//!   two of Surge's half-rate filters of order 6 in their soft form going up and two coming
//!   down. Surge's upward filter halves each time, so a sound raised and lowered comes back at a
//!   quarter of its level; both effects make that up as Surge does.
//!
//! Where it differs from Surge: nothing but rounding (libm's expf and logf for the C library's).

use crate::surge::fx::HalfRate;

/// chowdsp's SmoothedValue, linear or multiplicative.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Smoothed {
    current: f32,
    target: f32,
    countdown: i32,
    steps: i32,
    step: f32,
    multiplicative: bool,
}

impl Smoothed {
    /// A linear smoother resting at `initial`, with no ramp until `reset`.
    pub fn linear(initial: f32) -> Self {
        Self { current: initial, target: initial, countdown: 0, steps: 0, step: 0.0, multiplicative: false }
    }

    /// A multiplicative smoother resting at `initial`.
    pub fn multiplicative(initial: f32) -> Self {
        Self { multiplicative: true, ..Self::linear(initial) }
    }

    /// Ramps of `steps` from now on, there at once where it was going.
    pub fn reset(&mut self, steps: i32) {
        self.steps = steps;
        self.set_current_and_target(self.target);
    }

    /// Ramps of `seconds` at `rate`.
    pub fn reset_seconds(&mut self, rate: f64, seconds: f64) {
        self.reset((seconds * rate).floor() as i32);
    }

    pub fn set_current_and_target(&mut self, value: f32) {
        self.current = value;
        self.target = value;
        self.countdown = 0;
    }

    pub fn set_target(&mut self, value: f32) {
        if value == self.target {
            return;
        }
        if self.steps <= 0 {
            self.set_current_and_target(value);
            return;
        }
        self.target = value;
        self.countdown = self.steps;
        self.step = if self.multiplicative {
            libm::expf((libm::logf(self.target.abs()) - libm::logf(self.current.abs())) / self.countdown as f32)
        } else {
            (self.target - self.current) / self.countdown as f32
        };
    }

    #[inline]
    pub fn is_smoothing(&self) -> bool {
        self.countdown > 0
    }

    #[inline]
    pub fn target(&self) -> f32 {
        self.target
    }

    #[inline]
    pub fn current(&self) -> f32 {
        self.current
    }

    /// The next value.
    #[inline]
    pub fn next(&mut self) -> f32 {
        if !self.is_smoothing() {
            return self.target;
        }
        self.countdown -= 1;
        if self.is_smoothing() {
            if self.multiplicative {
                self.current *= self.step;
            } else {
                self.current += self.step;
            }
        } else {
            self.current = self.target;
        }
        self.current
    }
}

/// chowdsp's Oversampling<2, BLOCK_SIZE>: four times the rate by two soft half-rate filters of
/// order 6 each way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oversampling4 {
    up: [HalfRate; 2],
    down: [HalfRate; 2],
}

impl Default for Oversampling4 {
    fn default() -> Self {
        Self { up: [HalfRate::new(3, false); 2], down: [HalfRate::new(3, false); 2] }
    }
}

impl Oversampling4 {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// One sample of each side made four, at a quarter of its level.
    #[inline]
    pub fn up(&mut self, l: f32, r: f32) -> ([f32; 4], [f32; 4]) {
        let (l2, r2) = self.up[0].up(l, r);
        let mut left = [0.0; 4];
        let mut right = [0.0; 4];
        for i in 0..2 {
            let (l4, r4) = self.up[1].up(l2[i], r2[i]);
            left[2 * i..2 * i + 2].copy_from_slice(&l4);
            right[2 * i..2 * i + 2].copy_from_slice(&r4);
        }
        (left, right)
    }

    /// Four samples of each side made one.
    #[inline]
    pub fn down(&mut self, l: [f32; 4], r: [f32; 4]) -> (f32, f32) {
        let a = self.down[1].down([l[0], l[1]], [r[0], r[1]]);
        let b = self.down[1].down([l[2], l[3]], [r[2], r[3]]);
        self.down[0].down([a.0, b.0], [a.1, b.1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_multiplicative_ramp_moves_evenly_in_ratio() {
        let mut s = Smoothed::multiplicative(1.0);
        s.reset(4);
        s.set_target(16.0);
        let values: Vec<f32> = (0..5).map(|_| s.next()).collect();
        for (v, e) in values.iter().zip([2.0, 4.0, 8.0, 16.0, 16.0]) {
            assert!((v - e).abs() < 1e-4, "{values:?}");
        }
    }

    #[test]
    fn four_times_up_and_down_is_a_quarter_of_a_low_sine() {
        let mut os = Oversampling4::default();
        let mut peak = 0.0f32;
        for n in 0..20_000 {
            let x = (n as f32 * 0.03).sin();
            let (l, r) = os.up(x, x);
            let (y, _) = os.down(l, r);
            if n > 10_000 {
                peak = peak.max(y.abs());
            }
        }
        assert!((peak - 0.25).abs() < 0.01, "{peak}");
    }
}

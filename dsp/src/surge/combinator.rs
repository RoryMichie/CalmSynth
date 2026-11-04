//! Surge XT's combinators, the ring modulators between a scene's oscillators: ring 1x2 and 2x3,
//! ported from `all_ring_modes_block` in Surge's src/common/dsp/SurgeVoice.cpp and the modes of
//! src/common/dsp/CXOR.h (GPL-3.0-or-later; CREDITS.md, section 1).
//!
//! Each sample of the two sources, `a` (oscillator 1, or 2) and `b` (oscillator 2, or 3), is
//! combined by the mode, the ring level parameter's deform type in Surge, and the result is scaled
//! by the level, a line across each block of 64 samples at twice the host's rate from the last
//! block's level to this one's (Surge's `osclevels`, a lipol_ps):
//!
//! ```text
//! ring                      a b
//! continuous XOR            min(max(a, b), -min(a, b))
//! SILM 4 gradients, 1 to 6  CXOR.h's cxor43_1 to cxor43_4, Surge's legacy 3 and 4 kept as modes
//!                           3 and 4 beside the corrected ones, 5 and 6
//! SILM 9 gradients, 1 to 5  CXOR.h's cxor93_0 to cxor93_4
//! ```
//!
//! "SILM" is Surge's "scale-invariant linear modulation": each mode but ring is built of minimums,
//! maximums, sums, and differences, so that it is linear in the size of its inputs together, as a
//! ring modulator's product is not. Surge's minimums and maximums are C's fmin and fmax, which, as
//! Rust's `min` and `max`, take the number where one side is not a number.
//!
//! Surge runs this only on the left side where its filter block is not Wide, its oscillators then
//! being mono, and on both sides where it is; here both sides are always worked, each alone, so a
//! mono source (the same on both sides) gives the same on both sides, as Surge's does.
//!
//! Where it differs from Surge: nothing in the arithmetic. Surge's first block of a voice takes the
//! level where it is (its interpolator set once when the voice is made), as [`Lipol`]'s first
//! target does.
//!
//! Tested below: each mode against CXOR.h's formula at chosen points, ring's product, the modes'
//! scale invariance, and the level's line.

use super::BLOCK_OS;
use super::common::Lipol;

/// A combinator's mode, in Surge's order (its CombinatorMode, the deform type's number).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Ring,
    Cxor43_0,
    Cxor43_1,
    Cxor43_2,
    Cxor43_3Legacy,
    Cxor43_4Legacy,
    Cxor43_3,
    Cxor43_4,
    Cxor93_0,
    Cxor93_1,
    Cxor93_2,
    Cxor93_3,
    Cxor93_4,
}

impl Mode {
    /// Every mode, in Surge's order.
    pub const ALL: [Mode; 13] = [
        Mode::Ring,
        Mode::Cxor43_0,
        Mode::Cxor43_1,
        Mode::Cxor43_2,
        Mode::Cxor43_3Legacy,
        Mode::Cxor43_4Legacy,
        Mode::Cxor43_3,
        Mode::Cxor43_4,
        Mode::Cxor93_0,
        Mode::Cxor93_1,
        Mode::Cxor93_2,
        Mode::Cxor93_3,
        Mode::Cxor93_4,
    ];

    /// The mode's number in Surge's CombinatorMode.
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&m| m == self).unwrap_or(0)
    }

    /// The mode of Surge's number, if there is one.
    pub fn of_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    /// Sample `a` and `b` combined.
    #[inline]
    pub fn combine(self, a: f32, b: f32) -> f32 {
        match self {
            Mode::Ring => a * b,
            Mode::Cxor43_0 => a.max(b).min(-a.min(b)),
            Mode::Cxor43_1 => {
                let v1 = a.max(b);
                let cx = v1.min(-a.min(b));
                v1.min(-cx.min(v1))
            }
            Mode::Cxor43_2 => {
                let v1 = a.max(b);
                let cx = v1.min(-a.min(b));
                a.min(-cx.min(v1))
            }
            Mode::Cxor43_3Legacy => {
                let cx = a.max(b).min(-a.min(b));
                (-cx.min(b)).min(a.max(-b))
            }
            Mode::Cxor43_4Legacy => {
                let cx = a.max(b).min(-a.min(b));
                (-cx.min(b)).min(a.max(-cx))
            }
            Mode::Cxor43_3 => {
                let cx = a.max(b).min(-a.min(b));
                (-cx.min(-b)).min(a.max(b))
            }
            Mode::Cxor43_4 => {
                let cx = a.max(b).min(-a.min(b));
                (-cx.min(b)).min(a.max(cx))
            }
            Mode::Cxor93_0 => {
                let p = a + b;
                let m = a - b;
                p.max(m).min(-p.min(m))
            }
            Mode::Cxor93_1 => a - b.max(a.min(0.0)).min(a.max(0.0)),
            Mode::Cxor93_2 => {
                let p = b + a;
                let mf = b - a;
                b.min(p.min(mf).max(0.0))
            }
            Mode::Cxor93_3 => {
                let p = b + a;
                let mf = b - a;
                b.max(p).min(p.min(mf).max(0.0))
            }
            Mode::Cxor93_4 => {
                let p = b + a;
                let mf = b - a;
                (-a).max(b).min(mf).max(p.min(-p))
            }
        }
    }
}

/// A combinator at twice the host's rate: its mode, its level's line, and where it is in its
/// block of 64.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Combinator {
    pub mode: Mode,
    level: Lipol,
    k: usize,
}

impl Combinator {
    pub fn new(mode: Mode) -> Self {
        Self { mode, level: Lipol::default(), k: 0 }
    }

    /// As a new voice: its first level taken at once, a block beginning.
    pub fn reset(&mut self) {
        self.level = Lipol::default();
        self.k = 0;
    }

    /// Whether the next sample begins a block of 64, when [`Self::begin_block`] is due.
    #[inline]
    pub fn at_block_start(&self) -> bool {
        self.k == 0
    }

    /// The block's level, a multiplier (Surge's amplitude cubed), reached on its last sample.
    #[inline]
    pub fn begin_block(&mut self, level: f32) {
        self.level.set_target(if level.is_finite() { level.max(0.0) } else { 0.0 });
    }

    /// The next sample at twice the rate, each side of `a` with the same side of `b`.
    #[inline]
    pub fn next(&mut self, a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
        let gain = self.level.at(self.k, BLOCK_OS);
        self.k = (self.k + 1) % BLOCK_OS;
        [self.mode.combine(a[0], b[0]) * gain, self.mode.combine(a[1], b[1]) * gain]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CXOR.h's formulas, written again as Surge has them, with C's fmin and fmax.
    fn surge(mode: Mode, s1: f32, s2: f32) -> f32 {
        let fmin = |x: f32, y: f32| x.min(y);
        let fmax = |x: f32, y: f32| x.max(y);
        match mode {
            Mode::Ring => s1 * s2,
            Mode::Cxor43_0 => fmin(fmax(s1, s2), -fmin(s1, s2)),
            Mode::Cxor43_1 => {
                let v1 = fmax(s1, s2);
                let cx = fmin(v1, -fmin(s1, s2));
                fmin(v1, -fmin(cx, v1))
            }
            Mode::Cxor43_2 => {
                let v1 = fmax(s1, s2);
                let cx = fmin(v1, -fmin(s1, s2));
                fmin(s1, -fmin(cx, v1))
            }
            Mode::Cxor43_3Legacy => {
                let cx = fmin(fmax(s1, s2), -fmin(s1, s2));
                fmin(-fmin(cx, s2), fmax(s1, -s2))
            }
            Mode::Cxor43_4Legacy => {
                let cx = fmin(fmax(s1, s2), -fmin(s1, s2));
                fmin(-fmin(cx, s2), fmax(s1, -cx))
            }
            Mode::Cxor43_3 => {
                let cx = fmin(fmax(s1, s2), -fmin(s1, s2));
                fmin(-fmin(cx, -s2), fmax(s1, s2))
            }
            Mode::Cxor43_4 => {
                let cx = fmin(fmax(s1, s2), -fmin(s1, s2));
                fmin(-fmin(cx, s2), fmax(s1, cx))
            }
            Mode::Cxor93_0 => {
                let (p, m) = (s1 + s2, s1 - s2);
                fmin(fmax(p, m), -fmin(p, m))
            }
            Mode::Cxor93_1 => s1 - fmin(fmax(s2, fmin(s1, 0.0)), fmax(s1, 0.0)),
            Mode::Cxor93_2 => {
                let (p, mf) = (s2 + s1, s2 - s1);
                fmin(s2, fmax(0.0, fmin(p, mf)))
            }
            Mode::Cxor93_3 => {
                let (p, mf) = (s2 + s1, s2 - s1);
                fmin(fmax(s2, p), fmax(0.0, fmin(p, mf)))
            }
            Mode::Cxor93_4 => {
                let (p, mf) = (s2 + s1, s2 - s1);
                fmax(fmin(fmax(-s1, s2), mf), fmin(p, -p))
            }
        }
    }

    const POINTS: [f32; 9] = [-1.0, -0.7, -0.3, -0.05, 0.0, 0.2, 0.5, 0.8, 1.0];

    #[test]
    fn each_mode_is_cxors_formula() {
        for mode in Mode::ALL {
            for a in POINTS {
                for b in POINTS {
                    assert_eq!(mode.combine(a, b), surge(mode, a, b), "{mode:?} at {a}, {b}");
                }
            }
        }
    }

    /// Continuous XOR by hand: where the two agree in sign it is the negative of the smaller in
    /// size, where they differ the smaller in size, as XOR's truth table is with signs for bits.
    #[test]
    fn continuous_xor_is_xor_of_signs() {
        let m = Mode::Cxor43_0;
        assert_eq!(m.combine(0.5, 0.8), -0.5);
        assert_eq!(m.combine(-0.5, -0.8), -0.5);
        assert_eq!(m.combine(0.5, -0.8), 0.5);
        assert_eq!(m.combine(-0.3, 0.9), 0.3);
    }

    /// Every mode but ring is scale invariant: both inputs twice as big, the output twice as big.
    #[test]
    fn the_silm_modes_scale_with_their_inputs() {
        for mode in Mode::ALL.into_iter().skip(1) {
            for a in POINTS {
                for b in POINTS {
                    let once = mode.combine(a, b);
                    let twice = mode.combine(2.0 * a, 2.0 * b);
                    assert!((twice - 2.0 * once).abs() < 1e-6, "{mode:?} at {a}, {b}");
                }
            }
        }
        assert_eq!(Mode::Ring.combine(1.0, 1.0) * 4.0, Mode::Ring.combine(2.0, 2.0));
    }

    /// The level moves in a line across each block of 64 to its new value, its first taken at once.
    #[test]
    fn the_level_moves_in_a_line_across_a_block() {
        let mut c = Combinator::new(Mode::Ring);
        let mut out = Vec::new();
        for block in 0..2 {
            for _ in 0..BLOCK_OS {
                if c.at_block_start() {
                    c.begin_block(if block == 0 { 0.5 } else { 1.0 });
                }
                out.push(c.next([1.0, 1.0], [1.0, -1.0]));
            }
        }
        assert!(out[..64].iter().all(|o| o[0] == 0.5 && o[1] == -0.5));
        assert!((out[64][0] - (0.5 + 0.5 / 64.0)).abs() < 1e-6);
        assert!((out[96][0] - (0.5 + 0.5 * 33.0 / 64.0)).abs() < 1e-6);
        assert_eq!(out[127][0], 1.0);
    }
}

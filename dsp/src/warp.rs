//! Warping a phase before a wave is read at it, as Vital's phase distortions do.
//!
//! Each warp takes where a wave would be read and gives where it is read instead, and how loud;
//! reference/vital-oscillator.md, section 4.1, has Vital's code for each, which these follow. In
//! what follows, u is the phase as a share of its cycle, from 0 to 1; s is the same phase from
//! -0.5 to 0.5, 0 at the cycle's start; d is the warp's own phase offset; and a is the amount,
//! from 0 to 1.

use crate::oscillator::{CYCLE, Phase, sin_of_phase};
use crate::pitch;

/// Which warp.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PhaseWarp {
    /// The phase as it is.
    #[default]
    None,
    /// The wave played m times a cycle and started again at each, m from 1/16 to 16 as a goes
    /// from 0 to 1, 1 at a half: `frac(m (u - 0.5) + 0.5)`.
    Sync,
    /// As sync, the wave faded in and out over the cycle by sin(pi u), so that it starts again
    /// at silence.
    Formant,
    /// The phase in q steps a cycle, q from about 2^28, none to hear, at a of 0 to 2 at 1:
    /// `(round(s q + d) - d) / q`.
    Quantize,
    /// The phase bent by a cubic: towards the cycle's end at a of 0, straight at a half, and
    /// towards its start at 1.
    Bend,
    /// The quarter of the cycle moved to k / 4, k from 0.05 at a of 0 to 1.95 at 1, straight at
    /// a half; the phase is two straight lines either side.
    Squeeze,
    /// The whole wave played in the middle 1 - a of the cycle, round its start, and silence for
    /// the rest.
    PulseWidth,
}

impl PhaseWarp {
    /// The amount at which the warp leaves the phase as it is.
    pub fn neutral(self) -> f32 {
        match self {
            Self::None | Self::Quantize | Self::PulseWidth => 0.0,
            Self::Sync | Self::Formant | Self::Bend | Self::Squeeze => 0.5,
        }
    }
}

/// A warp at an amount, with what the amount comes to worked out once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warp {
    warp: PhaseWarp,
    /// Sync's m, quantize's q, bend's a, squeeze's k, or pulse width's 1 / (1 - a).
    value: f64,
}

/// A phase as a share of its cycle, from 0 up to 1.
fn unsigned(phase: Phase) -> f64 {
    (phase >> 11) as f64 * (2048.0 / CYCLE)
}

/// A phase as a share of its cycle, from -0.5 up to 0.5.
fn signed(phase: Phase) -> f64 {
    phase as i64 as f64 / CYCLE
}

/// A share of a cycle as a phase, wrapped round.
fn phase(share: f64) -> Phase {
    let within = share - (share + 0.5).floor();
    (within * CYCLE) as i64 as Phase
}

impl Warp {
    /// `warp` at `amount`, which is kept from 0 to 1.
    pub fn new(warp: PhaseWarp, amount: f32) -> Self {
        let a = f64::from(amount.clamp(0.0, 1.0));
        let value = match warp {
            PhaseWarp::None => 1.0,
            PhaseWarp::Sync | PhaseWarp::Formant => {
                pitch::semitones_from(1.0, 12.0 * (8.0 * a - 4.0))
            }
            PhaseWarp::Quantize => {
                let rough = (1.0 - a) * (1.0 - a) * (1.0 - a);
                pitch::semitones_from(1.0, 12.0 * (0.85 * 32.0 * rough + 1.0))
            }
            PhaseWarp::Bend => a,
            PhaseWarp::Squeeze => 0.05 + 1.9 * a,
            PhaseWarp::PulseWidth => 1.0 / (1.0 - a).max(1.0 / CYCLE),
        };
        Self { warp, value }
    }

    /// How many times faster the wave goes past a point than the phase does, at most: what the
    /// harmonics kept must be divided by so that the warped wave does not fold back. Only sync and
    /// formant are allowed for, as in Vital; the rest have corners of their own that no limit on
    /// the wave takes away.
    pub fn speed(&self) -> f64 {
        match self.warp {
            PhaseWarp::Sync | PhaseWarp::Formant => self.value,
            _ => 1.0,
        }
    }

    /// Where to read the wave instead of at `at`, and how loud, given the warp's phase offset.
    #[inline]
    pub fn apply(&self, at: Phase, offset: Phase) -> (Phase, f32) {
        match self.warp {
            PhaseWarp::None => (at, 1.0),
            PhaseWarp::Sync | PhaseWarp::Formant => {
                let m = self.value;
                let synced = phase(m * (unsigned(at) - 0.5) + 0.5).wrapping_add(offset);
                let window = if self.warp == PhaseWarp::Formant {
                    // sin(pi u) is the sine of half the phase.
                    sin_of_phase(at >> 1)
                } else {
                    1.0
                };
                (synced, window)
            }
            PhaseWarp::Quantize => {
                let (q, d) = (self.value, signed(offset));
                let stepped = ((signed(at) * q + d).round_ties_even() - d) / q;
                (phase(stepped), 1.0)
            }
            PhaseWarp::Bend => {
                let a = self.value;
                let o = 2.0 * (a - a * a);
                let x = signed(at.wrapping_sub(offset)) + 0.5;
                let (x2, x3) = (x * x, x * x * x);
                let bent = x3 + (3.0 * a + o) * (x2 - x3) + (3.0 * a - o) * (x - 2.0 * x2 + x3);
                (phase(bent - 0.5).wrapping_add(offset), 1.0)
            }
            PhaseWarp::Squeeze => {
                let k = self.value;
                let f = signed(at.wrapping_sub(offset));
                let size = f.abs();
                let squeezed = if size <= k / 4.0 {
                    size / k
                } else {
                    0.5 - (0.5 - size) / (2.0 - k)
                };
                (phase(squeezed.copysign(f)).wrapping_add(offset), 1.0)
            }
            PhaseWarp::PulseWidth => {
                let v = signed(at) * self.value;
                if v.abs() >= 0.5 {
                    (at, 0.0)
                } else {
                    (phase(v).wrapping_add(offset), 1.0)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oscillator::phase_of_cycles;

    fn warped(warp: PhaseWarp, amount: f32, u: f64) -> (f64, f32) {
        let (at, loud) = Warp::new(warp, amount).apply(phase_of_cycles(u), 0);
        (unsigned(at), loud)
    }

    fn close(a: f64, b: f64) -> bool {
        let apart = (a - b).abs();
        apart.min(1.0 - apart) < 1e-9
    }

    #[test]
    fn every_warp_is_straight_at_its_neutral_amount() {
        for warp in [
            PhaseWarp::None,
            PhaseWarp::Sync,
            PhaseWarp::Quantize,
            PhaseWarp::Bend,
            PhaseWarp::Squeeze,
            PhaseWarp::PulseWidth,
        ] {
            for n in 0..200 {
                let u = n as f64 / 200.0 + 0.001_3;
                let (at, loud) = warped(warp, warp.neutral(), u);
                // Quantize at nothing still has 2^28 steps a cycle.
                assert!(
                    close(at, u) || (warp == PhaseWarp::Quantize && (at - u).abs() < 1e-7),
                    "{warp:?} at {u}: {at}"
                );
                assert_eq!(loud, 1.0);
            }
        }
    }

    #[test]
    fn sync_at_most_plays_the_wave_sixteen_times_a_cycle() {
        let (at, _) = warped(PhaseWarp::Sync, 1.0, 0.5 + 1.0 / 64.0);
        // A 64th of a cycle past the middle, sixteen times as fast, is a quarter past the middle.
        assert!(close(at, 0.5 + 0.25), "{at}");
        assert_eq!(Warp::new(PhaseWarp::Sync, 1.0).speed(), 16.0);
    }

    #[test]
    fn formant_is_silent_where_the_cycle_starts_again() {
        let (_, start) = warped(PhaseWarp::Formant, 0.8, 0.0);
        let (_, middle) = warped(PhaseWarp::Formant, 0.8, 0.5);
        assert!(start.abs() < 1e-6, "{start}");
        assert!((middle - 1.0).abs() < 1e-6, "{middle}");
    }

    #[test]
    fn quantize_at_most_is_two_steps() {
        let mut seen: Vec<u64> = (0..100)
            .map(|n| (warped(PhaseWarp::Quantize, 1.0, n as f64 / 100.0).0 * 1e6).round() as u64)
            .collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 2, "{seen:?}");
    }

    #[test]
    fn bend_goes_through_the_middle_and_leans_as_it_is_told() {
        // At a of 0 it is x cubed about the cycle's middle, so a quarter of the way from the
        // middle is behind where it would be.
        let (at, _) = warped(PhaseWarp::Bend, 0.0, 0.25);
        let x = 0.75_f64;
        assert!(close(at, x * x * x - 0.5), "{at}");
        let (at, _) = warped(PhaseWarp::Bend, 1.0, 0.25);
        assert!(close(at, 1.0 - (1.0 - x).powi(3) - 0.5), "{at}");
    }

    #[test]
    fn squeeze_moves_the_quarter() {
        // At its least, k is 0.05, so a hundredth of a cycle, under k / 4, is read at 0.2.
        let (at, _) = warped(PhaseWarp::Squeeze, 0.0, 0.01);
        assert!(close(at, 0.01 / 0.05), "{at}");
    }

    #[test]
    fn pulse_width_is_silent_outside_its_pulse() {
        // At a of 0.75 the wave plays in the quarter of the cycle round its start.
        let (at, loud) = warped(PhaseWarp::PulseWidth, 0.75, 0.1);
        assert!(close(at, 0.4), "{at}");
        assert_eq!(loud, 1.0);
        let (_, loud) = warped(PhaseWarp::PulseWidth, 0.75, 0.2);
        assert_eq!(loud, 0.0);
        let (_, loud) = warped(PhaseWarp::PulseWidth, 0.75, 0.9);
        assert_eq!(loud, 1.0);
    }

    #[test]
    fn the_offset_moves_where_the_warp_sits() {
        // Bend about a point a quarter of a cycle on is bend about nothing, a quarter on.
        let warp = Warp::new(PhaseWarp::Bend, 0.2);
        let quarter = phase_of_cycles(0.25);
        for n in 0..50 {
            let u = n as f64 / 50.0;
            let (moved, _) = warp.apply(phase_of_cycles(u).wrapping_add(quarter), quarter);
            let (plain, _) = warp.apply(phase_of_cycles(u), 0);
            assert!(close(unsigned(moved), unsigned(plain) + 0.25), "at {u}");
        }
    }
}

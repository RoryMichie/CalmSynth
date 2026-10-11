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
    /// Serum's bend (reference/serum-warps.md): each half of the cycle bent by the curve
    /// x / (x + k (x - 1)), x the share of the half gone, k = 1 - 1 / a in the first half and
    /// 1 - 1 / (1 - a) in the second; straight at a half.
    HalfCurves,
    /// Serum's asym: the cycle's middle moved to a, the phase two straight lines either side;
    /// straight at a half.
    Midpoint,
    /// Serum's mirror: the phase folded into 0 to 1 and back over the cycle, so that the wave is
    /// played forwards and then backwards, its middle moved to a.
    Mirror,
    /// Serum's pulse width: the whole wave played in the first 1 - a of the cycle, the rest held
    /// at the wave's start.
    FrontPulse,
    /// Serum's quantize: the phase in n = 1022 (1 - a) + 2 steps a cycle, from 1024 at 0 to 2 at 1,
    /// each step read at its own start rounded to the nearest.
    Steps,
    /// Serum's flip: the wave turned upside down over part of the cycle, the phase as it is. With
    /// b = 2a: below 1, before b; from 1, after b - 1; none at 0 and at 1, the whole at a half.
    Flip,
    /// Serum's sync (reference/serum-warps.md, section 5): the wave played m = 1 + 15 a^3 times a
    /// cycle, from once at 0 to 16 times at 1, and started again at the cycle's start, `frac(m u)`.
    SyncAtStart,
    /// As sync at start, the wave faded in over the cycle's first quarter by sin(2 pi u) and out
    /// over its last, whole between: Serum's Sync 1/2 Win.
    SyncTapered,
    /// As sync at start, the wave faded in and out over the whole cycle by sin(pi u): Serum's Sync
    /// Window.
    SyncWindowed,
    /// The phase through the oscillator's own drawn curve R over n parts of the cycle, the last of
    /// two or more mirrored, the curve mixed with a straight line by the amount within each
    /// part: Serum's Remap 1 to 4 (reference/serum-warps.md), whose straight curve plays the wave
    /// n times a cycle at any amount. The curve is the oscillator's; [`remap`] reads it.
    Remap(u8),
}

impl PhaseWarp {
    /// The amount at which the warp leaves the phase as it is.
    pub fn neutral(self) -> f32 {
        match self {
            Self::None | Self::Quantize | Self::PulseWidth | Self::FrontPulse | Self::Steps | Self::Flip => 0.0,
            Self::SyncAtStart | Self::SyncTapered | Self::SyncWindowed | Self::Remap(_) => 0.0,
            Self::Sync | Self::Formant | Self::Bend | Self::Squeeze | Self::HalfCurves | Self::Midpoint | Self::Mirror => 0.5,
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

/// Serum's asym: the phase p, 0 to 1, with the cycle's middle moved to a.
fn midpoint(p: f64, a: f64) -> f64 {
    if p < a { 0.5 * p / a } else { 0.5 + 0.5 * (p - a) / (1.0 - a) }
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
            PhaseWarp::HalfCurves | PhaseWarp::Midpoint | PhaseWarp::Mirror => a.clamp(1e-6, 1.0 - 1e-6),
            PhaseWarp::FrontPulse => (1.0 - a).max(1e-9),
            PhaseWarp::Steps => 1022.0 * (1.0 - a) + 2.0,
            PhaseWarp::Flip => 2.0 * a,
            PhaseWarp::SyncAtStart | PhaseWarp::SyncTapered | PhaseWarp::SyncWindowed => 1.0 + 15.0 * a * a * a,
            PhaseWarp::Remap(_) => a,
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
            PhaseWarp::SyncAtStart | PhaseWarp::SyncTapered | PhaseWarp::SyncWindowed => self.value,
            // A straight curve plays the wave n times a cycle; a drawn one may go faster.
            PhaseWarp::Remap(n) => f64::from(n.max(1)),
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
            PhaseWarp::HalfCurves => {
                let a = self.value;
                let p = unsigned(at.wrapping_sub(offset));
                let curve = |x: f64, k: f64| {
                    let d = x + k * (x - 1.0);
                    if d.abs() < 1e-12 { 0.0 } else { x / d }
                };
                let bent = if p < 0.5 {
                    0.5 * curve(2.0 * p, 1.0 - 1.0 / a)
                } else {
                    0.5 + 0.5 * curve(2.0 * (p - 0.5), 1.0 - 1.0 / (1.0 - a))
                };
                (phase(bent).wrapping_add(offset), 1.0)
            }
            PhaseWarp::Midpoint => {
                let p = unsigned(at.wrapping_sub(offset));
                (phase(midpoint(p, self.value)).wrapping_add(offset), 1.0)
            }
            PhaseWarp::Mirror => {
                let p = unsigned(at.wrapping_sub(offset));
                let folded = 2.0 * p.min(1.0 - p);
                (phase(midpoint(folded, self.value)).wrapping_add(offset), 1.0)
            }
            PhaseWarp::FrontPulse => {
                let p = unsigned(at.wrapping_sub(offset));
                let pulsed = if p < self.value { p / self.value } else { 0.0 };
                (phase(pulsed).wrapping_add(offset), 1.0)
            }
            PhaseWarp::Steps => {
                let n = self.value;
                let p = unsigned(at.wrapping_sub(offset));
                (phase((n * p + 0.5).floor() / n).wrapping_add(offset), 1.0)
            }
            PhaseWarp::Flip => {
                let (b, p) = (self.value, unsigned(at.wrapping_sub(offset)));
                let flipped = if b < 1.0 { p < b } else { p > b - 1.0 };
                (at, if flipped { -1.0 } else { 1.0 })
            }
            PhaseWarp::SyncAtStart | PhaseWarp::SyncTapered | PhaseWarp::SyncWindowed => {
                let u = unsigned(at);
                let synced = phase(self.value * u).wrapping_add(offset);
                // sin(2 pi u) is the sine of the phase, and sin(pi u) of half of it.
                let window = match self.warp {
                    PhaseWarp::SyncTapered if u < 0.25 => sin_of_phase(at),
                    PhaseWarp::SyncTapered if u > 0.75 => -sin_of_phase(at),
                    PhaseWarp::SyncWindowed => sin_of_phase(at >> 1),
                    _ => 1.0,
                };
                (synced, window)
            }
            // The curve is the oscillator's: [`remap`] reads it before the wave is read.
            PhaseWarp::Remap(_) => (at, 1.0),
        }
    }

    /// The amount, for a remap.
    pub fn amount(&self) -> f64 {
        self.value
    }
}

/// Where a remap of `n` parts reads the wave at the phase `at`, the warp's offset `offset`: within
/// each part, at x from 0 to 1 of it, the curve `table` (its values at evenly spaced places from 0
/// to 1) mixed with x by `amount`, b(x) = a R(x) + (1 - a) x; the last of two or more parts
/// mirrored, 1 - b(1 - x), so that the parts join.
#[inline]
pub fn remap(table: &[f32], n: u8, amount: f64, at: Phase, offset: Phase) -> Phase {
    let p = unsigned(at.wrapping_sub(offset));
    let n = f64::from(n.max(1));
    let part = (n * p).floor().min(n - 1.0);
    let x = n * p - part;
    let mixed = |x: f64| {
        let x = x.clamp(0.0, 1.0);
        let along = x * (table.len() - 1) as f64;
        let i = (along as usize).min(table.len() - 2);
        let f = along - i as f64;
        let curve = f64::from(table[i]) + (f64::from(table[i + 1]) - f64::from(table[i])) * f;
        amount * curve + (1.0 - amount) * x
    };
    // The last of two or more parts mirrored, so that the parts join; one part is the curve.
    let read = if n < 2.0 || part < n - 1.0 { mixed(x) } else { 1.0 - mixed(1.0 - x) };
    phase(read).wrapping_add(offset)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oscillator::phase_of_cycles;

    #[test]
    fn a_straight_remap_plays_the_wave_n_times_and_a_drawn_one_bends_it() {
        let straight = [0.0, 0.5, 1.0];
        let at = |n: u8, amount: f64, u: f64| unsigned(remap(&straight, n, amount, phase_of_cycles(u), 0));
        assert!(close(at(1, 1.0, 0.3), 0.3));
        assert!(close(at(2, 1.0, 0.3), 0.6));
        assert!(close(at(2, 1.0, 0.8), 0.6));
        assert!(close(at(4, 1.0, 0.9), 0.6));
        // A straight curve is n times a cycle at any amount, as Serum's.
        assert!(close(at(2, 0.25, 0.3), 0.6));
        // A square curve, the wave read at u^2, half of it at a half.
        let square: Vec<f32> = (0..=64).map(|i| (i as f32 / 64.0).powi(2)).collect();
        assert!((unsigned(remap(&square, 1, 1.0, phase_of_cycles(0.5), 0)) - 0.25).abs() < 1e-3);
        assert!((unsigned(remap(&square, 1, 0.5, phase_of_cycles(0.5), 0)) - 0.375).abs() < 1e-3);
    }

    #[test]
    fn serums_syncs_start_again_at_the_cycle_s_start_and_window_it() {
        // At 1, sixteen times a cycle: 0.1 of the cycle is 1.6 of the wave.
        assert!(close(warped(PhaseWarp::SyncAtStart, 1.0, 0.1).0, 0.6));
        assert!(close(warped(PhaseWarp::SyncAtStart, 0.0, 0.3).0, 0.3));
        // 1 + 15 / 8 at a half.
        assert!(close(warped(PhaseWarp::SyncAtStart, 0.5, 0.2).0, (2.875f64 * 0.2).fract()));
        let near = |a: f32, b: f64| (f64::from(a) - b).abs() < 1e-4;
        assert!(near(warped(PhaseWarp::SyncAtStart, 0.5, 0.1).1, 1.0));
        assert!(near(warped(PhaseWarp::SyncTapered, 0.5, 0.125).1, std::f64::consts::FRAC_1_SQRT_2));
        assert!(near(warped(PhaseWarp::SyncTapered, 0.5, 0.5).1, 1.0));
        assert!(near(warped(PhaseWarp::SyncTapered, 0.5, 0.875).1, std::f64::consts::FRAC_1_SQRT_2));
        assert!(near(warped(PhaseWarp::SyncWindowed, 0.5, 0.125).1, (std::f64::consts::PI / 8.0).sin()));
        assert!(near(warped(PhaseWarp::SyncWindowed, 0.5, 0.5).1, 1.0));
    }

    fn warped(warp: PhaseWarp, amount: f32, u: f64) -> (f64, f32) {
        let (at, loud) = Warp::new(warp, amount).apply(phase_of_cycles(u), 0);
        (unsigned(at), loud)
    }

    fn close(a: f64, b: f64) -> bool {
        let apart = (a - b).abs();
        apart.min(1.0 - apart) < 1e-9
    }

    #[test]
    fn serum_s_warps_put_the_phase_where_its_code_does() {
        // Bend: at a = 0.3 a quarter of the way is x = 0.5 through the first half, bent by
        // k = 1 - 1/0.3: 0.5 * 0.5 / (0.5 + k (0.5 - 1)) = 0.25 / (0.5 + 1.1667) = 0.15.
        let (at, _) = warped(PhaseWarp::HalfCurves, 0.3, 0.25);
        assert!((at - 0.15).abs() < 1e-6, "{at}");
        // Asym: the middle at a.
        assert!((warped(PhaseWarp::Midpoint, 0.2, 0.1).0 - 0.25).abs() < 1e-6);
        assert!((warped(PhaseWarp::Midpoint, 0.2, 0.6).0 - 0.75).abs() < 1e-6);
        // Mirror: forwards to the middle of the cycle and back.
        assert!(close(warped(PhaseWarp::Mirror, 0.5, 0.25).0, 0.5));
        assert!(close(warped(PhaseWarp::Mirror, 0.5, 0.75).0, 0.5));
        assert!(close(warped(PhaseWarp::Mirror, 0.5, 0.4999999).0, 0.9999998));
        // Pulse width: the wave in the first half, then held at its start.
        assert!(close(warped(PhaseWarp::FrontPulse, 0.5, 0.25).0, 0.5));
        assert!(close(warped(PhaseWarp::FrontPulse, 0.5, 0.75).0, 0.0));
        // Flip: the first quarter turned over at an eighth, the last quarter at seven eighths.
        assert_eq!(warped(PhaseWarp::Flip, 0.125, 0.2).1, -1.0);
        assert_eq!(warped(PhaseWarp::Flip, 0.125, 0.3).1, 1.0);
        assert_eq!(warped(PhaseWarp::Flip, 0.875, 0.7).1, 1.0);
        assert_eq!(warped(PhaseWarp::Flip, 0.875, 0.8).1, -1.0);
        // Quantize: two steps at 1, read at 0 and at a half.
        assert!(close(warped(PhaseWarp::Steps, 1.0, 0.2).0, 0.0));
        assert!(close(warped(PhaseWarp::Steps, 1.0, 0.3).0, 0.5));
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
            PhaseWarp::HalfCurves,
            PhaseWarp::Midpoint,
            PhaseWarp::FrontPulse,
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

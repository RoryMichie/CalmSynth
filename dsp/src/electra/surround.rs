//! Electra X's Surround (its effect 21), Surround 2 (67), and Stereo Widener (68), measured from a
//! sine panned hard to each side and to the middle (work/electra fxmat.py, sur2.py).
//!
//! - Surround: the two sides summed, then set around a square by the first control: at 0 the
//!   left as is and the right turned over, at a quarter the left alone, at a half both, at three
//!   quarters the right alone, at 1 the left turned over; straight between.
//! - Surround 2: the two sides summed, then turned around the middle at 0.035 Hz plus 11.48 Hz
//!   times the square of the first control: the middle swings as a triangle 0.444 either way and
//!   the sides 0.666 either way, a quarter turn behind.
//! - Stereo Widener: the middle kept and the sides raised up to the first control's half, then
//!   the middle let go and the sides kept: at 0 mono, at a half as it was, at 1 the sides alone.
//!
//! The other controls do nothing; each mix crossfades from the dry sound.
//!
//! Tested below and in testing/tests/electra.rs.

/// How the surround sets the sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Still,
    Turning,
    Widener,
}

pub const TURN_SLOWEST: f32 = 0.035;
pub const TURN_SPAN: f32 = 11.48;
pub const TURN_MIDDLE: f32 = 0.444;
pub const TURN_SIDES: f32 = 0.666;

/// Surround 2's turns a second by its first control.
pub fn turn_rate(control: f32) -> f32 {
    let c = control.clamp(0.0, 1.0);
    TURN_SLOWEST + TURN_SPAN * c * c
}

/// Surround's left and right shares of the summed sound at `position` (0 to 1).
pub fn still_gains(position: f32) -> [f32; 2] {
    let p = position.clamp(0.0, 1.0) * 4.0;
    if p < 2.0 { [1.0, p - 1.0] } else { [3.0 - p, 1.0] }
}

/// A triangle from -1 to 1 by its phase in turns, rising through 0 at a phase of 0.
fn triangle(phase: f32) -> f32 {
    let p = phase - libm::floorf(phase);
    if p < 0.25 {
        4.0 * p
    } else if p < 0.75 {
        2.0 - 4.0 * p
    } else {
        4.0 * p - 4.0
    }
}

/// Electra's Surround, Surround 2, and Stereo Widener, stereo.
#[derive(Clone, Debug)]
pub struct Surround {
    rate: f32,
    phase: f32,
}

impl Surround {
    pub fn new(rate: f32) -> Self {
        Self { rate, phase: 0.0 }
    }

    pub fn clear(&mut self) {
        self.phase = 0.0;
    }

    /// One frame: `amount` is the first control (Surround's place, Stereo Widener's width), `turn`
    /// Surround 2's turns a second.
    pub fn next(&mut self, x: [f32; 2], kind: Kind, amount: f32, turn: f32, mix: f32) -> [f32; 2] {
        let wet = match kind {
            Kind::Still => {
                let sum = x[0] + x[1];
                let [l, r] = still_gains(amount);
                [sum * l, sum * r]
            }
            Kind::Turning => {
                let sum = x[0] + x[1];
                self.phase += turn.max(0.0) / self.rate;
                self.phase -= libm::floorf(self.phase);
                let middle = TURN_MIDDLE * triangle(self.phase);
                let sides = TURN_SIDES * triangle(self.phase + 0.25);
                [sum * (middle + sides), sum * (middle - sides)]
            }
            Kind::Widener => {
                let a = amount.clamp(0.0, 1.0);
                let middle = (x[0] + x[1]) * 0.5 * (2.0 - 2.0 * a).min(1.0);
                let sides = (x[0] - x[1]) * 0.5 * (2.0 * a).min(1.0);
                [middle + sides, middle - sides]
            }
        };
        let m = mix.clamp(0.0, 1.0);
        [x[0] + m * (wet[0] - x[0]), x[1] + m * (wet[1] - x[1])]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn electra_surround_sets_the_sum_around_a_square() {
        // Measured: the summed sound's shares at 0, 1/8, 1/4, 1/2, 3/4, 1.
        for (p, want) in [(0.0, [1.0, -1.0]), (0.125, [1.0, -0.5]), (0.25, [1.0, 0.0]), (0.5, [1.0, 1.0]), (0.75, [0.0, 1.0]), (1.0, [-1.0, 1.0])] {
            let got = still_gains(p);
            assert!((got[0] - want[0]).abs() < 1e-6 && (got[1] - want[1]).abs() < 1e-6, "{p}: {got:?}");
        }
    }

    #[test]
    fn electra_widener_takes_mono_to_sides() {
        let mut s = Surround::new(48000.0);
        assert_eq!(s.next([0.5, 0.5], Kind::Widener, 1.0, 0.0, 1.0), [0.0, 0.0]);
        assert_eq!(s.next([1.0, 0.0], Kind::Widener, 0.5, 0.0, 1.0), [1.0, 0.0]);
        assert_eq!(s.next([1.0, 0.0], Kind::Widener, 0.0, 0.0, 1.0), [0.5, 0.5]);
    }

    #[test]
    fn electra_surround_2_turns_at_its_rate() {
        assert!((turn_rate(0.25) - 0.7525).abs() < 0.01);
        assert!((turn_rate(1.0) - 11.515).abs() < 0.01);
        let mut s = Surround::new(1000.0);
        let mut peak = [0.0f32; 2];
        for _ in 0..1000 {
            let [l, r] = s.next([0.5, 0.5], Kind::Turning, 0.0, 1.0, 1.0);
            peak = [peak[0].max((l + r).abs() / 2.0), peak[1].max((l - r).abs() / 2.0)];
        }
        assert!((peak[0] - TURN_MIDDLE).abs() < 0.01 && (peak[1] - TURN_SIDES).abs() < 0.01, "{peak:?}");
    }
}

//! Electra X's Trance Gate (its effect 17), measured on a held saw (E:/pypy/electra-work/tg*.py):
//!
//! - The first control picks one of 22 patterns of 32 steps (gate_tables.rs), each step a level
//!   of 0, 0.15, 0.7, or 1.
//! - The second picks the step: a sixteenth, a triplet sixteenth, a thirty-second, a triplet
//!   thirty-second, or a sixty-fourth, by each fifth of it.
//! - The steps follow the song: at beat b, with s steps a beat, the step played is
//!   floor(s b) + s - 4, on by the pattern's shift for each quarter of the fourth control past the
//!   first (0.25 is still the first quarter).
//! - The third smooths it: the gate moves ahead of its steps by up to 24 ms and glides to each
//!   level by a one-pole lag of up to 23 ms, both in seconds at any rate (SMOOTHING).
//! - The sound is times 1 - mix + mix times the gate.
//!
//! Tested below and in testing/tests/electra.rs.

use super::gate_tables::{PATTERNS, SMOOTHING};

/// Steps a beat by each fifth of the second control.
pub const STEPS_A_BEAT: [f64; 5] = [4.0, 6.0, 8.0, 12.0, 16.0];

/// The pattern the first control picks.
pub fn pattern(control: f32) -> usize {
    let v = control.clamp(0.0, 1.0) * 128.0;
    PATTERNS.iter().rposition(|p| p.0 <= v).unwrap_or(0)
}

/// Steps a beat by the second control.
pub fn steps_a_beat(control: f32) -> f64 {
    STEPS_A_BEAT[((control.clamp(0.0, 1.0) * 5.0) as usize).min(4)]
}

/// Which quarter of the fourth control, 0 to 3, the first holding 0 to 0.25.
pub fn quarter(control: f32) -> usize {
    (libm::ceilf(control.clamp(0.0, 1.0) * 4.0) as usize).saturating_sub(1).min(3)
}

/// The lead and the lag's time constant, in seconds, by the third control.
pub fn smoothing(control: f32) -> (f32, f32) {
    let v = control.clamp(0.0, 1.0) * 16.0;
    let i = (v as usize).min(15);
    let f = v - i as f32;
    let (a, b) = (SMOOTHING[i], SMOOTHING[i + 1]);
    (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)
}

/// The level of the step played at `beats` of the song.
pub fn level(beats: f64, pattern_control: f32, rate_control: f32, shift_control: f32) -> f32 {
    let (_, shift, steps) = PATTERNS[pattern(pattern_control)];
    let s = steps_a_beat(rate_control);
    let step = libm::floor(beats * s) as i64 + s as i64 - 4 + (quarter(shift_control) * shift) as i64;
    steps[step.rem_euclid(32) as usize]
}

/// Electra's Trance Gate: the glide it is at.
#[derive(Clone, Copy, Debug)]
pub struct Gate {
    rate: f32,
    gate: f32,
    started: bool,
}

impl Gate {
    pub fn new(rate: f32) -> Self {
        Self { rate, gate: 1.0, started: false }
    }

    pub fn clear(&mut self) {
        self.started = false;
    }

    /// The gain at `beats` of the song, `beats_a_second` its pace, by the controls, for mix.
    pub fn next(&mut self, beats: f64, beats_a_second: f64, controls: [f32; 4], mix: f32) -> f32 {
        let [pattern_control, rate_control, smooth, shift] = controls;
        let (lead, lag) = smoothing(smooth);
        let target = level(beats + f64::from(lead) * beats_a_second, pattern_control, rate_control, shift);
        if !self.started {
            // Electra's gate begins at its first step's level.
            self.gate = target;
            self.started = true;
        }
        self.gate += (target - self.gate) * (1.0 - libm::expf(-1.0 / (lag * self.rate)));
        let m = mix.clamp(0.0, 1.0);
        1.0 - m + m * self.gate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_first_pattern_is_on_and_off_by_the_sixteenth() {
        // Electra, at 120 a minute from the song's start: on for 0.125 s, off for 0.125 s.
        let mut g = Gate::new(8000.0);
        let at = |g: &mut Gate, t: f64| {
            let mut v = 0.0;
            for n in 0..((t * 8000.0) as usize) {
                v = g.next(n as f64 / 4000.0, 2.0, [0.0, 0.0, 0.0, 0.0], 1.0);
            }
            v
        };
        assert!(at(&mut g, 0.06) > 0.99);
        g.clear();
        assert!(at(&mut g, 0.19) < 0.01);
    }

    #[test]
    fn the_controls_pick_as_electras_do() {
        assert_eq!(pattern(0.0), 0);
        assert_eq!(pattern(30.0 / 128.0), 5);
        assert_eq!(pattern(1.0), 21);
        assert_eq!(steps_a_beat(0.525), 8.0);
        assert_eq!(quarter(0.25), 0);
        assert_eq!(quarter(0.5), 1);
        assert_eq!(quarter(1.0), 3);
    }
}

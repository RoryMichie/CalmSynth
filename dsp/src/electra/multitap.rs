//! Electra X's Multitap (its effect 9), measured from a click (E:/pypy/electra-work/mt1.py, mt2.py):
//!
//! - The time T is an eighth of a beat doubled for each fifth of the first control, up to two
//!   beats (beats).
//! - The third control picks one of 20 patterns (multitap_tables.rs): taps at each half of T, over
//!   four T, each side its own, which then repeat every four T.
//! - A tap at t is its pattern's weight times r to the t over T, and the whole times a level; r is
//!   about the square root of the feedback (the second control), never under 0.26 (FEEDBACK).
//! - Its fourth control near always sits in the middle, and is left out. The mix crossfades.
//!
//! Tested below and in testing/tests/electra.rs.

use super::multitap_tables::PATTERNS;

/// By the feedback control at 0, 1/16, 1/8, 1/4, 3/8, ... 1: r, and the level (measured).
const FEEDBACK: [(f32, f32, f32); 10] = [
    (0.0, 0.257, 0.23),
    (0.0625, 0.32, 0.33),
    (0.125, 0.38, 0.47),
    (0.25, 0.51, 0.61),
    (0.375, 0.623, 0.65),
    (0.5, 0.707, 0.67),
    (0.625, 0.793, 0.68),
    (0.75, 0.86, 0.69),
    (0.875, 0.932, 0.69),
    (1.0, 1.0, 0.69),
];

/// r and the level by the feedback control.
pub fn feedback(control: f32) -> (f32, f32) {
    let v = control.clamp(0.0, 1.0);
    let k = FEEDBACK.iter().rposition(|f| f.0 <= v).unwrap_or(0).min(FEEDBACK.len() - 2);
    let (a, b) = (FEEDBACK[k], FEEDBACK[k + 1]);
    let f = (v - a.0) / (b.0 - a.0);
    (a.1 + (b.1 - a.1) * f, a.2 + (b.2 - a.2) * f)
}

/// Multitap's time in beats by its first control.
pub fn beats(control: f32) -> f32 {
    0.125 * libm::exp2f(libm::floorf(5.0 * control.clamp(0.0, 1.0)).min(4.0))
}

/// The pattern the third control picks.
pub fn pattern(control: f32) -> usize {
    let v = control.clamp(0.0, 1.0) * 128.0;
    PATTERNS.iter().rposition(|p| p.0 <= v).unwrap_or(0)
}

/// Electra's Multitap, stereo.
#[derive(Clone, Debug)]
pub struct Multitap {
    rate: f32,
    lines: [Vec<f32>; 2],
    at: usize,
}

impl Multitap {
    /// A multitap whose time can be up to `longest` seconds.
    pub fn new(rate: f32, longest: f32) -> Self {
        let n = (rate * longest * 4.0) as usize + 4;
        Self { rate, lines: [vec![0.0; n], vec![0.0; n]], at: 0 }
    }

    /// The bytes `new` takes from the heap.
    pub fn bytes(rate: f32, longest: f32) -> usize {
        2 * 4 * ((rate * longest * 4.0) as usize + 4)
    }

    pub fn clear(&mut self) {
        for l in self.lines.iter_mut() {
            l.iter_mut().for_each(|s| *s = 0.0);
        }
    }

    /// The next sample of `x`, T `seconds`, the feedback and pattern controls, and mix.
    pub fn next(&mut self, x: [f32; 2], seconds: f32, feedback_control: f32, pattern_control: f32, mix: f32) -> [f32; 2] {
        let n = self.lines[0].len();
        let half = ((seconds * self.rate * 0.5).round() as usize).clamp(1, (n - 2) / 8);
        let (r, level) = feedback(feedback_control);
        let weights = PATTERNS[pattern(pattern_control)].1;
        let r_half = libm::sqrtf(r);
        let r4 = r * r * r * r;
        let m = mix.clamp(0.0, 1.0);
        let mut out = [0.0; 2];
        for s in 0..2 {
            let line = &self.lines[s];
            let back = |k: usize| line[(self.at + n - k) % n];
            // The line holds the sound and its repeats every four T: v = level x + r^4 v(t - 4T).
            let v = level * x[s] + r4 * back(8 * half);
            let mut wet = 0.0;
            let mut gain = 1.0;
            for k in 0..8 {
                let w = weights[s][k];
                if w > 0.0 {
                    let tap = if k == 0 { v } else { back(k * half) };
                    wet += w * gain * tap;
                }
                gain *= r_half;
            }
            self.lines[s][self.at] = v;
            out[s] = (1.0 - m) * x[s] + m * wet;
        }
        self.at = (self.at + 1) % n;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_pattern_has_electras_taps() {
        // Pattern of the third control at a half, full feedback, T = 0.01 s at 8 kHz: left taps at
        // 0, T/2 (half), 3T/2, 5T/2 (a quarter), 3T, 7T/2 (half), each 0.69 loud times its weight.
        let rate = 8000.0;
        let mut m = Multitap::new(rate, 0.1);
        let y: Vec<f32> = (0..400).map(|i| m.next(if i == 0 { [1.0; 2] } else { [0.0; 2] }, 0.01, 1.0, 0.5, 1.0)[0]).collect();
        let at = |k: usize| y[k * 40];
        assert!((at(0) - 0.69).abs() < 0.01);
        assert!((at(1) - 0.345).abs() < 0.01);
        assert!(at(2).abs() < 1e-6);
        assert!((at(3) - 0.69).abs() < 0.01);
        assert!((at(8) - 0.69).abs() < 0.01, "{}", at(8));
    }

    #[test]
    fn its_patterns_begin_where_electras_do() {
        assert_eq!(pattern(0.0), 0);
        assert_eq!(pattern(0.5), 9);
        assert_eq!(pattern(1.0), 19);
    }
}

//! Electra X's Hyper Unison (its effect 75), measured from clicks through it, each delayed copy
//! followed click by click (E:/pypy/electra-work/ch2.py).
//!
//! - From one to four voices a side by the second control (VOICES), each a copy of its side delayed
//!   by its own shortest time (SHORTEST) and a triangle above it. Each side's triangles run half a
//!   cycle from the other's, its own voices spread evenly over the cycle.
//! - The third control sets the triangle's rate, 0.45 Hz plus 3.6 Hz times it; the first how far
//!   the pitch swings: the delay's swing is 0.9 plus 7.7 times it, in ms Hz, over the rate.
//! - The fourth spreads each side's voices from both sides at 0 to its own at 1.
//! - The dry and voice levels fall as voices are added (LEVELS). The mix brings the voices in by
//!   its 0.65th power and takes the dry sound down to its level.
//!
//! Tested below and in testing/tests/electra.rs.

use super::chorus::Line;

pub const MOST: usize = 4;
/// Each side's voices' shortest delays in ms, by their count.
pub const SHORTEST: [[[f32; MOST]; 2]; MOST] = [
    [[15.2, 0.0, 0.0, 0.0], [12.0, 0.0, 0.0, 0.0]],
    [[9.0, 15.1, 0.0, 0.0], [7.9, 13.45, 0.0, 0.0]],
    [[9.0, 10.65, 15.1, 0.0], [7.85, 12.1, 13.45, 0.0]],
    [[3.17, 7.46, 9.1, 15.07], [1.6, 6.25, 10.57, 13.45]],
];
/// The dry level and each voice's by the count of voices.
pub const LEVELS: [[f32; 2]; MOST] = [[0.75, 0.73], [0.6, 0.55], [0.55, 0.48], [0.5, 0.42]];
pub const SLOWEST: f32 = 0.45;
pub const FASTER: f32 = 3.6;
pub const SWING: f32 = 0.9;
pub const DEEPER: f32 = 7.7;
const LONGEST: f32 = 0.016 + (SWING + DEEPER) / SLOWEST / 1000.0 + 0.002;

/// The voices a side by the second control.
pub fn voices(control: f32) -> usize {
    1 + ((control - 0.125).max(0.0) / 0.25) as usize
}

/// The triangle's rate in Hz by the third control.
pub fn rate(control: f32) -> f32 {
    SLOWEST + FASTER * control.clamp(0.0, 1.0)
}

fn length(rate: f32) -> usize {
    (rate * LONGEST) as usize + 8
}

/// Electra's Hyper Unison, stereo.
#[derive(Clone, Debug)]
pub struct Unison {
    rate: f32,
    phase: f32,
    lines: [Line; 2],
}

impl Unison {
    pub fn new(rate: f32) -> Self {
        let n = length(rate);
        Self { rate, phase: 0.0, lines: [Line::new(n), Line::new(n)] }
    }

    /// The bytes `new` takes from the heap.
    pub fn bytes(rate: f32) -> usize {
        2 * 4 * length(rate).max(8)
    }

    pub fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.phase = 0.0;
    }

    /// The next sample of `x` with `count` voices a side, the depth control, the rate in Hz, the
    /// width, and the mix.
    pub fn next(&mut self, x: [f32; 2], count: usize, depth: f32, hz: f32, width: f32, mix: f32) -> [f32; 2] {
        let count = count.clamp(1, MOST);
        let hz = hz.max(0.05);
        let swing = ((SWING + DEEPER * depth.clamp(0.0, 1.0)) / hz / 1000.0).min(LONGEST - 0.018);
        let [dry_level, level] = LEVELS[count - 1];
        let m = mix.clamp(0.0, 1.0);
        let wet = libm::powf(m, 0.65);
        let w = width.clamp(0.0, 1.0);
        let mut sums = [0.0; 2];
        for side in 0..2 {
            let mut sum = 0.0;
            for (v, shortest) in SHORTEST[count - 1][side][..count].iter().enumerate() {
                let p = (self.phase + 0.5 * side as f32 + v as f32 / count as f32) % 1.0;
                let tri = 1.0 - (2.0 * p - 1.0).abs();
                let back = (shortest / 1000.0 + swing * tri) * self.rate;
                sum += self.lines[side].read(back);
            }
            sums[side] = level * sum;
            self.lines[side].push(x[side]);
        }
        self.phase = (self.phase + hz / self.rate) % 1.0;
        let (own, other) = (0.5 * (1.0 + w), 0.5 * (1.0 - w));
        let dry = 1.0 - m + m * dry_level;
        [
            dry * x[0] + wet * (own * sums[0] + other * sums[1]),
            dry * x[1] + wet * (own * sums[1] + other * sums[0]),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_controls_step_through_the_voices() {
        assert_eq!([0.0, 0.25, 0.4, 0.5, 0.7, 0.9, 1.0].map(voices), [1, 1, 2, 2, 3, 4, 4]);
        // A click comes out with the dry sound and one copy a side at its voice's delay.
        let sr = 48_000.0;
        let mut u = Unison::new(sr);
        let y: Vec<[f32; 2]> = (0..2000).map(|n| u.next([if n == 0 { 1.0 } else { 0.0 }; 2], 1, 0.0, 4.05, 1.0, 1.0)).collect();
        assert!((y[0][0] - 0.75).abs() < 1e-3);
        let at = (15.2e-3 * sr) as usize;
        let near: f32 = y[at - 4..at + 16].iter().map(|s| s[0]).sum();
        assert!((near - 0.73).abs() < 0.05, "{near}");
    }
}

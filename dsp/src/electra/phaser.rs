//! Electra X's Phaser F (its effect 33), measured from a steady sawtooth through it, its response
//! fitted frame by frame (E:/pypy/electra-work/ph4.py to ph8.py): six first-order all-passes at
//! one corner, fed back around, mixed with the dry sound. Both sides alike.
//!
//! - The corner sweeps by a triangle in octaves, from its top down 7.7 octaves times the depth
//!   (the second control), at 1/16 Hz times 16 to the first control.
//! - The fourth control sets the feedback, from -0.82 to 0.65, and with it the top and the dry and
//!   wet shares (FOURTH); the third moves the top by 4 octaves either side of the middle.
//!
//! Phaser S (its effect 34, ph34.py) is the same six all-passes, the right side's triangle half a
//! cycle from the left's, its own dry, wet, feedback, and top by the fourth control (FOURTH_S),
//! which the third moves (THIRD_S), and 8 octaves of sweep at full depth. Its fits are looser than
//! Phaser F's.
//!
//! Phaser (its effect 13, p13s.py to p13u.py) has from 2 to 16 all-passes by its third control,
//! their corners spread evenly over 2.32 octaves about one that sweeps down from its top (CENTRES,
//! by the fourth control) by 5.8 octaves times the square of the second, at the flanger's rates
//! by the first. Half dry, half wet, no feedback, both sides alike.
//!
//! Tested below and in testing/tests/electra.rs.

use core::f32::consts::PI;

/// By the fourth control at 0, 1/4, ... 1: the dry share, the wet share, the feedback, and the
/// top in Hz (measured).
pub const FOURTH: [[f32; 4]; 5] = [
    [0.52, 0.43, -0.82, 14_400.0],
    [0.53, 0.46, -0.49, 14_100.0],
    [0.48, 0.52, -0.07, 14_100.0],
    [0.46, 0.48, 0.52, 7_700.0],
    [0.31, 0.58, 0.65, 3_300.0],
];

/// Phaser S's dry, wet, feedback, and top by its fourth control at 0, 1/4, ... 1, and how its third
/// at the same points moves them: added to the dry, wet, and feedback, and the top multiplied
/// (measured, each with the others at a half).
pub const FOURTH_S: [[f32; 4]; 5] = [
    [0.47, 0.43, -0.80, 12_900.0],
    [0.48, 0.46, -0.35, 16_200.0],
    [0.49, 0.47, 0.05, 16_300.0],
    [0.51, 0.53, 0.36, 8_150.0],
    [0.55, 0.69, 0.39, 3_340.0],
];
pub const THIRD_S: [[f32; 4]; 5] = [
    [-0.11, -0.09, 0.34, 1.27],
    [-0.02, -0.08, 0.11, 1.17],
    [0.0, 0.0, 0.0, 1.0],
    [-0.02, -0.13, 0.02, 0.99],
    [-0.02, -0.21, -0.42, 0.69],
];

/// The most all-passes a phaser has.
pub const MOST: usize = 16;
const STAGES: usize = 6;
/// Phaser's middle corner by its fourth control at 0, 1/4, ... 1, and how far its corners spread
/// in octaves (measured).
pub const CENTRES: [f32; 5] = [2055.0, 3894.0, 7342.0, 10_500.0, 14_596.0];
pub const SPREAD: f32 = 2.32;

/// Phaser's settings by its controls, as `settings` gives Phaser F's, and its count of all-passes.
pub fn settings_13(first: f32, second: f32, third: f32, fourth: f32) -> ([f32; 6], usize) {
    let at = fourth.clamp(0.0, 1.0) * 4.0;
    let k = (at.floor() as usize).min(3);
    let f = at - k as f32;
    let top = libm::expf(libm::logf(CENTRES[k]) * (1.0 - f) + libm::logf(CENTRES[k + 1]) * f);
    let second = second.clamp(0.0, 1.0);
    let first = first.clamp(0.0, 1.0);
    let stages = ((16.0 * third.clamp(0.0, 1.0) / 2.0).round() as usize * 2).max(2);
    ([0.47, 0.48, 0.0, top, 5.8 * second * second, 0.05 + 5.0 * first * first * first], stages)
}
/// Measured: the triangle starts a little past its top, falling.
const START: f32 = 0.636;

/// The phaser's settings by Electra's controls: dry, wet, feedback, top in Hz, octaves of sweep,
/// and rate in Hz.
pub fn settings(first: f32, second: f32, third: f32, fourth: f32) -> [f32; 6] {
    let at = fourth.clamp(0.0, 1.0) * 4.0;
    let k = (at.floor() as usize).min(3);
    let f = at - k as f32;
    let row: Vec<f32> = (0..4).map(|i| FOURTH[k][i] + (FOURTH[k + 1][i] - FOURTH[k][i]) * f).collect();
    let top = (row[3] * libm::exp2f(4.0 * (third.clamp(0.0, 1.0) - 0.5))).min(20_000.0);
    [row[0], row[1], row[2], top, 7.7 * second.clamp(0.0, 1.0), 0.0625 * libm::powf(16.0, first.clamp(0.0, 1.0))]
}

/// Phaser S's settings by its controls, as `settings` gives Phaser F's.
pub fn settings_s(first: f32, second: f32, third: f32, fourth: f32) -> [f32; 6] {
    let row = |table: &[[f32; 4]; 5], c: f32| -> [f32; 4] {
        let at = c.clamp(0.0, 1.0) * 4.0;
        let k = (at.floor() as usize).min(3);
        let f = at - k as f32;
        core::array::from_fn(|i| table[k][i] + (table[k + 1][i] - table[k][i]) * f)
    };
    let (r, t) = (row(&FOURTH_S, fourth), row(&THIRD_S, third));
    [
        r[0] + t[0],
        r[1] + t[1],
        (r[2] + t[2]).clamp(-0.9, 0.9),
        (r[3] * t[3]).min(20_000.0),
        8.0 * second.clamp(0.0, 1.0),
        0.0625 * libm::powf(16.0, first.clamp(0.0, 1.0)),
    ]
}

#[derive(Clone, Copy, Debug, Default)]
struct Side {
    states: [f32; MOST],
    last: f32,
}

/// Electra's Phaser F, stereo.
#[derive(Clone, Debug)]
pub struct PhaserF {
    rate: f32,
    phase: f32,
    sides: [Side; 2],
    coefficients: [[f32; MOST]; 2],
    count: u32,
    /// Whether the right side's sweep is half a cycle from the left's, as Phaser S's is.
    opposite: bool,
}

impl PhaserF {
    pub fn new(rate: f32) -> Self {
        Self { rate, phase: START, sides: [Side::default(); 2], coefficients: [[0.0; MOST]; 2], count: 0, opposite: false }
    }

    /// The same with the right side's sweep half a cycle from the left's.
    pub fn opposite(rate: f32) -> Self {
        Self { opposite: true, ..Self::new(rate) }
    }

    pub fn clear(&mut self) {
        self.sides = [Side::default(); 2];
        self.phase = START;
        self.count = 0;
    }

    /// The next sample of `x` by the phaser's settings (as `settings` gives them) and mix.
    pub fn next(&mut self, x: [f32; 2], s: &[f32; 6], mix: f32) -> [f32; 2] {
        self.next_spread(x, s, STAGES, 0.0, mix)
    }

    /// The same with `stages` all-passes (at most MOST), their corners spread evenly over `spread`
    /// octaves about the swept one.
    pub fn next_spread(&mut self, x: [f32; 2], s: &[f32; 6], stages: usize, spread: f32, mix: f32) -> [f32; 2] {
        let [dry, wet, feedback, top, octaves, hz] = *s;
        let stages = stages.clamp(1, MOST);
        if self.count == 0 {
            for c in 0..2 {
                let p = if self.opposite && c == 1 { (self.phase + 0.5) % 1.0 } else { self.phase };
                let tri = 1.0 - (2.0 * p - 1.0).abs();
                let corner = top * libm::exp2f(-octaves * (1.0 - tri));
                for (i, a) in self.coefficients[c][..stages].iter_mut().enumerate() {
                    let place = if stages > 1 { i as f32 / (stages - 1) as f32 - 0.5 } else { 0.0 };
                    let corner = (corner * libm::exp2f(spread * place)).clamp(10.0, 0.45 * self.rate);
                    let t = libm::tanf(PI * corner / self.rate);
                    *a = (t - 1.0) / (t + 1.0);
                }
            }
        }
        self.count = (self.count + 1) % 16;
        self.phase = (self.phase + hz.max(0.0) / self.rate) % 1.0;
        let fb = feedback.clamp(-0.95, 0.95);
        let m = mix.clamp(0.0, 1.0);
        let mut out = [0.0; 2];
        for c in 0..2 {
            let side = &mut self.sides[c];
            let mut v = x[c] + fb * side.last;
            for (state, &a) in side.states[..stages].iter_mut().zip(&self.coefficients[c][..stages]) {
                // A first-order all-pass, (a + z^-1) / (1 + a z^-1), transposed.
                let y = a * v + *state;
                *state = v - a * y;
                v = y;
            }
            side.last = v;
            out[c] = (1.0 - m) * x[c] + m * (dry * x[c] + wet * v);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_still_phaser_notches_where_its_stages_turn_half() {
        // Six stages at one corner, no feedback, half dry: a notch at tan(15 degrees) of the corner.
        let rate = 48_000.0;
        let corner = 2000.0;
        let s = [0.5, 0.5, 0.0, corner, 0.0, 0.0];
        let level = |hz: f32| {
            let mut p = PhaserF::new(rate);
            let y: Vec<f32> = (0..24_000).map(|n| p.next([libm::sinf(2.0 * PI * hz * n as f32 / rate); 2], &s, 1.0)[0]).collect();
            y[12_000..].iter().fold(0.0f32, |m, v| m.max(v.abs()))
        };
        let notch = corner * (PI / 12.0).tan();
        assert!(level(notch) < 0.1, "{}", level(notch));
        assert!(level(corner * 0.577) > 0.8);
    }

    #[test]
    fn its_controls_give_the_measured_rates() {
        assert!((settings(0.5, 0.5, 0.5, 0.5)[5] - 0.25).abs() < 1e-6);
        assert!((settings(1.0, 0.5, 0.5, 0.5)[5] - 1.0).abs() < 1e-6);
    }
}

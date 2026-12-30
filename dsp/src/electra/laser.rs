//! Electra X's Laser Pu effect (its effect 69), measured from a steady sawtooth through it
//! (E:/pypy/electra-work/lz1.py to lz5.py): a chain of first-order all-passes, all alike, which
//! delays the low end more than the top, so a click comes out as a falling chirp, a laser's zap.
//! Both sides alike; its third and fourth controls do nothing.
//!
//! - Its first control sets how many all-passes, 80 at 1, none at 0.
//! - Its second sets their coefficient (STAGE), from -0.988 to -0.473: the higher, the shorter and
//!   brighter the chirp.
//! - The mix brings the chain in by its square and takes the dry sound out by as much: at a half,
//!   0.73 dry and 0.25 through the chain (measured).
//!
//! Tested below and in testing/tests/electra.rs.

/// The all-passes' coefficient by the second control at 0, 1/8, ... 1 (measured).
pub const STAGE: [f32; 9] = [-0.9881, -0.9863, -0.9769, -0.9524, -0.9048, -0.8312, -0.7313, -0.6084, -0.4733];
/// The most all-passes, at a first control of 1.
pub const MOST: usize = 80;

/// The coefficient by the second control, between the points measured.
pub fn coefficient(control: f32) -> f32 {
    let at = control.clamp(0.0, 1.0) * 8.0;
    let k = (at.floor() as usize).min(7);
    let f = at - k as f32;
    STAGE[k] + (STAGE[k + 1] - STAGE[k]) * f
}

/// How many all-passes by the first control.
pub fn stages(control: f32) -> usize {
    ((control.clamp(0.0, 1.0) * MOST as f32).round() as usize).min(MOST)
}

/// Electra's Laser Pu, stereo.
#[derive(Clone, Debug)]
pub struct Laser {
    states: [[f32; MOST]; 2],
}

impl Default for Laser {
    fn default() -> Self {
        Self { states: [[0.0; MOST]; 2] }
    }
}

impl Laser {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The next sample of `x` through `count` all-passes of coefficient `a`, and the mix.
    pub fn next(&mut self, x: [f32; 2], count: usize, a: f32, mix: f32) -> [f32; 2] {
        let m = mix.clamp(0.0, 1.0);
        let mut out = [0.0; 2];
        for side in 0..2 {
            let mut v = x[side];
            for s in self.states[side][..count.min(MOST)].iter_mut() {
                // y[n] = a x[n] + x[n-1] - a y[n-1]
                let y = a * v + *s;
                *s = v - a * y;
                v = y;
            }
            out[side] = (1.0 - m * m) * x[side] + m * m * v;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_passes_every_frequency_and_delays_the_low_end() {
        // 40 all-passes at a coefficient of -0.905: a sine's level is kept, and the click's low
        // end comes out after its top, as a falling chirp.
        let rate = 48_000.0;
        for hz in [200.0, 5000.0] {
            let mut l = Laser::default();
            let w = 2.0 * core::f32::consts::PI * hz / rate;
            let y: Vec<f32> = (0..48_000).map(|n| l.next([libm::sinf(w * n as f32); 2], 40, -0.905, 1.0)[0]).collect();
            let peak = y[24_000..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!((peak - 1.0).abs() < 0.01, "{peak}");
        }
        let mut l = Laser::default();
        let click: Vec<f32> = (0..4_000).map(|n| l.next([if n == 0 { 1.0 } else { 0.0 }; 2], 40, -0.905, 1.0)[0]).collect();
        // Zero crossings get further apart as it goes.
        let crossings: Vec<usize> = (1..click.len()).filter(|&i| click[i - 1] < 0.0 && click[i] >= 0.0).collect();
        assert!(crossings.len() > 6);
        assert!(crossings[crossings.len() - 1] - crossings[crossings.len() - 2] > crossings[2] - crossings[1]);
        assert_eq!(stages(0.5), 40);
        assert!((coefficient(0.5) + 0.9048).abs() < 1e-4);
    }
}

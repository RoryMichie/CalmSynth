//! Electra X's Compressor (its effect 18), measured on a saw at eleven levels and on a falling one
//! (E:/pypy/electra-work/cp*.py):
//!
//! - A peak follower: a one-pole on |x|, rising by the attack's time constant and falling by the
//!   release's (ATTACK, RELEASE, by the second and third controls).
//! - Above the threshold 0.62 times the first control squared, the gain is
//!   1 - d (1 - threshold / follower), where d is the square root of the fourth control: at 1 it
//!   holds the sound at the threshold, at less it takes away at most 1 - d of it.
//! - The mix crossfades. Both sides share the follower, the louder side leading it.
//!
//! Within about 0.5 dB of Electra over 40 dB of level; the falling sound within 0.1 dB.
//!
//! Tested below and in testing/tests/electra.rs.

/// The time constants in seconds by the second control (attack) and third (release) at 0, 1/8,
/// ... 1, as measured.
const ATTACK: [f32; 9] = [0.051, 0.058, 0.067, 0.080, 0.100, 0.1285, 0.186, 0.335, 1.70];
const RELEASE: [f32; 9] = [0.048, 0.0555, 0.064, 0.0776, 0.095, 0.1336, 0.200, 0.386, 2.98];

/// The threshold over the first control squared.
pub const THRESHOLD: f32 = 0.62;

/// A time constant from its table, going between in octaves.
fn time(table: &[f32; 9], control: f32) -> f32 {
    let v = control.clamp(0.0, 1.0) * 8.0;
    let i = (v as usize).min(7);
    let f = v - i as f32;
    libm::exp2f(libm::log2f(table[i]) * (1.0 - f) + libm::log2f(table[i + 1]) * f)
}

/// The attack's time constant in seconds.
pub fn attack(control: f32) -> f32 {
    time(&ATTACK, control)
}

/// The release's time constant in seconds.
pub fn release(control: f32) -> f32 {
    time(&RELEASE, control)
}

/// The gain for a follower at `level`, by the first and fourth controls.
pub fn gain(level: f32, threshold_control: f32, depth_control: f32) -> f32 {
    let t = THRESHOLD * threshold_control * threshold_control;
    if level <= t {
        return 1.0;
    }
    1.0 - libm::sqrtf(depth_control.clamp(0.0, 1.0)) * (1.0 - t / level)
}

/// Electra's Compressor, stereo.
#[derive(Clone, Copy, Debug)]
pub struct Compressor {
    rate: f32,
    follower: f32,
}

impl Compressor {
    pub fn new(rate: f32) -> Self {
        Self { rate, follower: 0.0 }
    }

    pub fn clear(&mut self) {
        self.follower = 0.0;
    }

    /// The next sample of `x` by the threshold, attack, release, and depth controls, and mix.
    pub fn next(&mut self, x: [f32; 2], controls: [f32; 4], mix: f32) -> [f32; 2] {
        let [threshold, rise, fall, depth] = controls;
        let level = x[0].abs().max(x[1].abs());
        let tau = if level > self.follower { attack(rise) } else { release(fall) };
        self.follower += (level - self.follower) * (1.0 - libm::expf(-1.0 / (tau * self.rate)));
        let g = gain(self.follower, threshold, depth);
        let m = mix.clamp(0.0, 1.0);
        let k = 1.0 - m + m * g;
        [x[0] * k, x[1] * k]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limiter_holds_the_follower_at_the_threshold() {
        assert!((gain(0.5, 0.5, 1.0) * 0.5 - THRESHOLD * 0.25).abs() < 1e-6);
        assert_eq!(gain(0.1, 0.5, 1.0), 1.0);
    }

    #[test]
    fn at_no_threshold_it_takes_away_its_depth() {
        // Electra, the first control at 0: -6.02 dB at a quarter, -10.67 at a half, at any level.
        assert!((20.0 * libm::log10f(gain(0.3, 0.0, 0.25)) + 6.02).abs() < 0.01);
        assert!((20.0 * libm::log10f(gain(0.01, 0.0, 0.5)) + 10.67).abs() < 0.02);
    }

    #[test]
    fn it_settles_by_its_attack() {
        let mut c = Compressor::new(48000.0);
        let mut last = [0.0; 2];
        for _ in 0..48000 {
            last = c.next([0.5, 0.5], [0.25, 0.0, 0.5, 1.0], 1.0);
        }
        assert!((last[0] - THRESHOLD * 0.0625).abs() < 1e-3, "{last:?}");
    }
}

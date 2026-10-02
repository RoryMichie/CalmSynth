//! Decibels and the gains they are.

use crate::pitch::exp2;

/// The most dB either way that [`gain`] takes, a gain of ten thousand million or one part in it:
/// beyond, as a modulator pushed far past its range may send, the gain is held, so that no
/// number of dB makes an infinite one.
pub const MOST: f32 = 200.0;

/// The gain that so many dB are, 10^(dB / 20), by [`exp2`]: quickly, and the same on every
/// machine. 0 dB is exactly 1, and not a number stays so.
#[inline]
pub fn gain(db: f32) -> f32 {
    // Most dB are at rest at 0, where there is nothing to work out.
    if db == 0.0 {
        return 1.0;
    }
    // 10^(dB / 20) is 2^(dB log2(10) / 20).
    exp2(f64::from(db.clamp(-MOST, MOST)) * (std::f64::consts::LOG2_10 / 20.0)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_one_exactly_and_six_is_near_two() {
        assert_eq!(gain(0.0), 1.0);
        assert_eq!(gain(-0.0), 1.0);
        assert!((gain(6.0206) - 2.0).abs() < 1e-5);
        assert!((gain(-20.0) - 0.1).abs() < 1e-8);
        assert!((gain(20.0) - 10.0).abs() < 1e-5);
    }

    #[test]
    fn it_is_the_library_s_power() {
        for n in -2000..2000 {
            let db = n as f32 * 0.073;
            let (fast, slow) = (gain(db), libm::pow(10.0, f64::from(db) / 20.0) as f32);
            assert!((fast - slow).abs() <= 2e-7 * slow, "at {db}: {fast} and {slow}");
        }
    }

    #[test]
    fn far_beyond_its_range_it_is_held_and_finite() {
        assert_eq!(gain(1e6), gain(MOST));
        assert_eq!(gain(-1e6), gain(-MOST));
        assert_eq!(gain(f32::INFINITY), gain(MOST));
        assert!(gain(MOST).is_finite() && gain(-MOST) > 0.0);
        assert!(gain(f32::NAN).is_nan());
    }
}

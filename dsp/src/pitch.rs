//! Keys and their frequencies.

/// The frequency in hertz of a key of the keyboard, numbered as MIDI numbers them, in equal
/// temperament with the A above middle C at 440 Hz.
pub fn frequency_of_key(key: u8) -> f64 {
    440.0 * libm::exp2((f64::from(key) - 69.0) / 12.0)
}

/// The frequency so many semitones above `from`, which is in hertz. Below, where it is negative.
pub fn semitones_from(from: f64, semitones: f64) -> f64 {
    from * libm::exp2(semitones / 12.0)
}

/// How many semitones `to` is above `from`, both in hertz.
pub fn semitones_between(from: f64, to: f64) -> f64 {
    12.0 * libm::log2(to / from)
}

/// Where a pitch that follows the keyboard by a share of `tracking` is counted from, when the
/// key sounds at `frequency`: the frequency itself with a tracking of 1, 440 Hz with one of 0,
/// and between, that share of the way from 440 Hz to the key, in semitones.
pub fn tracked(frequency: f64, tracking: f64) -> f64 {
    if tracking == 0.0 {
        440.0
    } else if tracking == 1.0 {
        frequency
    } else {
        440.0 * libm::exp2(tracking * libm::log2(frequency / 440.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_a_above_middle_c_is_440() {
        assert_eq!(frequency_of_key(69), 440.0);
    }

    #[test]
    fn an_octave_doubles() {
        assert_eq!(frequency_of_key(81), 880.0);
        assert_eq!(frequency_of_key(57), 220.0);
    }

    #[test]
    fn twelve_semitones_are_an_octave() {
        assert_eq!(semitones_from(440.0, 12.0), 880.0);
        assert_eq!(semitones_from(440.0, -24.0), 110.0);
    }

    #[test]
    fn half_tracking_moves_half_as_far() {
        assert_eq!(tracked(880.0, 1.0), 880.0);
        assert_eq!(tracked(880.0, 0.0), 440.0);
        assert!((tracked(1760.0, 0.5) - 880.0).abs() < 1e-9);
    }

    #[test]
    fn middle_c_is_where_it_should_be() {
        assert!((frequency_of_key(60) - 261.625_565).abs() < 1e-5);
    }
}

//! Keys and their frequencies.

/// The frequency in hertz of a key of the keyboard, numbered as MIDI numbers them, in equal
/// temperament with the A above middle C at 440 Hz.
pub fn frequency_of_key(key: u8) -> f64 {
    440.0 * libm::exp2((f64::from(key) - 69.0) / 12.0)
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
    fn middle_c_is_where_it_should_be() {
        assert!((frequency_of_key(60) - 261.625_565).abs() < 1e-5);
    }
}

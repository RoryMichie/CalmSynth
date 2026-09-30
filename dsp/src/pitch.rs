//! Keys and their frequencies.

/// The frequency in hertz of a key of the keyboard, numbered as MIDI numbers them, in equal
/// temperament with the A above middle C at 440 Hz.
pub fn frequency_of_key(key: u8) -> f64 {
    440.0 * libm::exp2((f64::from(key) - 69.0) / 12.0)
}

/// The notes of an octave from C, as spoken: sharps, in words, as a screen reader reads them
/// better than the sign.
const NOTES: [&str; 12] = [
    "C", "C sharp", "D", "D sharp", "E", "F", "F sharp", "G", "G sharp", "A", "A sharp", "B",
];

/// A key's name, its note and octave, with middle C, key 60, as C 4: "A 4" for 69, "C sharp 5"
/// for 73, "C -1" for 0.
pub fn key_name(key: u8) -> String {
    let octave = i32::from(key / 12) - 1;
    format!("{} {octave}", NOTES[usize::from(key % 12)])
}

/// A key from its name as [`key_name`] gives it, or written as "C#4", "Db4", "c sharp 4", "D
/// flat 4", or as its MIDI number; none where it is none of these or off the keyboard.
pub fn key_from_name(name: &str) -> Option<u8> {
    let text = name.trim().to_ascii_lowercase();
    if let Ok(number) = text.parse::<u8>() {
        return (number < 128).then_some(number);
    }
    let mut rest = text.as_str();
    let letter = rest.chars().next()?;
    let mut note: i32 = match letter {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    rest = rest[1..].trim_start();
    for (words, by) in [("sharp", 1), ("#", 1), ("flat", -1), ("b", -1)] {
        if let Some(after) = rest.strip_prefix(words) {
            // A flat written "b" must be followed by the octave, so that "b" alone is B.
            if words == "b" && !after.trim_start().starts_with(|c: char| c == '-' || c.is_ascii_digit()) {
                continue;
            }
            note += by;
            rest = after.trim_start();
            break;
        }
    }
    let octave: i32 = rest.trim().parse().ok()?;
    let key = (octave + 1) * 12 + note;
    u8::try_from(key).ok().filter(|&key| key < 128)
}

/// The frequency so many semitones above `from`, which is in hertz. Below, where it is negative.
pub fn semitones_from(from: f64, semitones: f64) -> f64 {
    from * exp2(semitones / 12.0)
}

/// 2 to the power of `x`, quickly and the same on every machine.
///
/// The whole number nearest `x` goes straight into the exponent of the result; what is left, f,
/// within half of nothing, is e^(f ln 2) by its Taylor series to the 8th power, whose error there
/// is below 3e-10 of the result. A whole `x` comes out exact. Beyond the exponents a double has,
/// the result is infinity or nothing; not a number stays so.
#[inline]
pub fn exp2(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    let x = x.clamp(-1100.0, 1100.0);
    let whole = (x + 0.5).floor();
    let y = (x - whole) * std::f64::consts::LN_2;
    let series = 1.0
        + y * (1.0
            + y * (1.0 / 2.0
                + y * (1.0 / 6.0
                    + y * (1.0 / 24.0
                        + y * (1.0 / 120.0
                            + y * (1.0 / 720.0 + y * (1.0 / 5040.0 + y * (1.0 / 40_320.0))))))));
    let whole = whole as i64;
    if whole > 1023 {
        f64::INFINITY
    } else if whole < -1022 {
        // Below the smallest normal double: halved into range first.
        series
            * f64::from_bits(((whole + 1023 + 600) as u64) << 52)
            * f64::from_bits((1023 - 600) << 52)
    } else {
        series * f64::from_bits(((whole + 1023) as u64) << 52)
    }
}

/// [`exp2`] of each of `N` values, each to the bit as [`exp2`] gives it. The usual case is worked
/// side by side, with no branch, so that the compiler can do several in one instruction; a value
/// beyond the exponents a double has, or not a number, is then worked again alone.
#[inline]
pub fn exp2_many<const N: usize>(x: &[f64; N]) -> [f64; N] {
    // In passes over the whole array, with min, max, and selects in place of branches, as the
    // compiler vectorizes only a loop with no branch in it. max and min give what clamp gives
    // for every number; not a number is worked again below.
    let whole: [f64; N] = std::array::from_fn(|n| (x[n].max(-1100.0).min(1100.0) + 0.5).floor());
    let mut out: [f64; N] = std::array::from_fn(|n| {
        let y = (x[n].max(-1100.0).min(1100.0) - whole[n]) * std::f64::consts::LN_2;
        1.0 + y * (1.0
            + y * (1.0 / 2.0
                + y * (1.0 / 6.0
                    + y * (1.0 / 24.0
                        + y * (1.0 / 120.0
                            + y * (1.0 / 720.0 + y * (1.0 / 5040.0 + y * (1.0 / 40_320.0))))))))
    });
    for n in 0..N {
        // 2^52 added to a whole number from 1 to 2046 leaves it in the low bits of the double,
        // so no conversion to an integer is needed, which has no instruction for several at once.
        let exponent = whole[n].max(-1022.0).min(1023.0);
        let biased = (exponent + 1023.0 + 4_503_599_627_370_496.0).to_bits();
        out[n] *= f64::from_bits(biased << 52);
    }
    let unusual = (0..N).fold(false, |any, n| {
        any | (whole[n] < -1022.0) | (whole[n] > 1023.0) | x[n].is_nan()
    });
    if unusual {
        for (out, &x) in out.iter_mut().zip(x) {
            let whole = (x.clamp(-1100.0, 1100.0) + 0.5).floor();
            if x.is_nan() || !(-1022.0..=1023.0).contains(&whole) {
                *out = exp2(x);
            }
        }
    }
    out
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
    fn keys_have_names_and_names_give_keys() {
        assert_eq!(key_name(60), "C 4");
        assert_eq!(key_name(69), "A 4");
        assert_eq!(key_name(73), "C sharp 5");
        assert_eq!(key_name(0), "C -1");
        assert_eq!(key_name(127), "G 9");
        for key in 0..128 {
            assert_eq!(key_from_name(&key_name(key)), Some(key), "{}", key_name(key));
        }
        for (name, key) in [
            ("C#4", 61),
            ("Db4", 61),
            ("d flat 4", 61),
            ("b3", 59),
            ("Bb3", 58),
            ("c-1", 0),
            ("60", 60),
            (" a 4 ", 69),
        ] {
            assert_eq!(key_from_name(name), Some(key), "{name}");
        }
        for name in ["H4", "C", "G#9", "128", "C 10", "Cb-1", ""] {
            assert_eq!(key_from_name(name), None, "{name}");
        }
    }

    #[test]
    fn exp2_many_is_exp2_to_the_bit() {
        let values: [f64; 12] = [
            0.0, 1.0, -1.0, 0.123_456, -7.5, 1023.4, 1024.0, -1022.6, -1080.0, 5000.0,
            f64::NAN, -0.499_999,
        ];
        let many = exp2_many(&values);
        for (value, got) in values.iter().zip(many) {
            assert_eq!(got.to_bits(), exp2(*value).to_bits(), "at {value}");
        }
        for n in 0..10_000 {
            let x = [n as f64 * 0.001_37 - 7.0; 1];
            assert_eq!(exp2_many(&x)[0].to_bits(), exp2(x[0]).to_bits());
        }
    }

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
    fn exp2_is_the_library_s() {
        for n in -20_000..20_000 {
            let x = f64::from(n) * 0.001_37;
            let (fast, slow) = (exp2(x), libm::exp2(x));
            assert!(
                (fast - slow).abs() <= 3e-10 * slow,
                "at {x}: {fast} and {slow}"
            );
        }
        assert_eq!(exp2(10.0), 1024.0);
        assert_eq!(exp2(-3.0), 0.125);
        assert_eq!(exp2(2000.0), f64::INFINITY);
        assert_eq!(exp2(-2000.0), 0.0);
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

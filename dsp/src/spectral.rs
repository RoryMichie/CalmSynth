//! Warping a wavetable's spectrum before its wave is built, as Vital's spectral morphs do.
//!
//! Each warp takes the spectrum where the frame is and gives another, harmonic by harmonic, and
//! is done only when a wave is built, so what it costs is paid every rebuild time and not every
//! sample. reference/vital-oscillator.md, section 4.2, has Vital's code for each, which these
//! follow, with two differences throughout: nothing is put above the harmonics the voice's pitch allows,
//! where Vital, running at twice the host's rate, puts some a little above; and nothing is read
//! or written past the spectrum's end, which Vital's inharmonic stretch does. In what follows, X[h]
//! is the spectrum's harmonic h, and a the amount, from 0 to 1.

use crate::fft::Complex;
use crate::pitch;
use crate::wavetable::{BINS, Interpolation, MOST_HARMONICS, Wavetable};

/// The fundamental of a wavetable's frames, in hertz: a frame of 2048 samples at 88.2 kHz, the
/// rate Vital takes a table to have when it knows no other. Vocode keeps its formants where they
/// are in the table played at this frequency.
pub const TABLE_FUNDAMENTAL: f64 = 88_200.0 / 2048.0;

/// Which spectral warp.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpectralWarp {
    /// The spectrum as it is.
    #[default]
    None,
    /// Harmonic h is read from the table's harmonic h s, where s is the voice's frequency over
    /// [`TABLE_FUNDAMENTAL`], times 2^(1 - 2a): so the formants stay put in hertz as the pitch
    /// moves, and the amount moves them an octave either way.
    Vocode,
    /// As vocode, with s just 2^(2 - 4a): the formants moved two octaves either way, and with
    /// the pitch.
    FormantScale,
    /// Harmonic h moved to (h - 1) s + 1, s from 1/16 to 16, 1 at a half: the fundamental stays
    /// and the spacing above it stretches.
    HarmonicStretch,
    /// Harmonic h moved to (h - 1) M^(log2(h) / 10) + 1, M from 2^-12 to 2^12, 1 at a half: the
    /// higher the harmonic, the further it goes, so that it is no longer a harmonic. At small
    /// amounts it piles harmonics on one another and comes out louder: 1.63 in an example where
    /// the others stay under 1.
    InharmonicStretch,
    /// Each harmonic's level smeared into the next of its evenness and tilted a little upwards;
    /// nothing at 0, and at 1, as in Vital, silence. A harmonic with no level takes the chain's
    /// last direction, which Vital's tables have from their making.
    Smear,
    /// Each harmonic's level times a random gain, which at larger amounts keeps fewer, louder
    /// harmonics. The gains come from a fixed hash of our own, the same every time, so their
    /// detail differs from Vital's.
    RandomAmplitudes,
    /// Harmonics above 2^(10a) + 1 left out, the one across the cut in part.
    LowPass,
    /// Harmonics below 2^(10a) left out, the one across the cut in part. At 0 it still takes off
    /// the constant and a thousandth of the first harmonic.
    HighPass,
    /// Harmonic h turned by p ((h - 24)^2 - 23^2) radians, p from 0.05 at a of 0 to -0.05 at 1:
    /// a chirp about the 24th harmonic that leaves the fundamental as it is.
    PhaseDisperse,
    /// Harmonic h read from further through the table the higher it is, by 16 a^2 log2(h) / 11 of
    /// the table, folding back at its ends: a share of the table's own length, where Vital's
    /// reach always counts 257 frames.
    Skew,
}

impl SpectralWarp {
    /// The amount at which the warp leaves the spectrum as it is, or, for vocode, where it
    /// does not move the formants.
    pub fn neutral(self) -> f32 {
        match self {
            Self::None | Self::Smear | Self::RandomAmplitudes | Self::HighPass | Self::Skew => 0.0,
            Self::LowPass => 1.0,
            Self::Vocode
            | Self::FormantScale
            | Self::HarmonicStretch
            | Self::InharmonicStretch
            | Self::PhaseDisperse => 0.5,
        }
    }
}

use pitch::exp2;

/// What a spectral warp works in: the spectrum before it is warped, and the base-2 logarithm of
/// every harmonic's number, worked out once. Made off the audio thread; nothing in it allocates
/// after.
pub struct SpectralScratch {
    unwarped: Box<[Complex]>,
    log2: Box<[f64]>,
}

impl Default for SpectralScratch {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectralScratch {
    pub fn new() -> Self {
        let mut log2 = Vec::with_capacity(BINS);
        log2.extend((0..BINS).map(|h| if h == 0 { 0.0 } else { libm::log2(h as f64) }));
        Self {
            unwarped: vec![Complex::ZERO; BINS].into_boxed_slice(),
            log2: log2.into_boxed_slice(),
        }
    }

    /// How many bytes [`SpectralScratch::new`] allocates.
    pub const MEMORY: usize = BINS * (size_of::<Complex>() + size_of::<f64>());
}

/// A number from -1 up to 1 that is the same every time for the same stage and harmonic.
fn random(stage: usize, harmonic: usize) -> f64 {
    let mut z = ((stage as u64) << 32 | harmonic as u64).wrapping_add(0x5EED);
    z = z.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}

/// Puts into `into` the spectrum of `table` at `position`, warped by `warp` at `amount`, with no
/// harmonic above `harmonics`. `frequency` is the voice's, in hertz, which only vocode uses;
/// `how` makes the spectrum between two frames, wherever the table is read.
#[allow(clippy::too_many_arguments)]
pub fn warped_spectrum(
    table: &Wavetable,
    position: f32,
    harmonics: usize,
    warp: SpectralWarp,
    amount: f32,
    frequency: f64,
    how: Interpolation,
    into: &mut [Complex],
    scratch: &mut SpectralScratch,
) {
    let last = harmonics.min(MOST_HARMONICS);
    if warp == SpectralWarp::None {
        table.spectrum_by(position, last, how, into);
        return;
    }
    let a = f64::from(amount.clamp(0.0, 1.0));
    let SpectralScratch { unwarped: x, log2 } = scratch;
    let x: &[Complex] = {
        table.spectrum_by(position, MOST_HARMONICS, how, x);
        x
    };
    let at = |bin: usize| if bin < BINS { x[bin] } else { Complex::ZERO };
    into.fill(Complex::ZERO);
    into[0] = x[0];
    // Adds `value` at the fractional bin `d`, shared between the two bins either side.
    let deposit = |into: &mut [Complex], d: f64, value: Complex| {
        let bin = d as usize;
        let share = (d - bin as f64) as f32;
        if bin <= last {
            into[bin] = into[bin] + value.scale(1.0 - share);
        }
        if bin < last {
            into[bin + 1] = into[bin + 1] + value.scale(share);
        }
    };
    match warp {
        SpectralWarp::None => unreachable!("taken above"),
        SpectralWarp::Vocode | SpectralWarp::FormantScale => {
            let s = if warp == SpectralWarp::Vocode {
                exp2(1.0 - 2.0 * a) * frequency / TABLE_FUNDAMENTAL
            } else {
                exp2(2.0 - 4.0 * a)
            };
            let top = last.min((MOST_HARMONICS as f64 / s) as usize);
            for h in 1..=top {
                let shifted = (h as f64 * s).max(1.0);
                let mut k = shifted as usize;
                // From the harmonic of the same evenness as h at or below.
                k -= (h + k) % 2;
                let t = ((shifted - k as f64) * 0.5) as f32;
                into[h] = at(k).lerp(at(k + 2), t).scale(s as f32);
            }
        }
        SpectralWarp::HarmonicStretch => {
            let s = exp2(8.0 * a - 4.0);
            for h in 1..=MOST_HARMONICS {
                let d = ((h - 1) as f64 * s + 1.0).max(1.0);
                if d as usize > last {
                    break;
                }
                deposit(into, d, x[h]);
            }
        }
        SpectralWarp::InharmonicStretch => {
            // M^(log2(h) / 10), with log2(M) = 24a - 12.
            let power = (24.0 * a - 12.0) / 10.0;
            for h in 1..=MOST_HARMONICS {
                let reach = exp2(power * log2[h]);
                let d = ((h - 1) as f64 * reach + 1.0).max(1.0);
                if d as usize <= last {
                    deposit(into, d, x[h]);
                }
            }
        }
        SpectralWarp::Smear => {
            let smear = 1.0 - (1.0 - a) * (1.0 - a) * (1.0 - a);
            // Two chains, the even harmonics and the odd, as Vital's pairs of harmonics make
            // them; a harmonic with no level of its own takes the turn of the one before it in
            // its chain, so that the smear can fill it.
            let mut level = [
                x[0].abs() as f64 * (1.0 - smear),
                x[1].abs() as f64 * (1.0 - smear),
            ];
            let mut turn = [
                unit(x[0], Complex::new(1.0, 0.0)),
                unit(x[1], Complex::new(0.0, -1.0)),
            ];
            into[0] = turn[0].scale(level[0] as f32);
            if last >= 1 {
                into[1] = turn[1].scale(level[1] as f32);
            }
            for h in 2..=last {
                let (chain, i) = (h % 2, h / 2);
                let own = x[h].abs() as f64;
                level[chain] = own + (level[chain] - own) * smear;
                turn[chain] = unit(x[h], turn[chain]);
                into[h] = turn[chain].scale(level[chain] as f32);
                if chain == 1 {
                    let tilt = (i as f64 + 0.25) / i as f64;
                    level[0] *= tilt;
                    level[1] *= tilt;
                }
            }
        }
        SpectralWarp::RandomAmplitudes => {
            let r = 15.0 * a;
            let stage = (r as usize).min(14);
            let t = r - stage as f64;
            let gain =
                |stage: usize, h: usize| (1.0 + r) * ((1.0 - r) - r * random(stage, h)).max(0.0);
            for h in 1..=last {
                let level = x[h].abs() as f64;
                if level > 0.0 {
                    let (g1, g2) = (gain(stage, h), gain(stage + 1, h));
                    let wanted = ((g1 + (g2 - g1) * t) * level).min(1024.0);
                    into[h] = x[h].scale((wanted / level) as f32);
                }
            }
        }
        SpectralWarp::LowPass => {
            let cut = exp2(10.0 * a) + 1.0;
            let whole = cut as usize;
            for h in 1..=last {
                into[h] = match h.cmp(&whole) {
                    std::cmp::Ordering::Less => x[h],
                    std::cmp::Ordering::Equal => x[h].scale((cut - whole as f64) as f32),
                    std::cmp::Ordering::Greater => Complex::ZERO,
                };
            }
        }
        SpectralWarp::HighPass => {
            let cut = exp2(10.0 * a) * (BINS + 1) as f64 / BINS as f64;
            let whole = cut as usize;
            for (h, into) in into.iter_mut().enumerate().take(last + 1) {
                *into = match h.cmp(&whole) {
                    std::cmp::Ordering::Less => Complex::ZERO,
                    std::cmp::Ordering::Equal => x[h].scale(1.0 - (cut - whole as f64) as f32),
                    std::cmp::Ordering::Greater => x[h],
                };
            }
        }
        SpectralWarp::PhaseDisperse => {
            // The angle is p ((h - 24)^2 - 23^2), nothing at h = 1; from one harmonic to the next it
            // grows by p (2h - 47), and that by 2p. So each harmonic's turn is the last one's times
            // a step, and each step the last one's times a fixed turn of 2p: two products a
            // harmonic in place of a sine and a cosine, in double precision, whose drift over a
            // thousand harmonics is far below what a single-precision spectrum holds.
            let p = -(2.0 * a - 1.0) * 0.05;
            let turn_by = |angle: f64| (libm::cos(angle), libm::sin(angle));
            let times = |(a, b): (f64, f64), (c, d): (f64, f64)| (a * c - b * d, a * d + b * c);
            let mut turn = (1.0, 0.0);
            let mut step = turn_by(p * (2.0 * 1.0 - 47.0));
            let twice = turn_by(2.0 * p);
            for h in 1..=last {
                into[h] = x[h] * Complex::new(turn.0 as f32, turn.1 as f32);
                turn = times(turn, step);
                step = times(step, twice);
            }
        }
        SpectralWarp::Skew => {
            let k = 16.0 * a * a;
            let base = f64::from(position.clamp(0.0, 1.0));
            for (h, into) in into.iter_mut().enumerate().take(last + 1).skip(1) {
                let along = base + k * log2[h] / 11.0;
                let half = along * 0.5;
                let folded = 1.0 - (1.0 - 2.0 * (half - half.floor())).abs();
                *into = table.bin_by(folded as f32, h, how);
            }
        }
    }
}

/// Which way a bin points, as a number of size 1; `otherwise` where it has no size.
fn unit(bin: Complex, otherwise: Complex) -> Complex {
    let size = bin.abs();
    if size > 1e-9 {
        bin.scale(1.0 / size)
    } else {
        otherwise
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wavetable::Wavetable;

    /// A table of two frames: a saw, and a square, each to its 300th harmonic.
    fn table() -> Wavetable {
        Wavetable::from_harmonics(2, |frame, h| {
            let h32 = h as f32;
            match frame {
                _ if h > 300 => 0.0,
                0 => 1.0 / h32,
                _ => {
                    if h % 2 == 1 {
                        1.0 / h32
                    } else {
                        0.0
                    }
                }
            }
        })
    }

    fn warped(warp: SpectralWarp, amount: f32, position: f32, harmonics: usize) -> Vec<Complex> {
        let table = table();
        let mut into = vec![Complex::ZERO; BINS];
        let mut scratch = SpectralScratch::new();
        warped_spectrum(
            &table,
            position,
            harmonics,
            warp,
            amount,
            TABLE_FUNDAMENTAL,
            Interpolation::Crossfade,
            &mut into,
            &mut scratch,
        );
        into
    }

    fn plain(position: f32, harmonics: usize) -> Vec<Complex> {
        warped(SpectralWarp::None, 0.0, position, harmonics)
    }

    fn same(a: &[Complex], b: &[Complex]) -> bool {
        a.iter()
            .zip(b)
            .all(|(a, b)| (*a - *b).abs() <= 1e-4 * (1.0 + b.abs()))
    }

    #[test]
    fn every_warp_but_high_pass_leaves_the_spectrum_at_its_neutral_amount() {
        // Vocode at the table's own fundamental is neutral too.
        for warp in [
            SpectralWarp::Vocode,
            SpectralWarp::FormantScale,
            SpectralWarp::HarmonicStretch,
            SpectralWarp::InharmonicStretch,
            SpectralWarp::Smear,
            SpectralWarp::RandomAmplitudes,
            SpectralWarp::LowPass,
            SpectralWarp::PhaseDisperse,
            SpectralWarp::Skew,
        ] {
            for position in [0.0, 0.3] {
                let got = warped(warp, warp.neutral(), position, 500);
                assert!(same(&got, &plain(position, 500)), "{warp:?} at {position}");
            }
        }
    }

    #[test]
    fn high_pass_at_nothing_takes_only_the_constant() {
        let got = warped(SpectralWarp::HighPass, 0.0, 0.0, 500);
        let mut expected = plain(0.0, 500);
        expected[0] = Complex::ZERO;
        // The first harmonic is taken a thousandth down.
        expected[1] = expected[1].scale(1.0 - 1.0 / BINS as f32);
        assert!(same(&got, &expected));
    }

    #[test]
    fn nothing_is_put_above_the_harmonics_allowed() {
        for warp in [
            SpectralWarp::Vocode,
            SpectralWarp::FormantScale,
            SpectralWarp::HarmonicStretch,
            SpectralWarp::InharmonicStretch,
            SpectralWarp::Smear,
            SpectralWarp::RandomAmplitudes,
            SpectralWarp::LowPass,
            SpectralWarp::HighPass,
            SpectralWarp::PhaseDisperse,
            SpectralWarp::Skew,
        ] {
            for amount in [0.0, 0.3, 0.8, 1.0] {
                let got = warped(warp, amount, 0.5, 40);
                assert!(
                    got[41..].iter().all(|bin| *bin == Complex::ZERO),
                    "{warp:?} at {amount}"
                );
            }
        }
    }

    #[test]
    fn low_pass_cuts_where_it_says() {
        // 2^(10a) + 1 = 3.5 at a = log2(2.5) / 10: the first two whole, the third at a half.
        let a = (2.5f64.log2() / 10.0) as f32;
        let got = warped(SpectralWarp::LowPass, a, 0.0, 500);
        let full = plain(0.0, 500);
        assert!(same(&got[..3], &full[..3]));
        assert!(same(&got[3..4], &[full[3].scale(0.5)]));
        assert!(got[4..].iter().all(|bin| *bin == Complex::ZERO));
    }

    #[test]
    fn harmonic_stretch_at_twice_spreads_the_harmonics_to_the_odd_bins() {
        // At a = 0.625, s = 2: harmonic h goes to 2h - 1.
        let got = warped(SpectralWarp::HarmonicStretch, 0.625, 0.0, 500);
        let full = plain(0.0, 500);
        for h in 1..100 {
            assert!(same(&got[2 * h - 1..2 * h], &full[h..=h]), "harmonic {h}");
            assert_eq!(got[2 * h], Complex::ZERO, "bin {}", 2 * h);
        }
    }

    #[test]
    fn smear_at_everything_is_silence() {
        let got = warped(SpectralWarp::Smear, 1.0, 0.0, 500);
        assert!(got.iter().all(|bin| bin.abs() < 1e-3), "{:?}", &got[..4]);
    }

    #[test]
    fn phase_disperse_turns_but_does_not_change_levels() {
        let got = warped(SpectralWarp::PhaseDisperse, 0.9, 0.0, 500);
        let full = plain(0.0, 500);
        assert!(same(&got[..2], &full[..2]), "the fundamental stays");
        for h in 2..500 {
            assert!((got[h].abs() - full[h].abs()).abs() < 1e-3 * (1.0 + full[h].abs()));
        }
        assert!(!same(&got, &full));
    }

    #[test]
    fn skew_reads_higher_harmonics_further_through_the_table() {
        // From the saw, at a of 1, harmonic 2 is 16/11 of the way on, which folds back to 6/11:
        // more than half way to the square, which has no second harmonic.
        let got = warped(SpectralWarp::Skew, 1.0, 0.0, 500);
        let full = plain(0.0, 500);
        assert!(same(&got[..2], &full[..2]), "the fundamental stays");
        let expected = full[2].scale(1.0 - 6.0 / 11.0);
        assert!(
            same(&got[2..3], &[expected]),
            "{:?} and {:?}",
            got[2],
            expected
        );
    }

    #[test]
    fn random_amplitudes_keep_fewer_harmonics_as_the_amount_grows() {
        let count = |amount| {
            warped(SpectralWarp::RandomAmplitudes, amount, 0.0, 300)
                .iter()
                .filter(|bin| bin.abs() > 1e-3)
                .count()
        };
        assert!(count(0.2) > count(0.6));
        assert!(count(0.6) > 0);
    }
}

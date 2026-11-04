//! What Airwindows' plugins share, written once: the random state each keeps for its dither and
//! noise (`fpd`, a 32-bit xorshift), the floating-point dither most of them add to what they give
//! back, and `overallscale`, their sample rate as a share of 44.1 kHz.
//!
//! A plugin seeds its state as `fpdL = 1.0; while (fpdL < 16386) fpdL = rand() * UINT32_MAX;`.
//! The product is an int times an unsigned int, so it is taken modulo 2^32, and `r * (2^32 - 1)`
//! is `2^32 - r` there: with Windows' rand(), which gives 0 to 32767, every seed is within 32767
//! of 2^32, whatever rand() gave. A port seeds it so too, with the first numbers Windows' rand()
//! gives unseeded, 41 and 18467, so that it is the same every time it is made ([`seeds`]).
//! Surge itself seeds rand() from the clock (`srand(time(nullptr))` in SurgeSynthesizer.cpp),
//! so its seeds differ from run to run, as does any plugin that calls rand() while it plays;
//! the few ports that do use a copy of Windows' rand() of their own, started at its unseeded state.

/// The left and right states as a plugin seeds them, `2^32 - rand()`, with Windows' first two
/// numbers from rand(), 41 and 18467.
pub const fn seeds() -> (u32, u32) {
    (0u32.wrapping_sub(41), 0u32.wrapping_sub(18467))
}

/// The state a plugin with one seeds, the first of [`seeds`].
pub const fn seed() -> u32 {
    seeds().0
}

/// One step of the state: `fpd ^= fpd << 13; fpd ^= fpd >> 17; fpd ^= fpd << 5;`.
#[inline(always)]
pub fn step(fpd: &mut u32) {
    *fpd ^= *fpd << 13;
    *fpd ^= *fpd >> 17;
    *fpd ^= *fpd << 5;
}

/// The 32-bit floating-point dither, after the state has stepped:
///
/// ```text
/// int expon; frexpf((float)inputSample, &expon);
/// inputSample += ((double(fpd) - uint32_t(0x7fffffff)) * 5.5e-36l * pow(2, expon + 62));
/// ```
#[inline(always)]
pub fn dither(sample: f64, fpd: u32) -> f64 {
    let (_, expon) = libm::frexpf(sample as f32);
    sample + (f64::from(fpd) - f64::from(0x7fff_ffffu32)) * 5.5e-36 * libm::ldexp(1.0, expon + 62)
}

/// The state stepped, and the dither added: the usual end of a plugin's loop, for one channel.
#[inline(always)]
pub fn stepped_dither(sample: f64, fpd: &mut u32) -> f64 {
    step(fpd);
    dither(sample, *fpd)
}

/// `overallscale`: `1.0; /= 44100.0; *= getSampleRate();`.
#[inline(always)]
pub fn overallscale(sample_rate: f64) -> f64 {
    let mut overallscale = 1.0;
    overallscale /= 44100.0;
    overallscale *= sample_rate;
    overallscale
}

/// A block of `n` doubles at 0, for a plugin's arrays: kept on the heap, where a plugin's
/// thousands of samples of delay would be too big for the stack while it is made.
pub fn zeros(n: usize) -> Box<[f64]> {
    vec![0.0; n].into_boxed_slice()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seeds_are_as_rand_times_uint32_max_gives_them() {
        assert_eq!(seeds(), (41u32.wrapping_mul(u32::MAX), 18467u32.wrapping_mul(u32::MAX)));
        assert!(seeds().0 >= 16386 && seeds().1 >= 16386);
    }

    #[test]
    fn the_dither_is_far_below_the_sample() {
        let mut fpd = seed();
        for x in [1.0, 0.25, -0.7, 1e-3] {
            let d = stepped_dither(x, &mut fpd);
            assert!(d != x && ((d - x) / x).abs() < 3e-7, "{x} {d}");
        }
        assert_eq!(overallscale(44_100.0), 1.0);
    }
}

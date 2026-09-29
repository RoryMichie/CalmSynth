//! Random numbers for modules, the same whatever the host's blocks: each voice draws from a stream
//! of its own, seeded by its number, one draw at a time.

/// Where stream `n` begins: its number, spread over the 64 bits by SplitMix64's step, which makes
/// neighbouring numbers far apart.
pub(super) fn seed(n: usize) -> u64 {
    let mut z = (n as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The next draw, from -1 up to 1, by xorshift.
pub(super) fn draw(state: &mut u64) -> f64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}

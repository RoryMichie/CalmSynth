//! FOR TESTS ONLY. Nothing in this crate is part of the synthesizer, and the synthesizer must
//! never depend on it.
//!
//! What is here exists to check the engine against:
//!
//! * [`reference`] - a second, deliberately simple way of running a patch, one sample at a time.
//!   The engine must give the same samples bit for bit. It is slow and is not a scheduler anyone
//!   should use.
//! * [`TestOnlyDelay`] - a module that is late by a known number of samples and says so, for
//!   testing latency compensation.
//! * [`allocation`] - an allocator that counts, for showing that the audio side never allocates.
//!   Linking this crate makes it the allocator of the whole program.
//! * [`patches`] - random patches.
//!
//! The tests themselves are in this crate's tests directory.

pub mod allocation;
mod delay;
pub mod patches;
pub mod reference;

pub use delay::TestOnlyDelay;

/// Fails unless the two are the same samples bit for bit, and says where they first differ.
#[track_caller]
pub fn assert_same_bits(left: &[f32], right: &[f32]) {
    assert_eq!(left.len(), right.len(), "the two differ in length");
    let differs = left
        .iter()
        .zip(right)
        .position(|(left, right)| left.to_bits() != right.to_bits());
    if let Some(at) = differs {
        panic!(
            "the two first differ at sample {at}: {} and {}",
            left[at], right[at]
        );
    }
}

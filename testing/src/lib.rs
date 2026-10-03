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
//! * [`TestOnlyHalves`] - a module of two halves, as plain as can be, for testing that the engine
//!   runs a voice half for each voice and a whole half once.
//! * [`allocation`] - an allocator that counts, for showing that the audio side never allocates.
//!   Linking this crate makes it the allocator of the whole program.
//! * [`patches`] - random patches.
//!
//! The tests themselves are in this crate's tests directory.

pub mod allocation;
mod delay;
mod halves;
pub mod patches;
pub mod reference;

pub use delay::TestOnlyDelay;
pub use halves::TestOnlyHalves;

use std::sync::{Arc, OnceLock};

use calmsynth_dsp::wavetable::Wavetable;

/// FOR TESTS ONLY. A wavetable of three frames, made once and shared: a sine, a saw, and a
/// square, each to its 200th harmonic.
pub fn test_table() -> Arc<Wavetable> {
    static TABLE: OnceLock<Arc<Wavetable>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        Arc::new(Wavetable::from_harmonics(3, |frame, harmonic| {
            let h = harmonic as f32;
            match frame {
                _ if harmonic > 200 => 0.0,
                0 => {
                    if harmonic == 1 {
                        1.0
                    } else {
                        0.0
                    }
                }
                1 => 2.0 / (std::f32::consts::PI * h),
                _ => {
                    if harmonic % 2 == 1 {
                        4.0 / (std::f32::consts::PI * h)
                    } else {
                        0.0
                    }
                }
            }
        }))
    });
    Arc::clone(table)
}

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

/// Runs every shard on a thread of its own, started for the call: for tests, which want the
/// shards truly side by side, and not for playing, as starting threads allocates.
pub struct Threads;

impl calmsynth_engine::Parallel for Threads {
    fn each(
        &self,
        shards: &mut [calmsynth_engine::Shard],
        work: &(dyn Fn(&mut calmsynth_engine::Shard) + Sync),
    ) {
        std::thread::scope(|scope| {
            for shard in shards {
                scope.spawn(|| work(shard));
            }
        });
    }
}

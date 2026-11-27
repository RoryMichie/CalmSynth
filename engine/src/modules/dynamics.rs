//! Dynamics: an envelope follower, which turns sound into a modulation, and its following, which
//! the compressors share (engine/src/modules/effects/compressor.rs).
//!
//! Their times are time constants, as most compressors' and followers' are (docs/principles.md,
//! section 1): the seconds to go 63 percent of the way, 1 - 1/e, to where they are going,
//! c = e^(-1 / (seconds * rate)) a sample. Until 28 November 2026 they were the seconds to go
//! 60 dB of the way, ln 1000 = 6.908 times as long, which the patch file's step to format 13
//! divides out (patchfile/src/migrate.rs).

use crate::module::{Combines, Input};

/// What a time constant in seconds leaves of the way after `step` seconds, e^(-step / seconds):
/// nothing for no time.
#[inline(always)]
pub(crate) fn left_after(step: f32, seconds: f32) -> f32 {
    if seconds.is_nan() || seconds <= 0.0 { 0.0 } else { libm::expf(-step / seconds) }
}

/// What a time constant in seconds leaves of the way each sample: nothing for no time.
#[inline(always)]
pub(crate) fn left_each_sample(seconds: f32, rate: f32) -> f32 {
    if seconds.is_nan() || seconds <= 0.0 { 0.0 } else { libm::expf(-1.0 / (seconds * rate)) }
}

pub(crate) struct FollowerVoice {
    pub(crate) level: f32,
    rate: f32,
    /// The times the coefficients were worked out for, and the coefficients.
    heard: [f32; 2],
    left: [f32; 2],
}

pub(crate) fn seconds_input(name: &'static str, rest: f32, nudge: f32) -> Input {
    Input::parameter(name, rest, Combines::Adds).unit("seconds").depth(0.0, 0.1).nudged_by(nudge)
}

impl FollowerVoice {
    pub(crate) fn new(rate: f32) -> Self {
        Self { level: 0.0, rate, heard: [f32::NAN; 2], left: [0.0; 2] }
    }

    #[inline]
    pub(crate) fn follow(&mut self, size: f32, attack: f32, release: f32) -> f32 {
        if attack.to_bits() != self.heard[0].to_bits() {
            self.heard[0] = attack;
            self.left[0] = left_each_sample(attack, self.rate);
        }
        if release.to_bits() != self.heard[1].to_bits() {
            self.heard[1] = release;
            self.left[1] = left_each_sample(release, self.rate);
        }
        let left = if size > self.level { self.left[0] } else { self.left[1] };
        self.level = size + (self.level - size) * left;
        self.level
    }
}

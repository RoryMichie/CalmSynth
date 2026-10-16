//! Dynamics: an envelope follower, which turns sound into a modulation, and its following, which
//! the compressors share (engine/src/modules/effects/compressor.rs).
//!
//! They give their times as an envelope's decay is given: the seconds to go 60 dB of the way, a
//! factor of a thousand, to where they are going, c = 10^(-3 / (seconds * rate)) a sample.

use crate::module::{Combines, Input};

/// What a time in seconds leaves of the way each sample: nothing for no time.
#[inline(always)]
fn left_each_sample(seconds: f32, rate: f32) -> f32 {
    if seconds.is_nan() || seconds <= 0.0 {
        0.0
    } else {
        libm::powf(10.0, -3.0 / (seconds * rate))
    }
}

pub(crate) struct FollowerVoice {
    pub(crate) level: f32,
    rate: f32,
    /// The times the coefficients were worked out for, and the coefficients.
    heard: [f32; 2],
    left: [f32; 2],
}

pub(crate) fn seconds_input(name: &'static str, rest: f32, nudge: f32) -> Input {
    Input::parameter(name, rest, Combines::Adds)
        .unit("seconds")
        .depth(0.0, 0.1)
        .nudged_by(nudge)
}

impl FollowerVoice {
    pub(crate) fn new(rate: f32) -> Self {
        Self {
            level: 0.0,
            rate,
            heard: [f32::NAN; 2],
            left: [0.0; 2],
        }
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

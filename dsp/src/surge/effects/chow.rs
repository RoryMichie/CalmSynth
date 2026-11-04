//! Surge XT's CHOW, Jatin Chowdhury's "truculent" distortion, ported from Surge's
//! src/common/dsp/effects/chowdsp/CHOWEffect.cpp (GPL-3.0-or-later; CREDITS.md, section 1). It is
//! a compressor with no memory: every sample past the threshold is brought back towards it by the
//! ratio, on the positive side only, or the negative only when flipped, at four times the rate:
//!
//! ```text
//! y = t + (x - t) / ratio    where x > t            (flipped: where x < -t, about -t)
//! makeup = 4 * 10^((threshold_dB / 12 * (1 / ratio - 1) - 1) / 20)
//! ```
//!
//! The threshold (as a gain) and the ratio glide multiplicatively over 200 samples to each new
//! setting, read once a sample at the host's rate and held over its four oversampled samples;
//! the makeup and the mix move as Surge's smoothed block lines, a quarter of the way each block of
//! 32. The four times rate is chowdsp's oversampling (chowdsp.rs), whose loss of three quarters
//! the makeup's 4 restores. Because the sound is a quarter as loud where it meets the threshold,
//! the threshold acts 12 dB higher than it reads, in Surge as here.
//!
//! Where it differs from Surge: nothing but rounding.
//!
//! Tested below: a loud sine is held near the threshold on one side only, flipped the other; and
//! testing/tests/surge_effects_chow.rs.

use super::chowdsp::{Oversampling4, Smoothed};
use crate::surge::db_to_linear;
use crate::surge::fx::{BLOCK, BlockLine};

/// Surge's threshold, -96 to 0 dB, and ratio, 1 to 20.
pub const LEAST_THRESHOLD: f32 = -96.0;
pub const MOST_RATIO: f32 = 20.0;

/// CHOW's controls at a block's start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// dB, -96 to 0.
    pub threshold: f32,
    /// 1 to 20.
    pub ratio: f32,
    /// 0 to 1.
    pub mix: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Chow {
    os: Oversampling4,
    makeup: BlockLine,
    mix: BlockLine,
    thresh: Smoothed,
    ratio: Smoothed,
    /// Held over each sample's four.
    cur: (f32, f32),
    count: usize,
}

impl Default for Chow {
    fn default() -> Self {
        let mut chow = Self {
            os: Oversampling4::default(),
            makeup: BlockLine::default(),
            mix: BlockLine::default(),
            thresh: Smoothed::multiplicative(1.0),
            ratio: Smoothed::multiplicative(1.0),
            cur: (0.0, 10.0),
            count: 0,
        };
        chow.clear();
        chow
    }
}

#[inline]
fn chow_process(x: f32, thresh: f32, ratio: f32, flip: bool) -> f32 {
    if !flip && x > thresh {
        thresh + (x - thresh) / ratio
    } else if flip && x < -thresh {
        -thresh + (x + thresh) / ratio
    } else {
        x
    }
}

impl Chow {
    /// Surge's init: the oversampling emptied, the makeup at 1 and the mix all wet.
    pub fn clear(&mut self) {
        self.os.reset();
        self.makeup.set_target(1.0);
        self.mix.set_target(1.0);
        self.thresh.reset(200);
        self.ratio.reset(200);
        self.mix.instantize();
        self.count = 0;
    }

    /// One sample of each side; `flip` acts on the negative side instead.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], controls: &Controls, flip: bool) -> [f32; 2] {
        let k = self.count;
        if k == 0 {
            let threshold =
                if controls.threshold.is_finite() { controls.threshold.clamp(LEAST_THRESHOLD, 0.0) } else { 0.0 };
            let ratio = if controls.ratio.is_finite() { controls.ratio.clamp(1.0, MOST_RATIO) } else { 1.0 };
            let makeup = db_to_linear((threshold / 12.0) * ((1.0 / ratio) - 1.0) - 1.0) * 4.0;
            self.makeup.set_target_smoothed(makeup);
            self.thresh.set_target(db_to_linear(threshold));
            self.ratio.set_target(ratio);
            let mix = if controls.mix.is_finite() { controls.mix.clamp(0.0, 1.0) } else { 0.0 };
            self.mix.set_target_smoothed(mix);
        }
        let (mut l, mut r) = self.os.up(x[0], x[1]);
        self.cur = (self.thresh.next(), self.ratio.next());
        for i in 0..4 {
            l[i] = chow_process(l[i], self.cur.0, self.cur.1, flip);
            r[i] = chow_process(r[i], self.cur.0, self.cur.1, flip);
        }
        let (wl, wr) = self.os.down(l, r);
        let m = self.makeup.at(k);
        let out = [self.mix.fade(k, x[0], wl * m), self.mix.fade(k, x[1], wr * m)];
        self.count = (k + 1) % BLOCK;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sine of 4 (1 at the four times rate, which is a quarter as loud) against a threshold of
    /// -12 dB at a ratio of 20: the positive peaks come out near the threshold (times the makeup),
    /// the negative ones untouched (times the makeup); flipped, the other way.
    #[test]
    fn chow_holds_one_side_near_the_threshold() {
        for flip in [false, true] {
            let mut chow = Chow::default();
            let controls = Controls { threshold: -12.0, ratio: 20.0, mix: 1.0 };
            let (mut most, mut least) = (0.0f32, 0.0f32);
            for n in 0..48_000 {
                let x = 4.0 * (n as f32 * 2.0 * std::f32::consts::PI * 100.0 / 48_000.0).sin();
                let y = chow.next([x, x], &controls, flip)[0];
                if n > 24_000 {
                    most = most.max(y);
                    least = least.min(y);
                }
            }
            let makeup = db_to_linear(-1.0 * ((1.0 / 20.0) - 1.0) - 1.0);
            let t = db_to_linear(-12.0);
            let held = (t + (1.0 - t) / 20.0) * 4.0 * makeup;
            let (held_side, free_side) = if flip { (-least, most) } else { (most, -least) };
            assert!((held_side - held).abs() < 0.1, "{flip}: {held_side} vs {held}");
            assert!((free_side - 4.0 * makeup).abs() < 0.1, "{flip}: {free_side} vs {makeup}");
        }
    }
}

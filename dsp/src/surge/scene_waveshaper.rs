//! Surge XT's scene waveshaper, as a voice runs it: ported from Surge's QuadFilterChain.cpp and
//! SurgeVoice.cpp (GPL-3.0-or-later; CREDITS.md, section 1). The shapes are waveshapers.rs; this
//! is what the voice does around them, at twice the host's rate, a block of 64 samples at a time:
//!
//! ```text
//! at each block's start:  drive' = the last block's drive, d = (drive - drive') / 64
//!                         every shape's init set (its antiderivative's first step the curve's)
//! each sample:            lpf = 0.5 (lpf + x)              (not in Stereo or Wide)
//!                         drive' += d
//!                         y = shape(lpf, drive')
//! ```
//!
//! The drive is Surge's in decibels made a gain (`db_to_linear`), taken once a block and slid
//! across it; the first block slides from where the voice began, which is its own drive, so a
//! voice begins at its drive. The one-pole smoothing before the shape, half the last plus half
//! the new, is Surge's in its serial, parallel, and ring configurations; its Stereo and Wide
//! configurations shape the sound unsmoothed. With the shape Off Surge leaves the sound alone.
//!
//! Where it differs from Surge: nothing but what waveshapers.rs lists. The sound before it is
//! held within a million and its drive within a million and finite, against a sound or control
//! that is not a number poisoning the DC blockers.
//!
//! Tested below: the drive slides across a block from the last block's to the new, the
//! smoothing passes a steady sound whole and halves the highest frequency's next sample, each
//! block's first sample of an antiderivative shape is the curve's own, and Off passes the sound.

use super::BLOCK_OS;
use super::waveshapers::{Shape, State, shape};

/// The most a sound or a drive is taken to be, against overflow.
const MOST: f32 = 1.0e6;

/// One voice's scene waveshaper, its two channels with their own state and one drive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneWaveshaper {
    shape: Shape,
    smoothing: bool,
    states: [State; 2],
    lpf: [f32; 2],
    /// The drive now, its step each sample, and the block's target, the next block's start.
    drive: f32,
    step: f32,
    target: f32,
    begun: bool,
    /// Where in its block of 64 the next sample is.
    at: usize,
}

impl SceneWaveshaper {
    /// A waveshaper of `shape`; with `smoothing`, the one-pole before it that Surge's serial,
    /// parallel, and ring configurations have.
    pub fn new(shape: Shape, smoothing: bool) -> Self {
        // The tables made now, not on the audio side.
        super::waveshapers::tables();
        Self {
            shape,
            smoothing,
            states: [State::default(); 2],
            lpf: [0.0; 2],
            drive: 1.0,
            step: 0.0,
            target: 1.0,
            begun: false,
            at: 0,
        }
    }

    pub fn shape(&self) -> Shape {
        self.shape
    }

    /// Begun afresh, as a new voice: the registers and smoothing 0, the next sample a block's
    /// first, and the next drive where it begins.
    pub fn reset(&mut self) {
        *self = Self::new(self.shape, self.smoothing);
    }

    /// Whether the next sample begins a block, when [`begin_block`](Self::begin_block) is due.
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    /// A block begun with the drive `drive`, a gain: Surge's SetQFB.
    pub fn begin_block(&mut self, drive: f32) {
        let drive = if drive.is_finite() { drive.clamp(0.0, MOST) } else { self.target };
        if !self.begun {
            self.target = drive;
            self.begun = true;
        }
        self.drive = self.target;
        self.step = (drive - self.target) * (1.0 / BLOCK_OS as f32);
        self.target = drive;
        for state in &mut self.states {
            state.init = true;
        }
    }

    /// One sample of each channel at twice the host's rate.
    #[inline]
    pub fn next(&mut self, x: [f32; 2]) -> [f32; 2] {
        if !self.begun {
            self.begin_block(1.0);
        }
        self.at = (self.at + 1) % BLOCK_OS;
        self.drive += self.step;
        if self.shape == Shape::None {
            return x;
        }
        let mut out = [0.0f32; 2];
        for c in 0..2 {
            let x = if x[c].is_finite() { x[c].clamp(-MOST, MOST) } else { 0.0 };
            let x = if self.smoothing {
                self.lpf[c] = 0.5 * (self.lpf[c] + x);
                self.lpf[c]
            } else {
                x
            };
            out[c] = shape(self.shape, &mut self.states[c], x, self.drive);
        }
        out
    }

    /// One channel only, the left's state, for a mono sound: as [`next`](Self::next) with the
    /// right ignored.
    #[inline]
    pub fn next_mono(&mut self, x: f32) -> f32 {
        if !self.begun {
            self.begin_block(1.0);
        }
        self.at = (self.at + 1) % BLOCK_OS;
        self.drive += self.step;
        if self.shape == Shape::None {
            return x;
        }
        let x = if x.is_finite() { x.clamp(-MOST, MOST) } else { 0.0 };
        let x = if self.smoothing {
            self.lpf[0] = 0.5 * (self.lpf[0] + x);
            self.lpf[0]
        } else {
            x
        };
        shape(self.shape, &mut self.states[0], x, self.drive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hard, unsmoothed, of a sound of 1/4096 shows the drive itself; it slides from the last
    /// block's to the new by a 64th each sample, the block's last sample at the new.
    #[test]
    fn the_drive_slides_across_each_block() {
        let mut ws = SceneWaveshaper::new(Shape::Hard, false);
        let unit = 1.0 / 4096.0;
        ws.begin_block(2.0);
        for _ in 0..BLOCK_OS {
            assert_eq!(ws.next([unit, unit])[0], 2.0 * unit);
        }
        assert!(ws.at_block_start());
        ws.begin_block(4.0);
        for k in 1..=BLOCK_OS {
            let want = 2.0 + 2.0 * k as f32 / 64.0;
            assert!((ws.next([unit, unit])[0] / unit - want).abs() < 1e-5);
        }
    }

    /// The smoothing passes a steady sound whole once settled, and takes half of each new
    /// sample.
    #[test]
    fn the_smoothing_is_half_the_last_and_half_the_new() {
        let mut ws = SceneWaveshaper::new(Shape::Hard, true);
        ws.begin_block(1.0);
        assert_eq!(ws.next([0.5, -0.5]), [0.25, -0.25]);
        assert_eq!(ws.next([0.5, -0.5]), [0.375, -0.375]);
        for _ in 0..40 {
            ws.next([0.5, -0.5]);
        }
        assert!((ws.next([0.5, -0.5])[0] - 0.5).abs() < 1e-6);
        // Unsmoothed, the sound is shaped as it comes.
        let mut plain = SceneWaveshaper::new(Shape::Hard, false);
        assert_eq!(plain.next([0.5, -0.5]), [0.5, -0.5]);
    }

    /// Each block's first sample of an antiderivative shape is the curve's own, as Surge sets
    /// init at every block; inside a block it is the step's mean.
    #[test]
    fn each_block_begins_with_the_curve() {
        let mut ws = SceneWaveshaper::new(Shape::FullWave, false);
        ws.begin_block(1.0);
        let mut x = 0.0f32;
        for _ in 0..BLOCK_OS {
            x = if x <= 0.0 { 0.6 } else { -0.2 };
            ws.next([x, x]);
        }
        // Across a jump from -0.2 to 0.6 the step is the mean of |x|, 0.25, not 0.6.
        ws.begin_block(1.0);
        let first = ws.next([0.6, 0.6])[0];
        assert_eq!(first, 0.6);
        let second = ws.next([-0.2, -0.2])[0];
        assert!((second - 0.25).abs() < 1e-5, "{second}");
    }

    /// Off passes the sound as it is, smoothing or not.
    #[test]
    fn off_passes_the_sound() {
        let mut ws = SceneWaveshaper::new(Shape::None, true);
        for i in 0..200 {
            let x = (i as f32 * 0.3).sin();
            assert_eq!(ws.next([x, -x]), [x, -x]);
        }
    }

    /// A sound or drive that is not a number does not poison it.
    #[test]
    fn what_is_not_a_number_passes_over() {
        let mut ws = SceneWaveshaper::new(Shape::Cheby2, true);
        ws.begin_block(f32::NAN);
        ws.next([f32::NAN, f32::INFINITY]);
        ws.begin_block(f32::INFINITY);
        for _ in 0..100 {
            assert!(ws.next([0.3, 0.3]).iter().all(|y| y.is_finite()));
        }
    }
}

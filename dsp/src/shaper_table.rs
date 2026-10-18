//! The shaper table: a wavetable read as waveshaping curves (Rory and Claude, 19 October 2026,
//! after Kilohearts' Shaper Table). A frame's 2048 samples are the curve's output at inputs from
//! -1 up to 1, sample j at -1 + 2 j / 2048, a straight line between them, and the end at 1 the
//! line from the last two carried on; so a rising line is the sound as it is, and a falling one
//! turns it over.
//!
//! Past the ends, the overflow: held at the end's value, repeated (the input taken round, so a
//! curve whose ends differ jumps there), or mirrored (the input folded back). Between frames the
//! curve is that share of the way from one to the next, and the smooth is that share of the way
//! from the curve to a smoothed copy of it, a Gaussian blur of [`SMOOTHING`] samples' deviation
//! with the line at each end carried on, so that a straight line stays straight.
//!
//! Antialiased as dsp/src/shaper.rs is, by the first antiderivative (Parker, Esqueda, and Bilbao
//! 2016): the mean of the curve along the line from the sample before. A curve's antiderivative
//! is its running sum, made once; and as an antiderivative is linear in the curve, the blends
//! between frames and smoothings are blends of theirs, so a morph costs no more. Beyond the ends:
//!
//! ```text
//! I = F(1) - F(-1), the area under one curve, F(-1) = 0
//! hold     F(x) = f(-1) (x + 1) below -1, I + f(1) (x - 1) above 1
//! repeat   k = floor((x + 1) / 2), r = x - 2k:   F(x) = k I + F(r)
//! mirror   k = floor((x + 1) / 4), r = x - 4k:   F(x) = 2k I + F(r) for r up to 1,
//!                                                       2k I + 2 I - F(2 - r) beyond
//! ```
//!
//! It is half a sample late and dulls the top a little, (1 + z^-1) / 2 for a straight line,
//! -3 dB at a quarter of the rate it runs at: oversampled, well above hearing.

use crate::fft::RealInverse;
use crate::wavetable::{FRAME, FRAME_BITS, Wavetable};

/// The places a curve is kept at: every sample of a frame and the end at 1.
pub const POINTS: usize = FRAME + 1;
/// The smoothed copy's blur, its deviation in samples of the curve.
pub const SMOOTHING: f32 = 24.0;
const STEP: f64 = 2.0 / FRAME as f64;

/// What happens past the curve's ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overflow {
    Repeat,
    Hold,
    Mirror,
}

/// A table's curves, made once: each frame's, sharp and smoothed, and their running sums.
pub struct Curves {
    frames: usize,
    /// Frame by kind (sharp, smoothed) by point.
    values: Box<[f32]>,
    sums: Box<[f64]>,
}

impl std::fmt::Debug for Curves {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Curves of {} frames", self.frames)
    }
}

/// The curves a sample is read from, and how much of each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weights {
    curves: [usize; 4],
    shares: [f64; 4],
}

impl Curves {
    /// The curves of `table`, each frame turned by `phase` of a cycle first.
    pub fn new(table: &Wavetable, phase: f32) -> Self {
        let frames = table.frames();
        let mut values = vec![0.0f32; frames * 2 * POINTS];
        let mut sums = vec![0.0f64; frames * 2 * POINTS];
        let inverse = RealInverse::new(FRAME_BITS);
        let (mut samples, mut scratch) = (vec![0.0; FRAME], vec![0.0; FRAME]);
        let turn = if phase.is_nan() { 0 } else { (phase.rem_euclid(1.0) * FRAME as f32).round() as usize % FRAME };
        let blur = gaussian();
        for frame in 0..frames {
            inverse.run(table.spectrum(frame), &mut samples, &mut scratch);
            let sharp = &mut values[(frame * 2) * POINTS..(frame * 2 + 1) * POINTS];
            for (j, point) in sharp.iter_mut().take(FRAME).enumerate() {
                *point = samples[(j + turn) % FRAME];
            }
            sharp[FRAME] = 2.0 * sharp[FRAME - 1] - sharp[FRAME - 2];
            let sharp = sharp.to_vec();
            let smooth = &mut values[(frame * 2 + 1) * POINTS..(frame * 2 + 2) * POINTS];
            // The line at each end carried on, so a straight line blurs to itself.
            let at = |j: isize| -> f32 {
                let last = (POINTS - 1) as isize;
                if j < 0 {
                    sharp[0] + (sharp[1] - sharp[0]) * j as f32
                } else if j > last {
                    sharp[last as usize] + (sharp[last as usize] - sharp[last as usize - 1]) * (j - last) as f32
                } else {
                    sharp[j as usize]
                }
            };
            let reach = (blur.len() / 2) as isize;
            for (j, point) in smooth.iter_mut().enumerate() {
                *point = blur.iter().enumerate().map(|(i, w)| w * at(j as isize + i as isize - reach)).sum();
            }
        }
        for curve in 0..frames * 2 {
            let points = &values[curve * POINTS..(curve + 1) * POINTS];
            let running = &mut sums[curve * POINTS..(curve + 1) * POINTS];
            for j in 1..POINTS {
                running[j] = running[j - 1] + 0.5 * STEP * (f64::from(points[j - 1]) + f64::from(points[j]));
            }
        }
        Self { frames, values: values.into_boxed_slice(), sums: sums.into_boxed_slice() }
    }

    /// Bytes the curves of a table of `frames` take, and what making them borrows and gives
    /// back: none of that is kept.
    pub fn memory(frames: usize) -> usize {
        frames * 2 * POINTS * (size_of::<f32>() + size_of::<f64>())
    }

    pub fn frames(&self) -> usize {
        self.frames
    }

    /// The curves at `position`, from 0 at the first frame to 1 at the last, smoothed by
    /// `smooth`, from 0 to 1.
    #[inline]
    pub fn weights(&self, position: f32, smooth: f32) -> Weights {
        let last = self.frames - 1;
        let position = if position.is_nan() { 0.0 } else { position.clamp(0.0, 1.0) };
        let at = position * last as f32;
        let below = (at as usize).min(last);
        let above = (below + 1).min(last);
        let t = f64::from(at - below as f32);
        let s = f64::from(if smooth.is_nan() { 0.0 } else { smooth.clamp(0.0, 1.0) });
        Weights {
            curves: [below * 2, below * 2 + 1, above * 2, above * 2 + 1],
            shares: [(1.0 - t) * (1.0 - s), (1.0 - t) * s, t * (1.0 - s), t * s],
        }
    }

    fn values(&self, curve: usize) -> &[f32] {
        &self.values[curve * POINTS..(curve + 1) * POINTS]
    }

    fn sums(&self, curve: usize) -> &[f64] {
        &self.sums[curve * POINTS..(curve + 1) * POINTS]
    }

    /// One curve at `x` from -1 to 1, and its antiderivative there.
    #[inline]
    fn within(&self, curve: usize, x: f64) -> (f64, f64) {
        let (values, sums) = (self.values(curve), self.sums(curve));
        let place = ((x + 1.0) / STEP).clamp(0.0, FRAME as f64);
        let j = (place as usize).min(FRAME - 1);
        let t = place - j as f64;
        let (a, b) = (f64::from(values[j]), f64::from(values[j + 1]));
        (a + (b - a) * t, sums[j] + STEP * (a * t + (b - a) * t * t / 2.0))
    }

    /// The blended curve at `x`, past the ends as `overflow` says.
    #[inline]
    pub fn level(&self, weights: &Weights, x: f64, overflow: Overflow) -> f64 {
        let x = match overflow {
            Overflow::Hold => x.clamp(-1.0, 1.0),
            Overflow::Repeat => x - 2.0 * ((x + 1.0) / 2.0).floor(),
            Overflow::Mirror => {
                let r = x - 4.0 * ((x + 1.0) / 4.0).floor();
                if r <= 1.0 { r } else { 2.0 - r }
            }
        };
        self.blend(weights, |curve| self.within(curve, x).0)
    }

    /// The blended curve's antiderivative at `x`, 0 at -1, past the ends as `overflow` says.
    #[inline]
    pub fn integral(&self, weights: &Weights, x: f64, overflow: Overflow) -> f64 {
        self.blend(weights, |curve| {
            let whole = self.sums(curve)[FRAME];
            match overflow {
                Overflow::Hold if x < -1.0 => f64::from(self.values(curve)[0]) * (x + 1.0),
                Overflow::Hold if x > 1.0 => whole + f64::from(self.values(curve)[FRAME]) * (x - 1.0),
                Overflow::Hold => self.within(curve, x).1,
                Overflow::Repeat => {
                    let k = ((x + 1.0) / 2.0).floor();
                    k * whole + self.within(curve, x - 2.0 * k).1
                }
                Overflow::Mirror => {
                    let k = ((x + 1.0) / 4.0).floor();
                    let r = x - 4.0 * k;
                    if r <= 1.0 {
                        2.0 * k * whole + self.within(curve, r).1
                    } else {
                        2.0 * k * whole + 2.0 * whole - self.within(curve, 2.0 - r).1
                    }
                }
            }
        })
    }

    #[inline(always)]
    fn blend(&self, weights: &Weights, of: impl Fn(usize) -> f64) -> f64 {
        let mut sum = 0.0;
        for (&curve, &share) in weights.curves.iter().zip(&weights.shares) {
            if share != 0.0 {
                sum += share * of(curve);
            }
        }
        sum
    }
}

/// The blur's weights, summing to 1, out to three deviations either side.
fn gaussian() -> Vec<f32> {
    let reach = (3.0 * SMOOTHING).ceil() as isize;
    let raw: Vec<f32> =
        (-reach..=reach).map(|i| libm::expf(-0.5 * (i as f32 / SMOOTHING) * (i as f32 / SMOOTHING))).collect();
    let total: f32 = raw.iter().sum();
    raw.into_iter().map(|w| w / total).collect()
}

/// One channel's antialiased shaping: the sample before, remembered.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Antialiased {
    before: f64,
}

impl Antialiased {
    pub fn new() -> Self {
        Self::default()
    }

    /// The shaped sample for `x`: the mean of the curve along the line from the sample before.
    #[inline]
    pub fn next(&mut self, curves: &Curves, weights: &Weights, x: f32, overflow: Overflow) -> f32 {
        let x = if x.is_finite() { f64::from(x) } else { 0.0 };
        let before = self.before;
        self.before = x;
        let difference = x - before;
        let y = if difference.abs() > 1e-6 {
            (curves.integral(weights, x, overflow) - curves.integral(weights, before, overflow)) / difference
        } else {
            curves.level(weights, 0.5 * (x + before), overflow)
        };
        y as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table of frames, each a curve of the input u from -1 to 1.
    fn table(curves: &[fn(f32) -> f32]) -> Wavetable {
        let frames: Vec<Vec<f32>> = curves
            .iter()
            .map(|curve| (0..FRAME).map(|j| curve(-1.0 + 2.0 * j as f32 / FRAME as f32)).collect())
            .collect();
        Wavetable::from_frames(&frames)
    }

    #[test]
    fn a_rising_line_is_the_sound_half_a_sample_late() {
        let curves = Curves::new(&table(&[|u| u]), 0.0);
        let weights = curves.weights(0.0, 0.0);
        let mut shaper = Antialiased::new();
        let input: Vec<f32> = (0..200).map(|n| 0.9 * (n as f32 * 0.07).sin()).collect();
        let mut before = 0.0;
        for &x in &input {
            let y = shaper.next(&curves, &weights, x, Overflow::Hold);
            assert!((y - 0.5 * (x + before)).abs() < 1e-5, "{y} for {x}");
            before = x;
        }
        // Smoothed, a line is still itself.
        let smooth = curves.weights(0.0, 1.0);
        for x in [-1.0, -0.5, 0.0, 0.3, 1.0] {
            assert!((curves.level(&smooth, x, Overflow::Hold) - x).abs() < 1e-4, "{x}");
        }
    }

    #[test]
    fn the_overflow_holds_repeats_or_mirrors() {
        let curves = Curves::new(&table(&[|u| u]), 0.0);
        let weights = curves.weights(0.0, 0.0);
        let at = |x, overflow| curves.level(&weights, x, overflow);
        assert!((at(1.5, Overflow::Hold) - 1.0).abs() < 1e-6);
        assert!((at(1.5, Overflow::Repeat) + 0.5).abs() < 1e-6);
        assert!((at(1.5, Overflow::Mirror) - 0.5).abs() < 1e-6);
        assert!((at(-2.5, Overflow::Mirror) - 0.5).abs() < 1e-6);
        // Each antiderivative's slope is the curve, past the ends too.
        for overflow in [Overflow::Hold, Overflow::Repeat, Overflow::Mirror] {
            for x in [-3.3, -1.7, -0.2, 0.6, 1.4, 2.9, 5.1] {
                let h = 1e-4;
                let slope = (curves.integral(&weights, x + h, overflow) - curves.integral(&weights, x - h, overflow))
                    / (2.0 * h);
                assert!((slope - at(x, overflow)).abs() < 1e-3, "{overflow:?} at {x}: {slope}");
            }
        }
    }

    #[test]
    fn between_frames_the_curve_is_between_them() {
        let curves = Curves::new(&table(&[|u| u, |u| -u]), 0.0);
        let halfway = curves.weights(0.5, 0.0);
        assert!(curves.level(&halfway, 0.7, Overflow::Hold).abs() < 1e-6);
        let quarter = curves.weights(0.25, 0.0);
        assert!((curves.level(&quarter, 0.8, Overflow::Hold) - 0.4).abs() < 1e-5);
    }

    #[test]
    fn a_soft_curve_antialiased_is_near_the_curve_for_a_slow_sound() {
        let curves = Curves::new(&table(&[|u| (3.0 * u).tanh()]), 0.0);
        let weights = curves.weights(0.0, 0.0);
        let mut shaper = Antialiased::new();
        for n in 0..400 {
            let x = (n as f32 * 0.01).sin();
            let y = shaper.next(&curves, &weights, x, Overflow::Hold);
            if n > 0 {
                let mid = (((n - 1) as f32 * 0.01).sin() + x) / 2.0;
                assert!((y - (3.0 * mid).tanh()).abs() < 2e-3, "{n}: {y}");
            }
        }
    }
}

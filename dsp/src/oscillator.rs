//! An oscillator: a phase, and a shape read from it.

/// What an oscillator's wave looks like. Each swings from -1 to 1 and begins its cycle at 0 or
/// at a jump: the sine and the triangle rise from 0, the saw rises from -1, and the square is
/// high for the first half of its cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Sine,
    Triangle,
    Saw,
    Square,
}

/// An oscillator with phase modulation, which runs forwards or backwards.
///
/// Phase is kept in cycles, in double precision, so that pitch does not drift over a long note.
///
/// The saw and the square jump, and the triangle turns a corner. Each is corrected near where
/// it does, over one sample either side, by polyBLEP for a jump and its integral, polyBLAMP, for
/// a corner. The correction is as wide as one sample whatever the frequency, so at the rate of
/// an LFO it touches two samples of a step and is the plain shape in all but name; the same
/// oscillator serves as a modulator and as a sound.
///
/// How far the phase moved between two samples is found from where it was read, the phase
/// offset included, so that phase modulation is corrected too. A step of more than half a cycle
/// is above half the sample rate, where no correction helps, and is taken as half a cycle.
#[derive(Clone, Copy, Debug, Default)]
pub struct Oscillator {
    phase: f64,
    /// Where the wave was read at the sample before, if there was one.
    last: Option<f64>,
}

impl Oscillator {
    /// Whether the two are in the same state to the bit, so that the same input gives the same
    /// output from either.
    pub fn same_as(&self, other: &Self) -> bool {
        self.phase.to_bits() == other.phase.to_bits()
            && self.last.map(f64::to_bits) == other.last.map(f64::to_bits)
    }

    pub const fn new() -> Self {
        Self {
            phase: 0.0,
            last: None,
        }
    }

    /// The next sample. `increment` is frequency over sample rate, in cycles per sample, and
    /// may be negative; `offset` is added to the phase for this sample only, in cycles.
    pub fn next(&mut self, shape: Shape, increment: f64, offset: f64) -> f32 {
        self.advance(shape, increment, offset)
    }

    /// Fills `made` with the next samples, the same to the bit as so many calls of
    /// [`Oscillator::next`]: sample n at a frequency of `hertz[n]`, where a sample lasts
    /// `period` seconds, and with `offsets[n]` added to the phase.
    ///
    /// It goes a run of up to 32 samples at a time, in three passes. The phase is carried from
    /// sample to sample, and nothing else is; so the first pass finds where each sample is read,
    /// the second how far the phase moved to get there, and the third reads the shape at each,
    /// which no sample waits on another for, and which the processor can therefore overlap.
    pub fn fill(
        &mut self,
        shape: Shape,
        made: &mut [f32],
        hertz: &[f32],
        period: f64,
        offsets: &[f32],
    ) {
        const RUN: usize = 32;
        if let ([made], [hertz], [offset]) = (&mut *made, hertz, offsets) {
            // One sample, as a module on a cycle is asked for: the passes would cost more than
            // they save.
            *made = self.advance(shape, f64::from(*hertz) * period, f64::from(*offset));
            return;
        }
        let runs = made
            .chunks_mut(RUN)
            .zip(hertz.chunks(RUN).zip(offsets.chunks(RUN)));
        for (made, (hertz, offsets)) in runs {
            let length = made.len();
            let mut at = [0.0f64; RUN];
            for ((at, &hertz), &offset) in at.iter_mut().zip(hertz).zip(offsets) {
                *at = self.phase + f64::from(offset);
                self.phase = wrap(self.phase + f64::from(hertz) * period);
            }
            if shape == Shape::Sine {
                // A sine has no jump to correct, and needs nothing of the second pass.
                self.last = Some(at[length - 1]);
                for (sample, &at) in made.iter_mut().zip(&at[..length]) {
                    *sample = sin_of_cycles(at);
                }
                continue;
            }
            let mut dt = [0.0f64; RUN];
            let mut last = self.last.unwrap_or(at[0] - f64::from(hertz[0]) * period);
            let first = self.last.is_none();
            for (index, (dt, &at)) in dt.iter_mut().zip(&at[..length]).enumerate() {
                let step = if index == 0 && first {
                    f64::from(hertz[0]) * period
                } else {
                    let step = at - last;
                    step - nearest(step)
                };
                *dt = step.abs().min(0.5);
                last = at;
            }
            self.last = Some(last);
            let read = at[..length].iter().zip(&dt[..length]);
            match shape {
                Shape::Sine => unreachable!("a sine is made above"),
                Shape::Triangle => {
                    for (sample, (&at, &dt)) in made.iter_mut().zip(read) {
                        *sample = triangle(at, dt) as f32;
                    }
                }
                Shape::Saw => {
                    for (sample, (&at, &dt)) in made.iter_mut().zip(read) {
                        *sample = saw(at, dt) as f32;
                    }
                }
                Shape::Square => {
                    for (sample, (&at, &dt)) in made.iter_mut().zip(read) {
                        *sample = square(at, dt) as f32;
                    }
                }
            }
        }
    }

    fn advance(&mut self, shape: Shape, increment: f64, offset: f64) -> f32 {
        let at = self.phase + offset;
        let step = match self.last {
            // The phase is kept within a cycle, so the two may be whole cycles apart.
            Some(last) => {
                let step = at - last;
                step - nearest(step)
            }
            None => increment,
        };
        self.last = Some(at);
        let dt = step.abs().min(0.5);
        let sample = match shape {
            Shape::Sine => f64::from(sin_of_cycles(at)),
            Shape::Saw => saw(at, dt),
            Shape::Square => square(at, dt),
            Shape::Triangle => triangle(at, dt),
        };
        self.phase = wrap(self.phase + increment);
        sample as f32
    }
}

/// A phase brought back within its cycle. Most of the time it is there already and is left as
/// it is, which is what taking its floor away would give.
///
/// Each sample's phase waits on the one before, so this is the one chain in the oscillator that
/// cannot be overlapped. The wrapping is kept out of line so that the check is a branch, which
/// the processor predicts and runs ahead of, rather than a select, which it must wait for; the
/// chain is then one addition a sample.
#[inline(always)]
fn wrap(phase: f64) -> f64 {
    if (0.0..1.0).contains(&phase) {
        phase
    } else {
        rewrap(phase)
    }
}

#[cold]
#[inline(never)]
fn rewrap(phase: f64) -> f64 {
    phase - phase.floor()
}

/// The whole number nearest `x`, a half going up.
#[inline(always)]
fn nearest(x: f64) -> f64 {
    (x + 0.5).floor()
}

#[inline(always)]
fn saw(at: f64, dt: f64) -> f64 {
    let t = at - at.floor();
    2.0 * t - 1.0 - blep(t, dt)
}

#[inline(always)]
fn square(at: f64, dt: f64) -> f64 {
    let t = at - at.floor();
    let plain = if t < 0.5 { 1.0 } else { -1.0 };
    let half = t + 0.5;
    plain + blep(t, dt) - blep(half - half.floor(), dt)
}

#[inline(always)]
fn triangle(at: f64, dt: f64) -> f64 {
    let t = at - at.floor();
    let plain = if t < 0.25 {
        4.0 * t
    } else if t < 0.75 {
        2.0 - 4.0 * t
    } else {
        4.0 * t - 4.0
    };
    // The slope, per sample, falls by 8 dt at the peak and rises by as much at the trough,
    // whichever way the phase is going.
    plain - 8.0 * dt * blamp(t, 0.25, dt) + 8.0 * dt * blamp(t, 0.75, dt)
}

/// The sine of so many cycles: sin(2 pi x).
///
/// Where in its cycle `x` is, is found in double precision, which the phase needs; the cycle is
/// folded to the quarter either side of 0, and there the sine is its Taylor series to the 11th
/// power, in single precision, whose error is below 6e-8, about what an f32 can show. It is plain
/// arithmetic in a fixed order, so the same on every machine, and cheaper than a general sine,
/// which must first find where in its cycle an argument of any size is. It has no branch, so
/// that a run of them can be computed side by side, four at once in single precision.
#[inline(always)]
pub fn sin_of_cycles(x: f64) -> f32 {
    let u = (x - nearest(x)) as f32;
    let a = u.abs();
    let z = std::f32::consts::TAU * a.min(0.5 - a);
    let z2 = z * z;
    let sine = z
        * (1.0
            + z2 * (-1.0 / 6.0
                + z2 * (1.0 / 120.0
                    + z2 * (-1.0 / 5040.0 + z2 * (1.0 / 362_880.0 + z2 * (-1.0 / 39_916_800.0))))));
    sine.copysign(u)
}

/// What to take from a wave that jumps down by 2 where its phase passes 0, at phase `t`, when the
/// phase moves `dt` a sample. Two samples are touched, the one either side of the jump.
fn blep(t: f64, dt: f64) -> f64 {
    if t < dt {
        let x = t / dt;
        2.0 * x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + 2.0 * x + 1.0
    } else {
        0.0
    }
}

/// What to add to a wave for each unit its slope, per sample, rises by at phase `corner`, read
/// at phase `t`, when the phase moves `dt` a sample. It is the integral of the polyBLEP's, and
/// the same on both sides: (1 - |x|) cubed over 6, where x is how many samples away the corner
/// is.
fn blamp(t: f64, corner: f64, dt: f64) -> f64 {
    let apart = t - corner;
    let apart = (apart - nearest(apart)).abs();
    if apart < dt {
        let x = 1.0 - apart / dt;
        x * x * x / 6.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;

    fn run(shape: Shape, increment: f64, samples: usize) -> Vec<f32> {
        let mut oscillator = Oscillator::new();
        (0..samples)
            .map(|_| oscillator.next(shape, increment, 0.0))
            .collect()
    }

    #[test]
    fn the_sine_of_cycles_is_the_sine() {
        for n in -40_000..40_000 {
            let x = f64::from(n) * 0.000_123_7;
            let error = (f64::from(sin_of_cycles(x)) - libm::sin(TAU * x)).abs();
            assert!(error < 2e-7, "{error} at {x}");
        }
    }

    #[test]
    fn a_run_is_so_many_samples() {
        let hertz = [440.0, 450.0, 460.0, 470.0];
        let offsets = [0.0, 0.1, -0.2, 0.3];
        for shape in [Shape::Sine, Shape::Triangle, Shape::Saw, Shape::Square] {
            let mut one = Oscillator::new();
            let mut run = Oscillator::new();
            let mut made = [0.0; 4];
            run.fill(shape, &mut made, &hertz, 1.0 / 48_000.0, &offsets);
            for (sample, (&hertz, &offset)) in made.iter().zip(hertz.iter().zip(&offsets)) {
                let alone = one.next(shape, f64::from(hertz) / 48_000.0, f64::from(offset));
                assert_eq!(sample.to_bits(), alone.to_bits(), "{shape:?}");
            }
        }
    }

    #[test]
    fn a_quarter_of_the_sample_rate_visits_the_four_corners() {
        let samples = run(Shape::Sine, 0.25, 8);
        let corners = [0.0, 1.0, 0.0, -1.0, 0.0, 1.0, 0.0, -1.0];
        for (sample, corner) in samples.iter().zip(corners) {
            assert!((sample - corner).abs() < 1e-6, "{sample} is not {corner}");
        }
    }

    #[test]
    fn an_offset_of_a_quarter_cycle_is_a_cosine() {
        let mut oscillator = Oscillator::new();
        assert!((oscillator.next(Shape::Sine, 0.0, 0.25) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn slowly_every_shape_is_its_plain_self_away_from_its_jumps() {
        // 1 Hz at 48 kHz.
        let increment = 1.0 / 48_000.0;
        let plain = |shape, t: f64| match shape {
            Shape::Saw => 2.0 * t - 1.0,
            Shape::Square => {
                if t < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Shape::Triangle => 1.0 - 4.0 * (t - 0.25 - (t - 0.25).round()).abs(),
            Shape::Sine => libm::sin(TAU * t),
        };
        for shape in [Shape::Sine, Shape::Triangle, Shape::Saw, Shape::Square] {
            let samples = run(shape, increment, 48_000);
            let mut touched = 0;
            for (n, &sample) in samples.iter().enumerate() {
                let t = n as f64 * increment;
                if (f64::from(sample) - plain(shape, t)).abs() > 1e-5 {
                    touched += 1;
                }
            }
            // A jump touches the sample either side of it.
            assert!(touched <= 4, "{shape:?} differs at {touched} samples");
        }
    }

    #[test]
    fn a_saw_is_halfway_at_its_jump() {
        let mut oscillator = Oscillator::new();
        let increment = 0.01;
        for _ in 0..100 {
            oscillator.next(Shape::Saw, increment, 0.0);
        }
        // The phase is at 0 again, where the plain saw jumps from 1 to -1.
        assert!(oscillator.next(Shape::Saw, increment, 0.0).abs() < 1e-6);
    }

    #[test]
    fn backwards_is_forwards_reversed() {
        let increment = 0.013;
        let mut forwards = Oscillator::new();
        let mut backwards = Oscillator::new();
        for shape in [Shape::Triangle, Shape::Saw, Shape::Square] {
            let ahead: Vec<f32> = (0..200)
                .map(|_| forwards.next(shape, increment, 0.0))
                .collect();
            // Run back over the same phases in the other order: from 199 steps along, going
            // back a step at a time.
            let mut behind: Vec<f32> = (0..200)
                .map(|_| backwards.next(shape, -increment, 199.0 * increment))
                .collect();
            behind.reverse();
            for (a, b) in ahead.iter().zip(&behind).skip(1) {
                assert!((a - b).abs() < 1e-4, "{shape:?}: {a} and {b}");
            }
            forwards = Oscillator::new();
            backwards = Oscillator::new();
        }
    }

    #[test]
    fn a_phase_moved_along_at_the_frequency_is_corrected_as_twice_the_frequency() {
        let increment = 0.013;
        for shape in [Shape::Triangle, Shape::Saw, Shape::Square] {
            let mut pushed = Oscillator::new();
            let mut doubled = Oscillator::new();
            for n in 0..200 {
                let offset = n as f64 * increment;
                let a = pushed.next(shape, increment, offset);
                let b = doubled.next(shape, 2.0 * increment, 0.0);
                assert!((a - b).abs() < 1e-4, "{shape:?} at {n}: {a} and {b}");
            }
        }
    }

    #[test]
    fn corrected_shapes_alias_less_than_plain_ones() {
        // A saw at 5 kHz at 48 kHz: its eleventh harmonic onwards fold back below 20 kHz. Measure
        // what lies between the harmonics, where only folding puts anything.
        let increment = 5_000.0 / 48_000.0;
        let length = 4800;
        let corrected = run(Shape::Saw, increment, length);
        let plain: Vec<f32> = (0..length)
            .map(|n| {
                let t = n as f64 * increment;
                (2.0 * (t - t.floor()) - 1.0) as f32
            })
            .collect();
        // 10 Hz bins; harmonics are at multiples of 500 bins. 1234 Hz is between them.
        let at = |samples: &[f32], bin: f64| {
            let (mut re, mut im) = (0.0, 0.0);
            for (n, &sample) in samples.iter().enumerate() {
                let angle = TAU * bin * n as f64 / length as f64;
                re += f64::from(sample) * libm::cos(angle);
                im += f64::from(sample) * libm::sin(angle);
            }
            libm::sqrt(re * re + im * im)
        };
        let folded: f64 = (0..480)
            .map(|bin| bin as f64)
            .filter(|bin| bin % 500.0 != 0.0)
            .map(|bin| at(&corrected, bin))
            .sum();
        let folded_plain: f64 = (0..480)
            .map(|bin| bin as f64)
            .filter(|bin| bin % 500.0 != 0.0)
            .map(|bin| at(&plain, bin))
            .sum();
        assert!(
            folded * 4.0 < folded_plain,
            "{folded} is not a quarter of {folded_plain}"
        );
    }
}

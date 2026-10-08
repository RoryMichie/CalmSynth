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

/// Whether a wave's jumps and corners are smoothed over the sample either side, so that a sound
/// does not alias, or left plain, so that a modulator is exactly its shape at every sample.
///
/// Smoothed, a saw's two samples nearest its jump are pulled toward the middle, as far as 0
/// where a sample falls on the jump, whatever the frequency: as a sound that is nothing, but
/// anything that reads the value, a fade that is to be 0 at both ends, a sample and hold, a
/// comparator, sees a value the ramp never has, once a cycle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Smoothing {
    #[default]
    Smooth,
    None,
}

/// A whole cycle, in the units a phase is kept in.
pub const CYCLE: f64 = 18_446_744_073_709_551_616.0;

/// A phase: where in its cycle a wave is, as a whole number of 2^64 parts of the cycle. It wraps
/// round of itself, as the number overflows, so that keeping it within its cycle costs nothing;
/// and a difference of two phases, taken as signed, is how far one is from the other the short
/// way round.
///
/// Each sample's step is rounded to a whole number of parts, so a frequency is out by at most
/// half a part in its step: 0.5 / (f / rate * 2^64). Vital keeps its phase in 32 bits, where that
/// is 56 parts in a million for a 0.1 Hz LFO at 48 kHz, a tenth of a cent; in 64 bits it is
/// about 1e-14, and costs no more.
pub type Phase = u64;

/// So many cycles as a phase, wrapped round into the cycle, as far as a double holds it. Not for
/// every sample: see [`step_of`] and [`offset_of`] for that.
pub fn phase_of_cycles(cycles: f64) -> Phase {
    // Within half a cycle of nothing, the conversion to a signed whole number cannot overflow.
    let within = cycles - nearest(cycles);
    (within * CYCLE) as i64 as Phase
}

/// How far a phase moves in a sample, from cycles a sample. Below half the sample rate that is
/// under half a cycle and converts exactly; above, the step is taken as half a cycle, which is
/// all a sampled wave can show in any case.
#[inline(always)]
pub fn step_of(cycles: f64) -> Phase {
    (cycles * CYCLE) as i64 as Phase
}

/// A phase offset, from cycles. The whole cycles are taken off first, which in single precision
/// is exact; what is left, within half a cycle of nothing, is converted to 2^32 parts of a cycle,
/// as finely as a single-precision offset holds it. Each step has an instruction that does four
/// at once, so a run of offsets converts side by side.
#[inline(always)]
pub fn offset_of(cycles: f32) -> Phase {
    let within = cycles - cycles.round_ties_even();
    ((within * 4_294_967_296.0) as i32 as i64 as Phase) << 32
}

/// A phase as a share of its cycle, from 0 up to 1, to the 53 bits a double holds.
#[inline(always)]
fn share(phase: Phase) -> f64 {
    (phase >> 11) as f64 * (2048.0 / CYCLE)
}

/// How far `to` is from `from`, in cycles, the short way round: from -0.5 up to 0.5.
#[inline(always)]
fn apart(from: Phase, to: Phase) -> f64 {
    to.wrapping_sub(from) as i64 as f64 / CYCLE
}

/// An oscillator with phase modulation, which runs forwards or backwards.
///
/// The saw and the square jump, and the triangle turns a corner. With [`Smoothing::Smooth`]
/// each is corrected near where it does, over one sample either side, by polyBLEP for a jump
/// and its integral, polyBLAMP, for a corner. The correction is as wide as one sample whatever
/// the frequency, so at the rate of an LFO it touches two samples a cycle, which is nothing as
/// a wave but a wrong value once a cycle to anything that reads the modulator's level; a
/// modulator takes [`Smoothing::None`] and is its plain shape at every sample.
///
/// How far the phase moved between two samples is found from where it was read, the phase
/// offset included, so that phase modulation is corrected too. A step of more than half a cycle
/// is above half the sample rate, where no correction helps, and is taken as half a cycle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Oscillator {
    phase: Phase,
    /// Where the wave was read at the sample before, if there was one.
    last: Option<Phase>,
}

impl Oscillator {
    /// Whether the two are in the same state, so that the same input gives the same output
    /// from either.
    pub fn same_as(&self, other: &Self) -> bool {
        self == other
    }

    pub const fn new() -> Self {
        Self {
            phase: 0,
            last: None,
        }
    }

    /// The next sample. `increment` is frequency over sample rate, in cycles per sample, and
    /// may be negative; `offset` is added to the phase for this sample only, in cycles, as
    /// [`offset_of`] takes it.
    pub fn next(&mut self, shape: Shape, smoothing: Smoothing, increment: f64, offset: f32) -> f32 {
        self.advance(shape, smoothing, step_of(increment), offset_of(offset))
    }

    /// Fills `made` with the next samples, the same to the bit as so many calls of
    /// [`Oscillator::next`]: sample n at a frequency of `hertz[n]`, where a sample lasts
    /// `period` seconds, and with `offsets[n]` added to the phase.
    ///
    /// It goes a run of up to 32 samples at a time, in two passes. The phase is carried from
    /// sample to sample, and nothing else is; so the first pass finds where each sample is read,
    /// which is one addition a sample, and the second reads the shape at each, which no sample
    /// waits on another for, and which the processor can therefore overlap.
    pub fn fill(
        &mut self,
        shape: Shape,
        smoothing: Smoothing,
        made: &mut [f32],
        hertz: &[f32],
        period: f64,
        offsets: &[f32],
    ) {
        const RUN: usize = 32;
        let increment = |hertz: f32| step_of(f64::from(hertz) * period);
        if let ([made], [hertz], [offset]) = (&mut *made, hertz, offsets) {
            // One sample, as a module on a cycle is asked for: the passes would cost more than
            // they save.
            *made = self.advance(shape, smoothing, increment(*hertz), offset_of(*offset));
            return;
        }
        let runs = made
            .chunks_mut(RUN)
            .zip(hertz.chunks(RUN).zip(offsets.chunks(RUN)));
        for (made, (hertz, offsets)) in runs {
            let length = made.len();
            // A conversion into the phase's whole numbers goes one value at a time, so each is
            // made again only where its input differs from the sample before; a pitch at rest,
            // or an offset nothing moves, is converted once a run.
            let mut steps = [0 as Phase; RUN];
            let (mut hertz_was, mut step) = (hertz[0], increment(hertz[0]));
            for (made, &hertz) in steps.iter_mut().zip(hertz) {
                if hertz.to_bits() != hertz_was.to_bits() {
                    (hertz_was, step) = (hertz, increment(hertz));
                }
                *made = step;
            }
            let mut shifts = [0 as Phase; RUN];
            for (made, &offset) in shifts.iter_mut().zip(offsets) {
                *made = offset_of(offset);
            }
            let mut at = [0 as Phase; RUN];
            for ((at, &step), &shift) in at.iter_mut().zip(&steps).zip(&shifts).take(length) {
                *at = self.phase.wrapping_add(shift);
                self.phase = self.phase.wrapping_add(step);
            }
            let at = &at[..length];
            let before = self.last;
            self.last = Some(at[length - 1]);
            if shape == Shape::Sine {
                // A sine has no jump to correct, and needs nothing of how far the phase moved.
                for (sample, &at) in made.iter_mut().zip(at) {
                    *sample = sin_of_phase(at);
                }
                continue;
            }
            // A step of 0 corrects nothing: plain, the shape is read at its step of 0.
            let mut dt = [0.0f64; RUN];
            if smoothing == Smoothing::Smooth {
                for (n, dt) in dt.iter_mut().enumerate().take(length) {
                    let step = match (n, before) {
                        (0, None) => steps[0] as i64 as f64 / CYCLE,
                        (0, Some(before)) => apart(before, at[0]),
                        _ => apart(at[n - 1], at[n]),
                    };
                    *dt = step.abs().min(0.5);
                }
            }
            let read = at.iter().copied().zip(&dt[..length]);
            match shape {
                Shape::Sine => unreachable!("a sine is made above"),
                Shape::Triangle => {
                    for (sample, (at, &dt)) in made.iter_mut().zip(read) {
                        *sample = triangle(share(at), dt) as f32;
                    }
                }
                Shape::Saw => {
                    for (sample, (at, &dt)) in made.iter_mut().zip(read) {
                        *sample = saw(share(at), dt) as f32;
                    }
                }
                Shape::Square => {
                    for (sample, (at, &dt)) in made.iter_mut().zip(read) {
                        *sample = square(share(at), dt) as f32;
                    }
                }
            }
        }
    }

    fn advance(&mut self, shape: Shape, smoothing: Smoothing, increment: Phase, offset: Phase) -> f32 {
        let at = self.phase.wrapping_add(offset);
        let step = match self.last {
            Some(last) => apart(last, at),
            None => increment as i64 as f64 / CYCLE,
        };
        self.last = Some(at);
        let dt = match smoothing {
            Smoothing::Smooth => step.abs().min(0.5),
            Smoothing::None => 0.0,
        };
        let t = share(at);
        let sample = match shape {
            Shape::Sine => f64::from(sin_of_phase(at)),
            Shape::Saw => saw(t, dt),
            Shape::Square => square(t, dt),
            Shape::Triangle => triangle(t, dt),
        };
        self.phase = self.phase.wrapping_add(increment);
        sample as f32
    }
}

/// The whole number nearest `x`, a half going up.
#[inline(always)]
fn nearest(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// A saw at phase `t`, a share of the cycle.
#[inline(always)]
fn saw(t: f64, dt: f64) -> f64 {
    2.0 * t - 1.0 - blep(t, dt)
}

#[inline(always)]
fn square(t: f64, dt: f64) -> f64 {
    let plain = if t < 0.5 { 1.0 } else { -1.0 };
    let half = t + 0.5;
    plain + blep(t, dt) - blep(half - half.floor(), dt)
}

#[inline(always)]
fn triangle(t: f64, dt: f64) -> f64 {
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

/// The sine of a phase: sin(2 pi x), where x is the phase as a share of its cycle.
///
/// The top 32 bits of the phase are plenty for a sine in single precision. Taken as signed, they
/// are already the cycle folded to the half either side of 0; that half is folded again to the
/// quarter either side of 0, still as a whole number and so exactly, and only then made a float. There the sine is its Taylor series to the 11th power, in single
/// precision, whose error is below 6e-8, about what an f32 can show. It is plain arithmetic in a
/// fixed order, so the same on every machine, and it has no branch, so that a run of them can be
/// computed side by side.
#[inline(always)]
pub fn sin_of_phase(phase: Phase) -> f32 {
    const HALF: u32 = 1 << 31;
    let signed = (phase >> 32) as u32 as i32;
    let distance = signed.unsigned_abs();
    let folded = distance.min(HALF - distance);
    let z = folded as f32 * (std::f32::consts::TAU / 4_294_967_296.0);
    let z2 = z * z;
    let sine = z
        * (1.0
            + z2 * (-1.0 / 6.0
                + z2 * (1.0 / 120.0
                    + z2 * (-1.0 / 5040.0 + z2 * (1.0 / 362_880.0 + z2 * (-1.0 / 39_916_800.0))))));
    if signed < 0 { -sine } else { sine }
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
            .map(|_| oscillator.next(shape, Smoothing::Smooth, increment, 0.0))
            .collect()
    }

    #[test]
    fn the_sine_of_a_phase_is_the_sine() {
        for n in -40_000..40_000 {
            let x = f64::from(n) * 0.000_123_7;
            let error = (f64::from(sin_of_phase(phase_of_cycles(x))) - libm::sin(TAU * x)).abs();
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
            run.fill(shape, Smoothing::Smooth, &mut made, &hertz, 1.0 / 48_000.0, &offsets);
            for (sample, (&hertz, &offset)) in made.iter().zip(hertz.iter().zip(&offsets)) {
                let alone = one.next(shape, Smoothing::Smooth, f64::from(hertz) / 48_000.0, offset);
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
        assert!((oscillator.next(Shape::Sine, Smoothing::Smooth, 0.0, 0.25) - 1.0).abs() < 1e-6);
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
            oscillator.next(Shape::Saw, Smoothing::Smooth, increment, 0.0);
        }
        // The phase is at 0 again, where the plain saw jumps from 1 to -1: smoothed, the sample
        // on the jump is halfway, which a modulator must not be, so a modulator is not smoothed.
        assert!(oscillator.next(Shape::Saw, Smoothing::Smooth, increment, 0.0).abs() < 1e-6);
    }

    #[test]
    fn with_no_smoothing_every_shape_is_its_plain_self_at_every_sample() {
        // An LFO's rate, 1 Hz at 48 kHz, and the step that lands a sample on the jump.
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
        for increment in [1.0 / 48_000.0, 0.01] {
            for shape in [Shape::Sine, Shape::Triangle, Shape::Saw, Shape::Square] {
                let mut oscillator = Oscillator::new();
                for n in 0..(2.0 / increment) as usize {
                    // Read at the phase the oscillator is at, since 48 000 rounded steps are
                    // not exactly a cycle.
                    let t = share(oscillator.phase);
                    let sample = oscillator.next(shape, Smoothing::None, increment, 0.0);
                    let error = (f64::from(sample) - plain(shape, t)).abs();
                    assert!(error < 1e-5, "{shape:?} at sample {n}: {sample}");
                }
            }
        }
        // The saw is at its end, -1, on the sample where its smoothed self is halfway.
        let mut oscillator = Oscillator::new();
        for _ in 0..100 {
            oscillator.next(Shape::Saw, Smoothing::None, 0.01, 0.0);
        }
        assert!((oscillator.next(Shape::Saw, Smoothing::None, 0.01, 0.0) + 1.0).abs() < 1e-6);
    }

    #[test]
    fn backwards_is_forwards_reversed() {
        let increment = 0.013;
        let mut forwards = Oscillator::new();
        let mut backwards = Oscillator::new();
        for shape in [Shape::Triangle, Shape::Saw, Shape::Square] {
            let ahead: Vec<f32> = (0..200)
                .map(|_| forwards.next(shape, Smoothing::Smooth, increment, 0.0))
                .collect();
            // Run back over the same phases in the other order: from 199 steps along, going
            // back a step at a time.
            let mut behind: Vec<f32> = (0..200)
                .map(|_| backwards.next(shape, Smoothing::Smooth, -increment, (199.0 * increment) as f32))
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
                let offset = (n as f64 * increment) as f32;
                let a = pushed.next(shape, Smoothing::Smooth, increment, offset);
                let b = doubled.next(shape, Smoothing::Smooth, 2.0 * increment, 0.0);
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

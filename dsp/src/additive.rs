//! A bank of sines for additive synthesis: up to 1024 partials, each told now and then its
//! frequency, its level on each side, and its phase, and sounding continuously between.
//!
//! Each partial is a complex number of size 1 turned by its frequency every sample,
//!
//! ```text
//! z' = (c + i s) z,   c = cos w, s = sin w,   w = 2 pi f / rate
//! ```
//!
//! and heard as its imaginary part, sin of its angle, times its gain on each side. Turning costs
//! four multiplies and two adds where a sine from its phase costs ten times that, and its phase
//! carries on unbroken whatever its frequency does. Single precision lets the size drift by about
//! a part in ten million a sample, so the size is put back to 1 whenever a partial is told
//! anything, which in a stream of partials is every frame.
//!
//! Each gain moves in a straight line from where it is to where it was last told, over a time it
//! is told with it, and stops there: told again sooner, it turns from where it has got to. So a
//! partial whose level is told once a frame is heard as a line through those levels, a frame late
//! at most, and one never told again holds still rather than running away.
//!
//! A partial that was silent, told a level, starts at the phase it would have had sounding since
//! the bank began at its frequency, plus its own phase: so partials that start together line up as
//! the wave they make, whatever order they are told in. A partial already sounding told a new
//! phase is turned by the difference.
//!
//! The partials are kept eight to a block, and the loop over them is eight at once, as many lanes
//! as a processor has. They are summed lane by lane, the lanes in a fixed order, and the blocks
//! only up to the last that sounds.

use crate::oscillator::{phase_of_cycles, sin_of_phase};

/// The sine and cosine of so many cycles, by the oscillators' own sine, within 2e-7 of libm's
/// and the same on every machine: cheap enough to be worked for every partial every frame.
#[inline]
fn turn_of(cycles: f64) -> (f32, f32) {
    (sin_of_phase(phase_of_cycles(cycles + 0.25)), sin_of_phase(phase_of_cycles(cycles)))
}

/// Partials worked at once.
pub const WIDTH: usize = 8;

/// Eight partials.
#[derive(Clone, Copy, Debug, Default)]
struct Block {
    re: [f32; WIDTH],
    im: [f32; WIDTH],
    c: [f32; WIDTH],
    s: [f32; WIDTH],
    /// The gain on each side now, its step a sample, and where it stops.
    left: [f32; WIDTH],
    right: [f32; WIDTH],
    left_step: [f32; WIDTH],
    right_step: [f32; WIDTH],
    left_to: [f32; WIDTH],
    right_to: [f32; WIDTH],
}

/// A bank of sines.
#[derive(Clone, Debug)]
pub struct Bank {
    blocks: Box<[Block]>,
    /// The phase each was last told, in cycles.
    phases: Box<[f32]>,
    /// The frequency each was last told, in cycles a sample: its turn is worked only when it moves.
    cycles: Box<[f64]>,
    /// Samples since the bank began.
    time: u64,
    /// Blocks up to the last that sounds or is moving.
    top: usize,
}

impl Bank {
    /// A bank of `partials` sines, a whole number of blocks, all silent.
    pub fn new(partials: usize) -> Self {
        let blocks = partials.div_ceil(WIDTH);
        Self {
            blocks: vec![Block::default(); blocks].into_boxed_slice(),
            phases: vec![0.0; blocks * WIDTH].into_boxed_slice(),
            cycles: vec![f64::NAN; blocks * WIDTH].into_boxed_slice(),
            time: 0,
            top: 0,
        }
    }

    /// Bytes [`Bank::new`] allocates for so many partials.
    pub fn memory(partials: usize) -> usize {
        let blocks = partials.div_ceil(WIDTH);
        blocks * std::mem::size_of::<Block>()
            + blocks * WIDTH * (std::mem::size_of::<f32>() + std::mem::size_of::<f64>())
    }

    /// How many partials it holds.
    pub fn partials(&self) -> usize {
        self.blocks.len() * WIDTH
    }

    /// Every partial silent at once, and the time begun again.
    pub fn restart(&mut self) {
        for block in &mut self.blocks[..self.top] {
            *block = Block::default();
        }
        self.phases.fill(0.0);
        self.cycles.fill(f64::NAN);
        self.time = 0;
        self.top = 0;
    }

    /// Whether partial `at` is silent and moving nowhere: told silence, it would stay so.
    #[inline(always)]
    pub fn quiet(&self, at: usize) -> bool {
        let (block, lane) = (at / WIDTH, at % WIDTH);
        // Every block from the top up is silent and still, by `tell` and `tidy`.
        if block >= self.top {
            return true;
        }
        let b = &self.blocks[block];
        b.left[lane] == 0.0 && b.right[lane] == 0.0 && b.left_to[lane] == 0.0 && b.right_to[lane] == 0.0
    }

    /// Tells partial `at` its frequency, in cycles a sample, its gains on the left and right, and
    /// its phase in cycles; its gains reach those told in `ramp` samples, at least 1.
    pub fn tell(&mut self, at: usize, cycles: f64, left: f32, right: f32, phase: f32, ramp: f32) {
        let (block, lane) = (at / WIDTH, at % WIDTH);
        let silent = {
            let b = &self.blocks[block];
            b.left[lane] == 0.0 && b.right[lane] == 0.0 && b.left_to[lane] == 0.0 && b.right_to[lane] == 0.0
        };
        if silent && left == 0.0 && right == 0.0 {
            // Nothing to hear now or on the way: its phase starts afresh when it is told a level.
            self.phases[at] = phase;
            return;
        }
        let b = &mut self.blocks[block];
        if cycles.to_bits() != self.cycles[at].to_bits() {
            (b.c[lane], b.s[lane]) = turn_of(cycles);
            self.cycles[at] = cycles;
        }
        if silent {
            // Where it would be had it sounded since the bank began.
            let since = (cycles * self.time as f64).rem_euclid(1.0);
            (b.re[lane], b.im[lane]) = turn_of(since + f64::from(phase));
        } else {
            let (mut re, mut im) = (b.re[lane], b.im[lane]);
            let moved = phase - self.phases[at];
            if moved != 0.0 {
                let (c, s) = turn_of(f64::from(moved));
                (re, im) = (c * re - s * im, s * re + c * im);
            }
            let size = (re * re + im * im).sqrt();
            if size > 0.0 {
                (re, im) = (re / size, im / size);
            }
            b.re[lane] = re;
            b.im[lane] = im;
        }
        self.phases[at] = phase;
        let ramp = ramp.max(1.0);
        b.left_to[lane] = left;
        b.right_to[lane] = right;
        b.left_step[lane] = (left - b.left[lane]) / ramp;
        b.right_step[lane] = (right - b.right[lane]) / ramp;
        self.top = self.top.max(block + 1);
    }

    /// Turns every sounding partial on by `cycles` times its number: phase modulation, as an
    /// oscillator's phase input moves its wave, partial n moved n times as far. `numbers` is each
    /// partial's number by its place. The turn for n is the turn for 1 raised to n, worked out
    /// partial after partial by one complex multiply where the numbers run on by one, and by
    /// squaring otherwise.
    pub fn turn(&mut self, cycles: f32, numbers: &[f32]) {
        let (c, s) = turn_of(f64::from(cycles));
        let power = |n: u32| {
            let (mut result, mut base, mut n) = ((1.0f32, 0.0f32), (c, s), n);
            while n > 0 {
                if n & 1 == 1 {
                    result = (result.0 * base.0 - result.1 * base.1, result.0 * base.1 + result.1 * base.0);
                }
                base = (base.0 * base.0 - base.1 * base.1, 2.0 * base.0 * base.1);
                n >>= 1;
            }
            result
        };
        let (mut last, mut turned) = (0u32, (1.0f32, 0.0f32));
        for (block, b) in self.blocks[..self.top].iter_mut().enumerate() {
            for l in 0..WIDTH {
                let n = numbers.get(block * WIDTH + l).map_or(0, |&n| n.round().max(0.0) as u32);
                turned = if n == last + 1 {
                    (turned.0 * c - turned.1 * s, turned.0 * s + turned.1 * c)
                } else if n == last {
                    turned
                } else {
                    power(n)
                };
                last = n;
                let (re, im) = (b.re[l], b.im[l]);
                b.re[l] = turned.0 * re - turned.1 * im;
                b.im[l] = turned.1 * re + turned.0 * im;
            }
        }
    }

    /// The next sample, left and right.
    #[inline]
    pub fn next(&mut self) -> [f32; 2] {
        let mut left = [0.0f32; WIDTH];
        let mut right = [0.0f32; WIDTH];
        for b in &mut self.blocks[..self.top] {
            for l in 0..WIDTH {
                let (re, im) = (b.re[l], b.im[l]);
                b.re[l] = b.c[l] * re - b.s[l] * im;
                b.im[l] = b.s[l] * re + b.c[l] * im;
                // A step and a stop: past where it was told, it is held there.
                let moved = b.left[l] + b.left_step[l];
                b.left[l] = if b.left_step[l] > 0.0 { moved.min(b.left_to[l]) } else { moved.max(b.left_to[l]) };
                let moved = b.right[l] + b.right_step[l];
                b.right[l] = if b.right_step[l] > 0.0 { moved.min(b.right_to[l]) } else { moved.max(b.right_to[l]) };
                left[l] += b.im[l] * b.left[l];
                right[l] += b.im[l] * b.right[l];
            }
        }
        self.time += 1;
        [left.iter().sum(), right.iter().sum()]
    }

    /// Lowers the top past blocks that have gone silent and are told nothing: cheap enough once a
    /// frame, and what keeps a bank of a few partials as cheap as a few.
    pub fn tidy(&mut self) {
        while self.top > 0 {
            let b = &self.blocks[self.top - 1];
            let still = |gains: &[f32; WIDTH]| gains.iter().all(|&g| g == 0.0);
            if still(&b.left) && still(&b.right) && still(&b.left_to) && still(&b.right_to) {
                self.top -= 1;
            } else {
                break;
            }
        }
    }

    /// Blocks it is summing.
    pub fn sounding_blocks(&self) -> usize {
        self.top
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const RATE: f64 = 48_000.0;

    /// The level of `hertz` in a run, by correlating with a sine and a cosine there.
    fn level(samples: &[f32], hertz: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (k, &x) in samples.iter().enumerate() {
            let angle = TAU * hertz * k as f64 / RATE;
            re += f64::from(x) * libm::cos(angle);
            im += f64::from(x) * libm::sin(angle);
        }
        2.0 * (re * re + im * im).sqrt() / samples.len() as f64
    }

    #[test]
    fn a_partial_is_a_sine_at_its_frequency_and_level() {
        let mut bank = Bank::new(16);
        bank.tell(3, 1000.0 / RATE, 0.5, 0.5, 0.0, 1.0);
        let run: Vec<f32> = (0..48_000).map(|_| bank.next()[0]).collect();
        // From silence it starts at phase 0: the first sample out is a turn on from there.
        let expected = (0..48_000).map(|k| 0.5 * (TAU * 1000.0 * (k + 1) as f64 / RATE).sin());
        let worst = run.iter().zip(expected).map(|(&x, y)| (f64::from(x) - y).abs()).fold(0.0, f64::max);
        assert!(worst < 1e-3, "out by {worst}");
        assert!((level(&run, 1000.0) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn a_gain_moves_in_a_line_and_holds() {
        let mut bank = Bank::new(8);
        bank.tell(0, 0.25, 1.0, 1.0, 0.0, 4.0);
        let gains: Vec<f32> = (0..6)
            .map(|_| {
                bank.next();
                bank.blocks[0].left[0]
            })
            .collect();
        assert_eq!(gains, [0.25, 0.5, 0.75, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn the_size_stays_one_however_long_it_turns_when_told_each_frame() {
        let mut bank = Bank::new(8);
        for frame in 0..10_000 {
            bank.tell(0, 0.0123, 1.0, 1.0, 0.0, 64.0);
            for _ in 0..64 {
                bank.next();
            }
            if frame % 1000 == 0 {
                let (re, im) = (bank.blocks[0].re[0], bank.blocks[0].im[0]);
                assert!(((re * re + im * im).sqrt() - 1.0).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn partials_starting_late_line_up_with_those_already_sounding() {
        // A fundamental from the start and its second harmonic from sample 1000: the second is
        // where it would be had it sounded all along, so the two are in phase as a wave.
        let mut bank = Bank::new(8);
        let f = 100.0 / RATE;
        bank.tell(0, f, 1.0, 1.0, 0.0, 1.0);
        for _ in 0..1000 {
            bank.next();
        }
        bank.tell(1, 2.0 * f, 1.0, 1.0, 0.0, 1.0);
        bank.next();
        let one = f64::from(bank.blocks[0].im[0]).atan2(f64::from(bank.blocks[0].re[0]));
        let two = f64::from(bank.blocks[0].im[1]).atan2(f64::from(bank.blocks[0].re[1]));
        let wrapped = (two - 2.0 * one).rem_euclid(TAU);
        assert!(wrapped.min(TAU - wrapped) < 1e-3, "the second is {wrapped} out");
    }

    #[test]
    fn silent_blocks_at_the_top_are_left_out() {
        let mut bank = Bank::new(64);
        bank.tell(40, 0.01, 1.0, 1.0, 0.0, 2.0);
        assert_eq!(bank.sounding_blocks(), 6);
        bank.tell(40, 0.01, 0.0, 0.0, 0.0, 2.0);
        bank.next();
        bank.next();
        bank.tidy();
        assert_eq!(bank.sounding_blocks(), 0);
    }
}

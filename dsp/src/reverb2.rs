//! Surge XT's Reverb 2, ported from sst-effects' Reverb2.h (GPL-3.0-or-later; CREDITS.md), with
//! its controls in natural units (Rory, 5 October 2026).
//!
//! The sound, made mono, is pre-delayed and smeared by four allpasses, the diffusion. Then a
//! loop of four blocks, each two allpasses, the buildup, a one-pole low pass and high pass, the
//! damping, and a delay whose length swings with a slow quadrature sine, the modulation; the
//! sound is added in before every block, and each block's output is taken down by
//!
//! ```text
//! g = 0.001 ^ (loop seconds / (4 T60))
//! ```
//!
//! so that a trip round all four falls by 0.001 ^ (loop / T60). Each block's delay has two taps
//! read out, one to each side, with Surge's gains. Every length, in milliseconds, is scaled by
//! the size. Then the side of the wet sound is scaled by the width.
//!
//! Surge works out its control values once a block of 32, and moves them in a line over the
//! block; so does this, at its own count of samples. Surge's low damping is never moved from
//! the first value it was given, an oversight; here it follows its input as the rest do.
//!
//! The size, diffusion, buildup, and modulation are taken as they come, modulated past their
//! ranges, as Surge's `processBlock` takes them: a size past 0.5 to 2 shrinks or stretches every
//! length further, a modulation below 0 swings the other way. For safety alone the size is held
//! to 0.25 to 4 and the modulation to four times its range either way (the lines are made long
//! enough for both), and the diffusion and buildup to 1.4 either way, short of where an
//! allpass's coefficient reaches 1 and it runs away.

use crate::line::Line;
use crate::reverb1::{CONTROL, pole};

const BLOCKS: usize = 4;
/// The delays' lengths, and their taps to the left and the right, in milliseconds at a size of
/// 1, Surge's own.
const DELAYS: [f64; BLOCKS] = [178.8, 126.5, 106.1, 139.4];
const TAPS_LEFT: [f64; BLOCKS] = [80.3, 59.3, 97.7, 122.6];
const TAPS_RIGHT: [f64; BLOCKS] = [35.5, 101.6, 73.9, 80.3];
const TAP_GAINS: [f32; BLOCKS] = [1.5 / 4.0, 1.2 / 4.0, 1.0 / 4.0, 0.8 / 4.0];
/// The input allpasses' and each block's two allpasses' lengths in milliseconds.
const INPUT_ALLPASSES: [f64; 4] = [4.76, 6.81, 10.13, 16.72];
const BLOCK_ALLPASSES: [[f64; 2]; BLOCKS] = [[38.2, 53.4], [44.0, 41.0], [48.3, 60.5], [38.9, 42.2]];
/// The loop's length in seconds at a size of 1: the four delays, Surge's 0.5508, and the eight
/// allpasses in the loop, 0.3665, an allpass's group delay being its length on average over
/// frequency. Surge counts the delays alone, so its decay rings about 1.67 times as long as it
/// says; here the decay is the time to fall 60 dB (docs/principles.md, section 1).
const LOOP_SECONDS: f64 = 0.5508 + 0.3665;
/// The modulation's rate in hertz, and its depth in seconds at a modulation of 1.
const SWING_HERTZ: f64 = 0.25;
pub const MOST_SWING: f64 = 0.005;
/// The least and most size, a multiplier of every length: Surge's room size of -100 to 100
/// percent is 2 to the -1 to 1.
pub const LEAST_SIZE: f32 = 0.5;
pub const MOST_SIZE: f32 = 2.0;
/// The least and most size and swing taken, modulated past those ranges: the lines are this
/// long.
const LEAST_REACH: f32 = 0.25;
const MOST_REACH: f32 = 4.0;
const MOST_SWING_REACH: f64 = 4.0 * MOST_SWING;
/// The most diffusion and buildup taken either way, short of an allpass coefficient of 1.
const MOST_DIFFUSION: f32 = 1.4;
/// The longest pre-delay, in seconds: Surge's 2.
pub const LONGEST_PRE_DELAY: f64 = 2.0;

/// What a reverb is set to, at a control step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub pre_delay: f32,
    /// A multiplier of every length, from 0.5 to 2 (modulated past it, taken so).
    pub size: f32,
    /// Seconds to fall 60 dB.
    pub decay: f32,
    /// The input allpasses' and the loop's allpasses' strength, each 0 to 1, 0.7 times it the
    /// coefficient.
    pub diffusion: f32,
    pub buildup: f32,
    /// How far the delays swing, in seconds, up to 5 ms.
    pub modulation: f32,
    /// Where the loop's one-pole low pass and high pass are, in hertz.
    pub damping: f32,
    pub low_damping: f32,
    pub width: f32,
}

/// A Schroeder allpass of Surge's form over a line of its own.
struct Allpass {
    line: Line,
}

impl Allpass {
    #[inline(always)]
    fn run(&mut self, x: f32, length: usize, c: f32) -> f32 {
        let delayed = self.line.at(length.max(1) - 1);
        let w = x - c * delayed;
        self.line.push(w);
        delayed + c * w
    }
}

/// A value moved in a line over each control step, as Surge's lipol.
#[derive(Clone, Copy, Debug, Default)]
struct Ramp {
    now: f32,
    step: f32,
    started: bool,
}

impl Ramp {
    fn aim(&mut self, target: f32) {
        if !self.started {
            (self.now, self.step, self.started) = (target, 0.0, true);
        } else {
            self.step = (target - self.now) / CONTROL as f32;
        }
    }

    #[inline(always)]
    fn advance(&mut self) -> f32 {
        self.now += self.step;
        self.now
    }
}

/// Surge's Reverb 2.
pub struct Reverb2 {
    pre: Line,
    input: [Allpass; 4],
    allpasses: [[Allpass; 2]; BLOCKS],
    delays: [Line; BLOCKS],
    low: [f32; BLOCKS],
    high: [f32; BLOCKS],
    state: f32,
    rate: f64,
    countdown: usize,
    /// The lengths at the size last heard, in samples.
    input_lengths: [usize; 4],
    block_lengths: [[usize; 2]; BLOCKS],
    delay_lengths: [usize; BLOCKS],
    taps: [[usize; BLOCKS]; 2],
    pre_samples: usize,
    decay: Ramp,
    diffusion: Ramp,
    buildup: Ramp,
    damping: Ramp,
    low_damping: Ramp,
    modulation: Ramp,
    width: Ramp,
    /// The quadrature sine's phase, in cycles.
    phase: f64,
}

/// Samples in `ms` milliseconds times `scale`, truncated, as Surge's msToSamples.
fn samples(ms: f64, scale: f64, rate: f64) -> usize {
    (rate * ms * 0.001 * scale) as usize
}

impl Reverb2 {
    fn longest(ms: f64, rate: f64) -> usize {
        samples(ms, f64::from(MOST_REACH), rate) + 2
    }

    fn pre_longest(rate: f64) -> usize {
        (LONGEST_PRE_DELAY * rate).ceil() as usize + 2
    }

    fn swing_longest(rate: f64) -> usize {
        (MOST_SWING_REACH * rate).ceil() as usize + 2
    }

    /// Samples of storage a reverb takes at `rate`.
    pub fn storage(rate: f64) -> usize {
        Line::storage_len(Self::pre_longest(rate))
            + INPUT_ALLPASSES.iter().map(|&ms| Line::storage_len(Self::longest(ms, rate))).sum::<usize>()
            + BLOCK_ALLPASSES.iter().flatten().map(|&ms| Line::storage_len(Self::longest(ms, rate))).sum::<usize>()
            + DELAYS
                .iter()
                .map(|&ms| Line::storage_len(Self::longest(ms, rate) + Self::swing_longest(rate)))
                .sum::<usize>()
    }

    pub fn new(rate: f64) -> Self {
        let allpass = |ms: f64| Allpass { line: Line::new(Self::longest(ms, rate)) };
        Self {
            pre: Line::new(Self::pre_longest(rate)),
            input: INPUT_ALLPASSES.map(allpass),
            allpasses: BLOCK_ALLPASSES.map(|pair| pair.map(allpass)),
            delays: DELAYS.map(|ms| Line::new(Self::longest(ms, rate) + Self::swing_longest(rate))),
            low: [0.0; BLOCKS],
            high: [0.0; BLOCKS],
            state: 0.0,
            rate,
            countdown: 0,
            input_lengths: [1; 4],
            block_lengths: [[1; 2]; BLOCKS],
            delay_lengths: [1; BLOCKS],
            taps: [[1; BLOCKS]; 2],
            pre_samples: 1,
            decay: Ramp::default(),
            diffusion: Ramp::default(),
            buildup: Ramp::default(),
            damping: Ramp::default(),
            low_damping: Ramp::default(),
            modulation: Ramp::default(),
            width: Ramp::default(),
            phase: 0.0,
        }
    }

    /// Silence, as when it was made: every line and filter emptied, the controls worked out
    /// afresh at the next sample, and the swing back at its start.
    pub fn clear(&mut self) {
        self.pre.clear();
        for allpass in self.input.iter_mut().chain(self.allpasses.iter_mut().flatten()) {
            allpass.line.clear();
        }
        for line in &mut self.delays {
            line.clear();
        }
        self.low = [0.0; BLOCKS];
        self.high = [0.0; BLOCKS];
        self.state = 0.0;
        self.countdown = 0;
        self.input_lengths = [1; 4];
        self.block_lengths = [[1; 2]; BLOCKS];
        self.delay_lengths = [1; BLOCKS];
        self.taps = [[1; BLOCKS]; 2];
        self.pre_samples = 1;
        for ramp in [
            &mut self.decay,
            &mut self.diffusion,
            &mut self.buildup,
            &mut self.damping,
            &mut self.low_damping,
            &mut self.modulation,
            &mut self.width,
        ] {
            *ramp = Ramp::default();
        }
        self.phase = 0.0;
    }

    fn control(&mut self, s: &Settings) {
        let finite = |x: f32, or: f32| if x.is_finite() { x } else { or };
        let scale = f64::from(finite(s.size, 1.0).clamp(LEAST_REACH, MOST_REACH));
        let rate = self.rate;
        self.input_lengths = INPUT_ALLPASSES.map(|ms| samples(ms, scale, rate));
        self.block_lengths = BLOCK_ALLPASSES.map(|pair| pair.map(|ms| samples(ms, scale, rate)));
        self.delay_lengths = DELAYS.map(|ms| samples(ms, scale, rate));
        self.taps = [TAPS_LEFT.map(|ms| samples(ms, scale, rate)), TAPS_RIGHT.map(|ms| samples(ms, scale, rate))];
        let decay = f64::from(finite(s.decay, 1.0)).clamp(0.01, 1000.0);
        self.decay.aim(0.001f64.powf(LOOP_SECONDS * scale / (4.0 * decay)) as f32);
        self.diffusion.aim(0.7 * finite(s.diffusion, 1.0).clamp(-MOST_DIFFUSION, MOST_DIFFUSION));
        self.buildup.aim(0.7 * finite(s.buildup, 1.0).clamp(-MOST_DIFFUSION, MOST_DIFFUSION));
        // Surge's low pass keeps c of what it held and takes 1 - c of the sound, c its pole; its
        // high pass takes away a low pass that keeps 1 - c', c' its own coefficient.
        self.damping.aim(pole(s.damping, rate));
        self.low_damping.aim(1.0 - pole(s.low_damping, rate));
        let swing = f64::from(finite(s.modulation, 0.0)).clamp(-MOST_SWING_REACH, MOST_SWING_REACH) * rate;
        self.modulation.aim(swing as f32);
        self.width.aim(finite(s.width, 1.0));
        let pre = f64::from(finite(s.pre_delay, 0.0)).clamp(0.0, LONGEST_PRE_DELAY);
        self.pre_samples = ((rate * pre) as usize).clamp(1, Self::pre_longest(rate) - 2);
    }

    /// One sample of the reverb alone, left and right, of one sample of sound; `settings` is
    /// read at each control step.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], settings: &Settings) -> [f32; 2] {
        if self.countdown == 0 {
            self.control(settings);
            self.countdown = CONTROL;
        }
        self.countdown -= 1;
        let (decay, diffusion, buildup) = (self.decay.advance(), self.diffusion.advance(), self.buildup.advance());
        let (hdc, ldc) = (self.damping.advance().clamp(0.01, 0.99), self.low_damping.advance().clamp(0.01, 0.99));
        let swing = self.modulation.advance();
        let width = self.width.advance();
        let mut input = self.pre.at(self.pre_samples - 1);
        self.pre.push(0.5 * (x[0] + x[1]));
        for (allpass, &length) in self.input.iter_mut().zip(&self.input_lengths) {
            input = allpass.run(input, length, diffusion);
        }
        let angle = std::f64::consts::TAU * self.phase;
        let (r, i) = (angle.sin() as f32, -angle.cos() as f32);
        let lfos = [r, i, -r, -i];
        self.phase += SWING_HERTZ / self.rate;
        self.phase -= self.phase.floor();
        let mut x_loop = self.state;
        let mut wet = [0.0f32; 2];
        for b in 0..BLOCKS {
            x_loop += input;
            for (allpass, &length) in self.allpasses[b].iter_mut().zip(&self.block_lengths[b]) {
                x_loop = allpass.run(x_loop, length, buildup);
            }
            self.high[b] = self.high[b] * hdc + x_loop * (1.0 - hdc);
            x_loop = self.high[b];
            self.low[b] = self.low[b] * (1.0 - ldc) + x_loop * ldc;
            x_loop -= self.low[b];
            // Surge's swing, a whole number of 256ths of a sample, read between the samples
            // either side in a line.
            let modulation = (swing * lfos[b] * 256.0) as i32;
            let whole = modulation >> 8;
            let share = (modulation & 255) as f32 / 256.0;
            let line = &self.delays[b];
            let ago = |samples: i64| line.at((samples.max(1) - 1) as usize);
            let length = self.delay_lengths[b] as i64 - i64::from(whole);
            let out = ago(length - 1) * share + ago(length) * (1.0 - share);
            wet[0] += ago(self.taps[0][b] as i64) * TAP_GAINS[b];
            wet[1] += ago(self.taps[1][b] as i64) * TAP_GAINS[b];
            self.delays[b].push(x_loop);
            x_loop = out * decay;
        }
        self.state = x_loop;
        let (mid, side) = (0.5 * (wet[0] + wet[1]), 0.5 * (wet[0] - wet[1]) * width);
        [mid + side, mid - side]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reverb1::tests::{levels, measured_decay};

    fn settings(decay: f32) -> Settings {
        Settings {
            pre_delay: 0.0,
            size: 1.0,
            decay,
            diffusion: 1.0,
            buildup: 1.0,
            modulation: 0.0025,
            damping: 20_000.0,
            low_damping: 10.0,
            width: 1.0,
        }
    }

    #[test]
    fn it_falls_60_db_in_its_decay() {
        // Measured from a quarter of a second on, by which a decay of a second or two has built
        // up; buildup and diffusion from a quarter to all of it come within 6 percent.
        for decay in [2.0f32, 4.0] {
            let mut reverb = Reverb2::new(48_000.0);
            let s = settings(decay);
            let tail: Vec<f32> = (0..(decay as f64 * 48_000.0 * 1.5) as usize)
                .map(|n| reverb.next(if n == 0 { [1.0; 2] } else { [0.0; 2] }, &s)[0])
                .collect();
            let measured = measured_decay(&levels(&tail));
            assert!((measured / f64::from(decay) - 1.0).abs() < 0.15, "{decay} s is {measured}");
        }
    }

    #[test]
    fn its_sides_differ_and_a_width_of_nothing_is_mono() {
        let run = |width: f32| {
            let mut reverb = Reverb2::new(48_000.0);
            let s = Settings { width, ..settings(2.0) };
            (0..24_000).map(|n| reverb.next(if n == 0 { [1.0; 2] } else { [0.0; 2] }, &s)).collect::<Vec<_>>()
        };
        assert!(run(1.0).iter().any(|[l, r]| (l - r).abs() > 1e-4));
        assert!(run(0.0).iter().all(|[l, r]| l == r));
    }
}

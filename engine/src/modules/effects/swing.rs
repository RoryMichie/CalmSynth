//! The voice the chorus and the flanger share: a line a channel, read by copies whose delays
//! swing as sines about the delay, a share of a cycle apart, the right a quarter cycle behind the
//! left. For each sample and channel c, with N copies:
//!
//! ```text
//! push(x[c] + feedback * wet_before[c])                the flanger's feedback; the chorus's is 0
//! for copy k in 0..N:
//!     phase_k = phase + k / N + ahead[k] - c / 4
//!     ms      = clamp(delay + depth sin(2 pi phase_k), 0, longest)
//!     sum    += read(ms * rate / 1000)                  the line's Catmull-Rom cubic
//! wet[c] = sum / N
//! phase += rate / sample rate,  wrapped
//! ```
//!
//! The sines are libm's, the same on every machine.

use calmsynth_dsp::line::Line;

use super::chorus::Chorus;
use super::lines::{lines_memory, samples, sine};
use crate::module::{Combines, EngineConfig, Input};

/// A chorus's or flanger's voice: a line a channel, the swing's phase, each copy's phase ahead of
/// it from its rate of its own, and what was fed back.
pub(super) struct SwingVoice {
    lines: [Line; 2],
    phase: f64,
    ahead: [f64; Chorus::MOST_COPIES],
    period: f64,
    rate: f32,
    back: [f32; 2],
    copies: usize,
    flanger: bool,
}

/// How far from the rate copy `copy` goes at a rate spread of 1, from -1 to 1: twice the
/// fractional part of the square root of the copy's prime, less 1. No whole-number combination
/// of the square roots of different primes is a whole number, so the copies' swings come into
/// step only as each pair of them does, separately: with N copies that is N - 1 things to
/// happen at once, and the more copies the rarer.
///
/// These were the fractional parts of `(copy + 1)` golden ratios, which are evenly spread but
/// all whole numbers of one step apart, less whole numbers: every pair came into step at the
/// same moments, and so all the copies read one place together, a single late copy of the sound
/// for a moment. Measured as the standard deviation of the copies' delays over 400 turns of the
/// spread (a turn is 1 / (rate * spread) seconds; 0.707 of the depth is well apart, 0 one
/// place), seven copies on a channel were under 0.15 of the depth 1.8% of the time and came to
/// 0.006; with these they are under it 0.04% of the time and come to 0.1, and twelve or more
/// never come under 0.2. Two or three copies cross as often as before, as any must.
fn spread_of(copy: usize) -> f64 {
    const PRIMES: [f64; Chorus::MOST_COPIES] =
        [2.0, 3.0, 5.0, 7.0, 11.0, 13.0, 17.0, 19.0, 23.0, 29.0, 31.0, 37.0, 41.0, 43.0, 47.0, 53.0];
    let x = PRIMES[copy].sqrt();
    2.0 * (x - x.floor()) - 1.0
}

impl SwingVoice {
    pub(super) fn new(longest_ms: f32, copies: usize, flanger: bool, config: &EngineConfig) -> Self {
        let longest = samples(f64::from(longest_ms) / 1000.0, config);
        Self {
            lines: [Line::new(longest), Line::new(longest)],
            phase: 0.0,
            ahead: [0.0; Chorus::MOST_COPIES],
            period: 1.0 / config.sample_rate,
            rate: config.sample_rate as f32,
            back: [0.0; 2],
            copies,
            flanger,
        }
    }

    pub(super) fn memory(longest_ms: f32, config: &EngineConfig) -> usize {
        lines_memory(f64::from(longest_ms) / 1000.0, config)
    }

    /// Silence in its lines and nothing fed back; the swing carries on where it was.
    pub(super) fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.back = [0.0; 2];
    }

    /// One sample of both channels: `rate` in hertz, `delay` and `depth` in milliseconds, and
    /// `spread` the rate spread, from 0 to 1.
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn next(
        &mut self,
        x: [f32; 2],
        rate: f32,
        delay: f32,
        depth: f32,
        feedback: f32,
        spread: f32,
        longest: f32,
    ) -> [f32; 2] {
        let mut wet = [0.0; 2];
        for channel in 0..2 {
            let line = &mut self.lines[channel];
            line.push(x[channel] + feedback * self.back[channel]);
            let mut sum = 0.0;
            for copy in 0..self.copies {
                let at = self.phase + copy as f64 / self.copies as f64 + self.ahead[copy] - 0.25 * channel as f64;
                let ms = (delay + depth * sine(at)).clamp(0.0, longest);
                sum += line.read(ms * 0.001 * self.rate);
            }
            wet[channel] = sum / self.copies as f32;
            self.back[channel] = if self.flanger { wet[channel] } else { 0.0 };
        }
        self.phase += f64::from(rate) * self.period;
        self.phase -= self.phase.floor();
        // Each copy's own rate, as a phase ahead of the shared one, so copy k swings at
        // rate (1 + spread * spread_of(k)); nothing moves at no spread, so that a chorus with a
        // spread of 0 plays bit for bit as one without the input.
        let spread = spread.clamp(0.0, 1.0);
        if spread > 0.0 {
            let step = f64::from(rate) * f64::from(spread) * self.period;
            for copy in 0..self.copies {
                let ahead = &mut self.ahead[copy];
                *ahead += step * spread_of(copy);
                *ahead -= ahead.floor();
            }
        }
        wet
    }
}

pub(super) fn swing_inputs(rate: f32, delay: f32, depth: f32) -> Vec<Input> {
    vec![
        Input::audio("audio"),
        Input::parameter("rate", rate, Combines::Multiplies).unit("Hz").range(0.0, 20.0),
        Input::parameter("delay", delay, Combines::Adds).unit("milliseconds").depth(-1.0, 1.0).nudged_by(0.5),
        Input::parameter("depth", depth, Combines::Adds).unit("milliseconds").depth(0.0, 1.0).nudged_by(0.5),
    ]
}

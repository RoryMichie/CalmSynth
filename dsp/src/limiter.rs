//! What a recording engineer does to a hard hit (Rory, 25 October 2026: extreme settings
//! auditorily extreme without actually being loud): a peak limiter that looks a millisecond
//! ahead, both channels by one gain, and, before it, the highs a microphone softens.
//!
//! Loudness is heard over some 100 ms, and a click shorter than a millisecond adds almost nothing
//! to it, so a peak held down is hardly heard to go. Each peak is held to [`CEILING`]:
//!
//! ```text
//! r[n]    = min(1, CEILING / peak[n]),   peak the louder channel's
//! held[n] = least of r[n - L] .. r[n]
//! g[n]    = mean of held[n - L + 1] .. held[n], coming back over RELEASE_SECONDS
//! out[n]  = x[n - L] g[n]
//! ```
//!
//! Every held value the mean takes covers the sample going out, so the gain is down to what that
//! sample needs as it goes, a ramp over the lookahead with no step, and nothing is over.
//!
//! Held to full scale, not to the sound's own level: to know a hit's level it must hear the ring
//! after it, tens of milliseconds, and looking so far ahead the kit would be that late to play.
//! Taken from the sound before, every hit out of silence was held down to nothing. So the level
//! sets how far under the ceiling ordinary hits sit, and a hit far over them is held to it.

use crate::crossover::{warped, Section};

/// How far ahead it looks, in seconds; its latency.
pub const LOOKAHEAD_SECONDS: f64 = 0.001;

/// The most it gives out: -1 dB of full scale.
pub const CEILING: f32 = 0.891;

/// How long its gain takes to come most of the way back, in seconds: a time constant.
pub const RELEASE_SECONDS: f64 = 0.05;

/// Where the highs are softened, as a microphone's capsule rolls off: a two-pole Butterworth.
pub const SOFTENED_HERTZ: f32 = 16_000.0;

/// The limiter, with its lines, sized by the rate when made.
#[derive(Clone, Debug)]
pub struct Limiter {
    /// The sound as it came, both channels, a lookahead long.
    line: Vec<[f32; 2]>,
    /// Each sample's gain wanted, of the sample going out and every one since.
    wanted: Vec<f32>,
    /// The least of those, for the mean over the lookahead, and their sum.
    held: Vec<f32>,
    held_sum: f64,
    at: usize,
    wanted_at: usize,
    gain: f32,
    release: f32,
    soften: Option<([Section; 2], f32)>,
}

impl Limiter {
    /// A limiter at `rate`, softening the highs or not.
    pub fn new(rate: f64, soften: bool) -> Self {
        let lookahead = Self::latency(rate);
        Self {
            line: vec![[0.0; 2]; lookahead],
            wanted: vec![1.0; lookahead + 1],
            held: vec![1.0; lookahead],
            held_sum: lookahead as f64,
            at: 0,
            wanted_at: 0,
            gain: 1.0,
            release: (1.0 - (-1.0 / (RELEASE_SECONDS * rate)).exp()) as f32,
            soften: soften.then(|| ([Section::default(); 2], warped(SOFTENED_HERTZ, (1.0 / rate) as f32))),
        }
    }

    /// How many samples late what it gives out is.
    pub fn latency(rate: f64) -> usize {
        ((LOOKAHEAD_SECONDS * rate).round() as usize).max(1)
    }

    /// How many bytes [`Limiter::new`] allocates.
    pub fn memory(rate: f64) -> usize {
        let lookahead = Self::latency(rate);
        lookahead * size_of::<[f32; 2]>() + (2 * lookahead + 1) * size_of::<f32>()
    }

    /// One sample in, the sample a lookahead before out.
    #[inline]
    pub fn run(&mut self, [mut l, mut r]: [f32; 2]) -> [f32; 2] {
        if let Some((sections, g)) = &mut self.soften {
            l = sections[0].low_pass(l, *g);
            r = sections[1].low_pass(r, *g);
        }
        if !l.is_finite() {
            l = 0.0;
        }
        if !r.is_finite() {
            r = 0.0;
        }
        let peak = l.abs().max(r.abs());
        let wanted = if peak > CEILING { CEILING / peak } else { 1.0 };
        let out = self.line[self.at];
        self.line[self.at] = [l, r];
        self.wanted[self.wanted_at] = wanted;
        self.wanted_at = (self.wanted_at + 1) % self.wanted.len();
        let least = self.wanted.iter().copied().fold(1.0f32, f32::min);
        self.held_sum += f64::from(least) - f64::from(self.held[self.at]);
        self.held[self.at] = least;
        self.at = (self.at + 1) % self.line.len();
        let mean = (self.held_sum / self.held.len() as f64) as f32;
        self.gain = if mean < self.gain { mean } else { self.gain + (mean - self.gain) * self.release };
        [out[0] * self.gain, out[1] * self.gain]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    #[test]
    fn a_click_over_full_scale_is_held_to_the_ceiling_and_the_rest_passes_a_millisecond_late() {
        // A tone at -20 dB with a three-sample click 20 dB over full scale in it.
        let mut limiter = Limiter::new(RATE, false);
        let late = Limiter::latency(RATE);
        let tone = |n: usize| 0.1 * (n as f32 * 0.05).sin();
        let mut out = Vec::new();
        for n in 0..24000 {
            let x = tone(n) + if (4800..4803).contains(&n) { 10.0 } else { 0.0 };
            out.push(limiter.run([x, x])[0]);
        }
        let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak <= CEILING * 1.0001 && peak > 0.8 * CEILING, "{peak}");
        // Before the click is near and well after it, the tone as it was, a lookahead late.
        for n in (late..4700).chain(22500..24000) {
            assert!((out[n] - tone(n - late)).abs() < 1e-4, "{n}: {} {}", out[n], tone(n - late));
        }
    }

    #[test]
    fn a_sound_under_its_ceiling_passes_untouched() {
        let mut limiter = Limiter::new(RATE, false);
        let late = Limiter::latency(RATE);
        let tone = |n: usize| 0.85 * (n as f32 * 0.03).sin();
        for n in 0..4800 {
            let [l, _] = limiter.run([tone(n), tone(n)]);
            if n >= late {
                assert!((l - tone(n - late)).abs() < 1e-6, "{n}");
            }
        }
    }

    #[test]
    fn nothing_goes_over_its_ceiling_however_loud() {
        let mut limiter = Limiter::new(RATE, true);
        for n in 0..9600 {
            let x = 30.0 * (n as f32 * 0.2).sin() + if n % 997 == 0 { 400.0 } else { 0.0 };
            let [l, r] = limiter.run([x, -x]);
            assert!(l.abs() <= CEILING * 1.0001 && r.abs() <= CEILING * 1.0001, "{n}: {l}");
        }
    }

    #[test]
    fn softened_it_takes_the_highs_down_from_sixteen_kilohertz() {
        let level = |hertz: f32| {
            let mut limiter = Limiter::new(RATE, true);
            let w = std::f32::consts::TAU * hertz / RATE as f32;
            (0..9600).map(|n| limiter.run([0.1 * (w * n as f32).sin(); 2])[0].abs()).skip(4800).fold(0.0f32, f32::max)
        };
        assert!((level(1000.0) / 0.1 - 1.0).abs() < 0.01);
        assert!((level(16_000.0) / 0.1 - 0.707).abs() < 0.05, "{}", level(16_000.0));
        assert!(level(21_000.0) < 0.05);
    }
}

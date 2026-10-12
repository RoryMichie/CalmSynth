//! A reverb: a feedback delay network of eight lines, after Jot, with its decay given as T60.
//!
//! Each trip round, the eight lines' outputs are mixed by a Hadamard matrix, which keeps their
//! energy, and fed back in with the sound. Each line loses on each trip what its own length
//! calls for:
//!
//! ```text
//! g = 10 ^ (-3 * length / (rate * T60))
//! ```
//!
//! so that every line falls 60 dB in T60 seconds whatever its length, and the reverb with them.
//! A one-pole low pass in each line makes the top fall faster: its gain is g at nothing and the
//! g of the top's own T60 at half the rate, as Jot's absorption filters are,
//!
//! ```text
//! H(z) = g0 (1 - b) / (1 - b z^-1),   b = (g0 - gn) / (g0 + gn)
//! ```
//!
//! Before the network the sound is delayed by the pre-delay and smeared by four allpasses a
//! side, as Dattorro's plate smears its input; the lines' lengths swing a few samples, each at a
//! rate of its own, which keeps the tail from ringing at the lines' own pitches.

use crate::line::Line;

/// The lines, and their lengths at 48 kHz and a size of 1: primes from 30 to 58 ms.
const LINES: usize = 8;
const LENGTHS: [f64; LINES] = [1433.0, 1601.0, 1867.0, 2053.0, 2251.0, 2399.0, 2617.0, 2797.0];
/// The input allpasses' lengths at 48 kHz, Dattorro's at 29761 Hz brought to 48 kHz, and their
/// coefficients.
const DIFFUSERS: [(f64, f32); 4] = [(229.0, 0.75), (173.0, 0.75), (611.0, 0.625), (447.0, 0.625)];
/// How far the lines' lengths swing at a motion of 1, in samples at 48 kHz, and each line's rate.
const SWING: f64 = 12.0;
const SWING_RATES: [f64; LINES] = [0.31, 0.43, 0.53, 0.61, 0.71, 0.83, 0.97, 1.09];
/// Which lines each side hears, and with which sign.
const LEFT: [f32; LINES] = [1.0, 0.0, 1.0, 0.0, -1.0, 0.0, 1.0, 0.0];
const RIGHT: [f32; LINES] = [0.0, 1.0, 0.0, 1.0, 0.0, -1.0, 0.0, 1.0];

/// The least and most size.
pub const LEAST_SIZE: f64 = 0.25;
pub const MOST_SIZE: f64 = 2.0;
/// The longest pre-delay, in seconds.
pub const LONGEST_PRE_DELAY: f64 = 0.5;

/// A Schroeder allpass over a line of its own.
struct Allpass {
    line: Line,
    length: usize,
    coefficient: f32,
}

impl Allpass {
    #[inline(always)]
    fn run(&mut self, x: f32) -> f32 {
        let delayed = self.line.at(self.length - 1);
        let w = x + self.coefficient * delayed;
        self.line.push(w);
        delayed - self.coefficient * w
    }
}

/// What a reverb is set to, at a sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Seconds to fall 60 dB, low down, and at the top.
    pub decay: f32,
    pub top_decay: f32,
    /// Seconds before the reverb begins.
    pub pre_delay: f32,
    /// How far the lines swing, from 0 to 1.
    pub motion: f32,
}

/// A stereo reverb.
pub struct Reverb {
    lines: [Line; LINES],
    lengths: [f64; LINES],
    filters: [f32; LINES],
    diffusers: [[Allpass; 4]; 2],
    pre: [Line; 2],
    phases: [f64; LINES],
    period: f64,
    rate: f64,
    /// The gains and poles worked out for the settings last heard.
    heard: Option<(f32, f32)>,
    gains: [f32; LINES],
    poles: [f32; LINES],
}

fn scaled(length: f64, size: f64, rate: f64) -> f64 {
    length * size.clamp(LEAST_SIZE, MOST_SIZE) * rate / 48_000.0
}

impl Reverb {
    /// How many samples of storage a reverb of `size` takes at `rate`, over all its lines.
    pub fn storage(size: f64, rate: f64) -> usize {
        Self::lines_longest(size, rate).iter().map(|&l| Line::storage_len(l)).sum::<usize>()
            + 2 * DIFFUSERS
                .iter()
                .map(|&(l, _)| Line::storage_len(scaled(l, 1.0, rate).round() as usize))
                .sum::<usize>()
            + 2 * Line::storage_len(Self::pre_longest(rate))
    }

    fn lines_longest(size: f64, rate: f64) -> [usize; LINES] {
        LENGTHS.map(|l| (scaled(l, size, rate) + SWING * rate / 48_000.0).ceil() as usize + 2)
    }

    fn pre_longest(rate: f64) -> usize {
        (LONGEST_PRE_DELAY * rate).ceil() as usize + 2
    }

    pub fn new(size: f64, rate: f64) -> Self {
        let longest = Self::lines_longest(size, rate);
        let diffuser = |&(length, coefficient): &(f64, f32)| {
            let length = scaled(length, 1.0, rate).round().max(1.0) as usize;
            Allpass {
                line: Line::new(length),
                length,
                coefficient,
            }
        };
        Self {
            lines: longest.map(Line::new),
            lengths: LENGTHS.map(|l| scaled(l, size, rate)),
            filters: [0.0; LINES],
            diffusers: [0, 1].map(|_| {
                let [a, b, c, d] = &DIFFUSERS;
                [diffuser(a), diffuser(b), diffuser(c), diffuser(d)]
            }),
            pre: [0, 1].map(|_| Line::new(Self::pre_longest(rate))),
            phases: std::array::from_fn(|i| i as f64 / LINES as f64),
            period: 1.0 / rate,
            rate,
            heard: None,
            gains: [0.0; LINES],
            poles: [0.0; LINES],
        }
    }

    /// Silence, as when it was made: every line, allpass, and filter emptied.
    pub fn clear(&mut self) {
        for line in self.lines.iter_mut().chain(&mut self.pre) {
            line.clear();
        }
        for allpass in self.diffusers.iter_mut().flatten() {
            allpass.line.clear();
        }
        self.filters = [0.0; LINES];
    }

    /// Works out each line's gain and pole again where the decays have changed.
    fn tune(&mut self, decay: f32, top_decay: f32) {
        if self.heard == Some((decay, top_decay)) {
            return;
        }
        self.heard = Some((decay, top_decay));
        let decay = f64::from(decay).clamp(0.01, 1000.0);
        let top = f64::from(top_decay).clamp(0.01, decay);
        for i in 0..LINES {
            let seconds = self.lengths[i] / self.rate;
            let low = libm::pow(10.0, -3.0 * seconds / decay);
            let high = libm::pow(10.0, -3.0 * seconds / top);
            self.gains[i] = low as f32;
            self.poles[i] = ((low - high) / (low + high)) as f32;
        }
    }

    /// One sample of the reverb alone, left and right, of one sample of sound.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], settings: &Settings) -> [f32; 2] {
        self.tune(settings.decay, settings.top_decay);
        let pre_samples = (f64::from(settings.pre_delay).clamp(0.0, LONGEST_PRE_DELAY) * self.rate) as f32;
        let mut fed = [0.0f32; 2];
        for side in 0..2 {
            self.pre[side].push(x[side]);
            let mut s = self.pre[side].read(pre_samples.max(1.0));
            for allpass in &mut self.diffusers[side] {
                s = allpass.run(s);
            }
            fed[side] = s;
        }
        let swing = SWING * self.rate / 48_000.0 * f64::from(settings.motion.clamp(0.0, 1.0));
        let mut heard = [0.0f32; LINES];
        for i in 0..LINES {
            let length = self.lengths[i] + swing * libm::sin(std::f64::consts::TAU * self.phases[i]);
            self.phases[i] += SWING_RATES[i] * self.period;
            self.phases[i] -= self.phases[i].floor();
            let out = self.lines[i].read((length - 1.0) as f32);
            let (g, b) = (self.gains[i], self.poles[i]);
            self.filters[i] = g * (1.0 - b) * out + b * self.filters[i];
            heard[i] = self.filters[i];
        }
        let wet = [LEFT, RIGHT].map(|taps| {
            taps.iter().zip(&heard).map(|(t, h)| t * h).sum::<f32>() * 0.5
        });
        // The Hadamard matrix of order eight, by the fast transform, scaled to keep energy.
        let mut mixed = heard;
        let mut h = 1;
        while h < LINES {
            for start in (0..LINES).step_by(2 * h) {
                for j in start..start + h {
                    let (a, b) = (mixed[j], mixed[j + h]);
                    mixed[j] = a + b;
                    mixed[j + h] = a - b;
                }
            }
            h *= 2;
        }
        let scale = (1.0 / LINES as f64).sqrt() as f32;
        for i in 0..LINES {
            self.lines[i].push(mixed[i] * scale + fed[i % 2]);
        }
        wet
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reverb of an impulse, left.
    fn tail(settings: Settings, samples: usize) -> Vec<f32> {
        let mut reverb = Reverb::new(1.0, 48_000.0);
        (0..samples)
            .map(|n| reverb.next(if n == 0 { [1.0, 1.0] } else { [0.0; 2] }, &settings)[0])
            .collect()
    }

    /// The level in dB of each tenth of a second.
    fn levels(samples: &[f32]) -> Vec<f64> {
        samples
            .chunks(4800)
            .map(|chunk| {
                let power: f64 = chunk.iter().map(|&s| f64::from(s).powi(2)).sum();
                10.0 * (power / chunk.len() as f64).log10()
            })
            .collect()
    }

    #[test]
    fn it_falls_60_db_in_its_decay() {
        for decay in [0.5f32, 1.5, 3.0] {
            let settings = Settings {
                decay,
                top_decay: decay,
                pre_delay: 0.0,
                motion: 0.0,
            };
            let samples = (decay as f64 * 48_000.0 * 1.5) as usize;
            let levels = levels(&tail(settings, samples));
            // From a quarter of a second on, the fall is a straight line in dB: the slope over
            // what remains, in dB a second, gives the T60.
            let (from, to) = (3, levels.len() - 1);
            let slope = (levels[to] - levels[from]) / ((to - from) as f64 * 0.1);
            let measured = -60.0 / slope;
            assert!(
                (measured / f64::from(decay) - 1.0).abs() < 0.1,
                "{decay} s decays in {measured} s"
            );
        }
    }

    #[test]
    fn the_top_falls_faster_where_it_is_told_to() {
        let dark = tail(
            Settings {
                decay: 2.0,
                top_decay: 0.2,
                pre_delay: 0.0,
                motion: 0.3,
            },
            48_000,
        );
        let bright = tail(
            Settings {
                decay: 2.0,
                top_decay: 2.0,
                pre_delay: 0.0,
                motion: 0.3,
            },
            48_000,
        );
        // High frequencies, as differences of successive samples, a second later.
        let top = |s: &[f32]| s[24_000..].windows(2).map(|w| f64::from(w[1] - w[0]).powi(2)).sum::<f64>();
        assert!(top(&dark) < top(&bright) * 0.01);
    }

    #[test]
    fn nothing_comes_out_before_the_pre_delay() {
        let heard = tail(
            Settings {
                decay: 1.0,
                top_decay: 1.0,
                pre_delay: 0.1,
                motion: 0.0,
            },
            10_000,
        );
        assert!(heard[..4800].iter().all(|&s| s == 0.0));
        assert!(heard[4800..].iter().any(|&s| s != 0.0));
    }
}

//! A pitch tracker for one voice or instrument: YIN (de Cheveigné and Kawahara, 2002) on the sound
//! lowered to about 12 kHz, a new estimate every 4 ms or so.
//!
//! The sound is high passed at 20 Hz, low passed at 40 percent of the analysis rate by two
//! Butterworth biquads, and kept every `factor`th sample. Each estimate looks at the latest
//! `2 * longest` analysis samples, `longest` the period of the lowest frequency searched:
//!
//! ```text
//! d(tau)  = sum over j < W of (x[j] - x[j + tau])^2,    W = longest, tau = 1 .. longest
//! d'(tau) = d(tau) * tau / sum over k = 1 .. tau of d(k)   (the cumulative mean normalized difference)
//! ```
//!
//! The period is the first tau, from the highest frequency's period, where d' dips below 0.15, followed
//! down to its local minimum; where none does, the lowest d' in the range. A parabola through it and
//! its neighbours places it between samples. Clarity is 1 - d' there, clamped to 0 to 1: near 1 for
//! a steady tone, low for noise, breath, and consonants.
//!
//! The estimate is late by about half the window: about 1 / lowest seconds, 17 ms at 60 Hz.

use core::f64::consts::PI;

/// The longest period searched, in analysis samples: 30 Hz at the highest analysis rate, 17 kHz.
pub const MOST_LAG: usize = 600;
const RING: usize = 2 * MOST_LAG;
/// Where d' must dip to be taken as the period, before looking for anything lower.
const DIP: f32 = 0.15;

/// The analysis rate's target, in hertz.
const ANALYSIS: f64 = 12_000.0;

#[derive(Clone, Copy, Debug, Default)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    /// RBJ's low pass at `frequency`, of quality `q`.
    fn low_pass(frequency: f64, q: f64, rate: f64) -> Self {
        let w = 2.0 * PI * frequency / rate;
        let (sin, cos) = (libm::sin(w), libm::cos(w));
        let alpha = sin / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            b0: (1.0 - cos) / 2.0 / a0,
            b1: (1.0 - cos) / a0,
            b2: (1.0 - cos) / 2.0 / a0,
            a1: -2.0 * cos / a0,
            a2: (1.0 - alpha) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    /// Transposed direct form II.
    fn tick(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// What the tracker last heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    /// The frequency, in hertz.
    pub frequency: f64,
    /// How periodic the sound is, from 0 to 1.
    pub clarity: f32,
}

/// A pitch tracker. It holds its buffers itself, a few kilobytes, and allocates nothing.
#[derive(Clone, Debug)]
pub struct PitchTracker {
    factor: usize,
    rate: f64,
    shortest: usize,
    longest: usize,
    hop: usize,
    // A one-pole high pass at 20 Hz, then two low passes for a fourth-order Butterworth.
    high_pass: f64,
    last_in: f64,
    last_out: f64,
    low: [Biquad; 2],
    counted: usize,
    until: usize,
    ring: [f32; RING],
    at: usize,
    window: [f32; RING],
    difference: [f32; MOST_LAG + 2],
    estimate: Estimate,
}

impl PitchTracker {
    /// A tracker for sound at `sample_rate`, searching from `lowest` to `highest` hertz. The range
    /// is held to what the analysis can see: no lower than 30 Hz, and no higher than a quarter of
    /// the analysis rate, about 3 kHz.
    pub fn new(sample_rate: f64, lowest: f64, highest: f64) -> Self {
        let factor = libm::round(sample_rate / ANALYSIS).max(1.0) as usize;
        let rate = sample_rate / factor as f64;
        let highest = highest.min(rate / 4.0);
        let lowest = lowest.max(rate / MOST_LAG as f64).min(highest / 2.0);
        let longest = (libm::ceil(rate / lowest) as usize).min(MOST_LAG);
        let shortest = (libm::floor(rate / highest) as usize).max(2);
        let cutoff = 0.4 * rate;
        Self {
            factor,
            rate,
            shortest,
            longest,
            hop: (libm::round(rate * 0.004) as usize).max(1),
            high_pass: libm::exp(-2.0 * PI * 20.0 / sample_rate),
            last_in: 0.0,
            last_out: 0.0,
            low: [
                Biquad::low_pass(cutoff, 0.541_196_100_146_197, sample_rate),
                Biquad::low_pass(cutoff, 1.306_562_964_876_376_7, sample_rate),
            ],
            counted: 0,
            until: 0,
            ring: [0.0; RING],
            at: 0,
            window: [0.0; RING],
            difference: [0.0; MOST_LAG + 2],
            estimate: Estimate { frequency: 0.0, clarity: 0.0 },
        }
    }

    /// The latest estimate.
    pub fn estimate(&self) -> Estimate {
        self.estimate
    }

    /// Hears one sample, and says whether a new estimate is ready.
    pub fn push(&mut self, sample: f32) -> bool {
        let x = f64::from(sample);
        let high = self.high_pass * (self.last_out + x - self.last_in);
        (self.last_in, self.last_out) = (x, high);
        let first = self.low[0].tick(high);
        let low = self.low[1].tick(first);
        self.counted += 1;
        if self.counted < self.factor {
            return false;
        }
        self.counted = 0;
        self.ring[self.at] = low as f32;
        self.at = (self.at + 1) % RING;
        if self.until > 0 {
            self.until -= 1;
            return false;
        }
        self.until = self.hop - 1;
        self.analyse();
        true
    }

    fn analyse(&mut self) {
        let (w, longest) = (self.longest, self.longest);
        let length = w + longest;
        // The latest `length` samples, oldest first.
        let start = (self.at + RING - length) % RING;
        for (j, slot) in self.window[..length].iter_mut().enumerate() {
            *slot = self.ring[(start + j) % RING];
        }
        let x = &self.window[..length];
        for tau in 1..=longest {
            let mut sum = 0.0f32;
            for j in 0..w {
                let d = x[j] - x[j + tau];
                sum += d * d;
            }
            self.difference[tau] = sum;
        }
        // Normalized in place.
        let mut running = 0.0f32;
        self.difference[0] = 1.0;
        for tau in 1..=longest {
            running += self.difference[tau];
            self.difference[tau] = if running > 0.0 { self.difference[tau] * tau as f32 / running } else { 1.0 };
        }
        let d = &self.difference;
        let mut chosen = None;
        let mut tau = self.shortest.max(1);
        while tau < longest {
            if d[tau] < DIP {
                while tau + 1 < longest && d[tau + 1] < d[tau] {
                    tau += 1;
                }
                chosen = Some(tau);
                break;
            }
            tau += 1;
        }
        let tau = chosen.unwrap_or_else(|| {
            (self.shortest.max(1)..longest).fold(self.shortest.max(1), |best, t| if d[t] < d[best] { t } else { best })
        });
        // A parabola through the period and its neighbours.
        let place = if tau > 1 && tau + 1 <= longest {
            let (a, b, c) = (f64::from(d[tau - 1]), f64::from(d[tau]), f64::from(d[tau + 1]));
            let bend = a - 2.0 * b + c;
            if bend > 0.0 { tau as f64 + 0.5 * (a - c) / bend } else { tau as f64 }
        } else {
            tau as f64
        };
        self.estimate = Estimate { frequency: self.rate / place, clarity: (1.0 - d[tau]).clamp(0.0, 1.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// The last estimate after `seconds` of `wave`, a function of time in seconds.
    fn heard(wave: impl Fn(f64) -> f64, seconds: f64) -> Estimate {
        let mut tracker = PitchTracker::new(RATE, 50.0, 1500.0);
        for n in 0..(seconds * RATE) as usize {
            tracker.push(wave(n as f64 / RATE) as f32);
        }
        tracker.estimate()
    }

    fn cents(a: f64, b: f64) -> f64 {
        1200.0 * libm::log2(a / b)
    }

    #[test]
    fn a_sine_is_found_within_a_few_cents_from_bass_to_soprano() {
        for frequency in [55.0, 82.4, 110.0, 196.0, 261.6, 440.0, 659.3, 1046.5] {
            let estimate = heard(|t| 0.5 * libm::sin(2.0 * PI * frequency * t), 0.2);
            assert!(cents(estimate.frequency, frequency).abs() < 5.0, "{frequency}: {estimate:?}");
            assert!(estimate.clarity > 0.95, "{frequency}: {estimate:?}");
        }
    }

    #[test]
    fn a_saw_and_a_voice_like_wave_with_a_weak_fundamental_are_not_taken_an_octave_off() {
        for frequency in [98.0, 220.0, 523.3] {
            let saw = heard(|t| (frequency * t).fract() * 2.0 - 1.0, 0.2);
            assert!(cents(saw.frequency, frequency).abs() < 10.0, "saw {frequency}: {saw:?}");
            // Harmonics 2 to 6 loud and the fundamental quiet, as a sung vowel's often are.
            let vowel = heard(
                |t| {
                    (1..=6)
                        .map(|n| if n == 1 { 0.1 } else { 0.4 / n as f64 } * libm::sin(2.0 * PI * frequency * n as f64 * t))
                        .sum()
                },
                0.2,
            );
            assert!(cents(vowel.frequency, frequency).abs() < 10.0, "vowel {frequency}: {vowel:?}");
        }
    }

    #[test]
    fn noise_is_unclear() {
        let mut seed = 1u32;
        let mut tracker = PitchTracker::new(RATE, 50.0, 1500.0);
        let mut clarity = 0.0f32;
        for _ in 0..(0.5 * RATE) as usize {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            if tracker.push((seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5) {
                clarity = clarity.max(tracker.estimate().clarity);
            }
        }
        assert!(clarity < 0.6, "{clarity}");
    }

    #[test]
    fn it_follows_a_glide() {
        // An octave up from 200 Hz over a second.
        let mut tracker = PitchTracker::new(RATE, 50.0, 1500.0);
        let mut phase = 0.0;
        for n in 0..RATE as usize {
            let frequency = 200.0 * libm::exp2(n as f64 / RATE);
            phase += frequency / RATE;
            if tracker.push(libm::sin(2.0 * PI * phase) as f32) && n > 4800 {
                // The estimate is late by about half its window, 1 / lowest: 20 ms at 50 Hz.
                let then = 200.0 * libm::exp2((n as f64 / RATE - 0.02).max(0.0));
                assert!(cents(tracker.estimate().frequency, then).abs() < 25.0, "at {n}: {:?}", tracker.estimate());
            }
        }
    }
}

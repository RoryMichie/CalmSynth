//! A plucked string after Karplus and Strong: a delay line a period long, fed back through a
//! filter that peaks at the fundamental, tuned and damped exactly there.
//!
//! The loop's filter is a one-pole low pass at the brightness times the fundamental and a
//! one-pole high pass at the fundamental over the brightness, both trapezoidal, their cutoffs
//! warped as tan(pi f / rate) about the fundamental's own, t0:
//!
//! ```text
//! g_low = t0 * r,   g_high = t0 / r,   r the brightness, from 1
//! ```
//!
//! Symmetric about t0 in the warped frequency, the two peak together exactly at the fundamental
//! and turn its phase not at all, so the line is the period and the string is in tune at any
//! brightness; and as every other frequency is taken more on each trip than the fundamental,
//! the loop gain can be what makes the fundamental fall 60 dB in the decay,
//!
//! ```text
//! loop gain = 10 ^ (-3 * period / (rate * T60)) / |H(w0)|
//! ```
//!
//! and nothing grows. What is left of the pair's phase at the fundamental is measured and taken
//! from the line all the same. A trip round the loop, for how fast the fundamental dies, is not
//! the line alone but the line and the pair's group delay at the fundamental, -d(phase)/dw,
//! which is tens of samples where the brightness is low; leaving it out rang a string of 2
//! seconds at a brightness of 3 for 2.2 (measured, 30 September 2026). The brightness is in harmonics, so a string sounds alike up and
//! down the keyboard, as a real one does. The high pass keeps any offset out of the loop.

use crate::crossover::warped;
use crate::line::Line;

/// One channel of a string.
pub struct KarplusStrong {
    line: Line,
    /// The low pass's and the high pass's states.
    low: f32,
    high: f32,
    /// What the pitch, brightness, and decay were heard as, and what they make.
    heard: [f32; 3],
    delay: f32,
    gain: f32,
    /// The low pass's a and b, and the high pass's c and b: a (1 + z^-1) / (1 + b z^-1) and
    /// c (1 - z^-1) / (1 + b z^-1).
    low_ab: (f32, f32),
    high_cb: (f32, f32),
    rate: f32,
    period: f32,
}

impl KarplusStrong {
    /// A string whose lowest note is `lowest` hertz, at `rate`.
    pub fn new(lowest: f32, rate: f32) -> Self {
        Self {
            line: Line::new(Self::longest(lowest, rate)),
            low: 0.0,
            high: 0.0,
            heard: [f32::NAN; 3],
            delay: 2.0,
            gain: 0.0,
            low_ab: (0.0, 0.0),
            high_cb: (0.0, 0.0),
            rate,
            period: 1.0 / rate,
        }
    }

    /// The samples its line keeps, for its lowest note.
    pub fn longest(lowest: f32, rate: f32) -> usize {
        (rate / lowest.max(1.0)).ceil() as usize + 4
    }

    /// Tunes the loop where what it was tuned for has changed.
    fn tune(&mut self, hertz: f32, brightness: f32, decay: f32) {
        let now = [hertz, brightness, decay];
        if now.map(f32::to_bits) == self.heard.map(f32::to_bits) {
            return;
        }
        self.heard = now;
        let longest = self.line.longest();
        let hertz = if hertz.is_finite() { hertz } else { 440.0 };
        let samples = (self.rate / hertz.max(1.0)).clamp(3.0, longest);
        let hertz = self.rate / samples;
        let r = if brightness.is_finite() { brightness.max(1.0) } else { 1000.0 };
        let t0 = f64::from(warped(hertz, self.period));
        let (g_low, g_high) = (t0 * f64::from(r), t0 / f64::from(r));
        let (a, b_low) = (g_low / (1.0 + g_low), (g_low - 1.0) / (g_low + 1.0));
        let (c, b_high) = (1.0 / (1.0 + g_high), (g_high - 1.0) / (g_high + 1.0));
        let w = std::f64::consts::TAU / f64::from(samples);
        let cw = w.cos();
        let under = |b: f64| (1.0 + 2.0 * b * cw + b * b).sqrt();
        let phase_at = |w: f64| {
            let turn = |b: f64| libm::atan2(b * w.sin(), 1.0 + b * w.cos());
            (-w / 2.0 + turn(b_low)) + (std::f64::consts::FRAC_PI_2 - w / 2.0 + turn(b_high))
        };
        let lag = -phase_at(w) / w;
        let step = w * 1e-4;
        let group = -(phase_at(w + step) - phase_at(w - step)) / (2.0 * step);
        let size = a * 2.0 * (w / 2.0).cos() / under(b_low) * c * 2.0 * (w / 2.0).sin() / under(b_high);
        let decay = f64::from(decay).clamp(0.001, 1000.0);
        let trip = f64::from(samples) - lag + group;
        let fall = libm::pow(10.0, -3.0 * trip / (f64::from(self.rate) * decay));
        self.gain = (fall.min(0.99999) / size.max(1e-9)) as f32;
        self.delay = (f64::from(samples) - lag).max(2.0) as f32;
        self.low_ab = (a as f32, b_low as f32);
        self.high_cb = (c as f32, b_high as f32);
    }

    /// The string's next sample, excited by `x`, at `hertz`, with its loop's filters at
    /// `brightness` harmonics either side, held from 1 up, falling 60 dB in `decay` seconds at
    /// its fundamental.
    #[inline]
    pub fn next(&mut self, x: f32, hertz: f32, brightness: f32, decay: f32) -> f32 {
        self.tune(hertz, brightness, decay);
        // Read before the sample goes in: a delay of d is read d - 1 before the newest.
        let out = self.line.read(self.delay - 1.0);
        // Transposed direct form II, the low pass and then the high pass.
        let (a, b) = self.low_ab;
        let low = a * out + self.low;
        self.low = a * out - b * low;
        let (c, b) = self.high_cb;
        let high = c * low + self.high;
        self.high = -c * low - b * high;
        self.line.push(x + self.gain * high);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn pluck(hertz: f32, brightness: f32, decay: f32, samples: usize) -> Vec<f32> {
        let mut string = KarplusStrong::new(20.0, RATE);
        // A burst of a period of deterministic noise.
        let burst = (RATE / hertz) as usize;
        (0..samples)
            .map(|n| {
                let x = if n < burst { ((n * 7919 % 101) as f32 / 50.0) - 1.0 } else { 0.0 };
                string.next(x, hertz, brightness, decay)
            })
            .collect()
    }

    /// The fundamental, in hertz: where the Fourier transform of half a second, from a quarter
    /// of a second in, under a Hann window, peaks, searched a fifth of a cent at a time within
    /// 30 cents of `near`. A decay broadens the peak but does not move it.
    fn pitch(samples: &[f32], near: f32) -> f32 {
        let piece = &samples[12_000..36_000];
        let size = |hertz: f64| -> f64 {
            let (mut re, mut im) = (0.0, 0.0);
            let n = piece.len() as f64;
            for (k, &s) in piece.iter().enumerate() {
                let window = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n).cos();
                let w = std::f64::consts::TAU * hertz * k as f64 / f64::from(RATE);
                re += window * f64::from(s) * w.cos();
                im += window * f64::from(s) * w.sin();
            }
            re * re + im * im
        };
        let best = (-150..=150)
            .map(|step| f64::from(near) * 2f64.powf(f64::from(step) * 0.2 / 1200.0))
            .max_by(|a, b| size(*a).total_cmp(&size(*b)))
            .unwrap();
        best as f32
    }

    #[test]
    fn it_plays_in_tune_high_and_low_bright_and_dark() {
        for hertz in [55.0f32, 220.0, 880.0, 2637.0] {
            for brightness in [2.0f32, 16.0] {
                let played = pluck(hertz, brightness, 4.0, 36_000);
                let heard = pitch(&played, hertz);
                let cents = 1200.0 * (heard / hertz).log2();
                assert!(cents.abs() < 0.5, "{hertz} Hz, bright {brightness}: {cents} cents");
            }
        }
    }

    #[test]
    fn its_fundamental_falls_60_db_in_its_decay() {
        let hertz = 220.0;
        for (brightness, decay) in [(80.0, 1.0), (3.0, 2.0)] {
            let played = pluck(hertz, brightness, decay, 120_000);
            // The fundamental's level over a tenth of a second, 22 of its cycles, by one bin of a
            // Fourier transform.
            let level = |from: usize| -> f64 {
                let (mut re, mut im) = (0.0, 0.0);
                for (n, &s) in played[from..from + 4800].iter().enumerate() {
                    let w = std::f64::consts::TAU * f64::from(hertz) * n as f64 / f64::from(RATE);
                    re += f64::from(s) * w.cos();
                    im += f64::from(s) * w.sin();
                }
                10.0 * (re * re + im * im).log10()
            };
            let fall = level(4800) - level(4800 + 24_000);
            let expected = 60.0 * 0.5 / f64::from(decay);
            assert!((fall - expected).abs() < 1.0, "{fall} dB in half a second, not {expected}");
        }
    }
}

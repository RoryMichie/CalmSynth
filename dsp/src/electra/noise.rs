//! Electra X's noise oscillator, as measured: each of its noises is white noise coloured by a
//! filter that follows the pitch, or by none, at a level of its own. Each colour's power is kept
//! at the white noise's whatever the pitch, as Electra keeps it (within a dB from C2 to C4); the
//! level each has against the white is the import's to set.
//!
//! The colours were fitted to Electra's spectra at C2 and C4 (docs/electra.md, section 5.2):
//! white; pink, the same at every pitch; brown, falling 6 dB an octave; a one-pole or two-pole
//! low pass at a multiple of the pitch; a band pass about it; and noise held at a multiple of the pitch then
//! low passed. The tone is the wavetable oscillator's, about the pitch.

use super::wavetable::{TONE_HARMONICS, tone_of};

/// A noise's colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Colour {
    White,
    Pink,
    Brown,
    /// A two-pole low pass at this many times the pitch.
    Low(f32),
    /// A one-pole low pass at this many times the pitch.
    Soft(f32),
    /// A band pass at this many times the pitch, of this Q.
    Band(f32, f32),
    /// Held at this many times the pitch, then a one-pole low pass at that many.
    Held(f32, f32),
}

/// Pink noise's parallel one-poles (Paul Kellet's), their poles and gains, and the white
/// noise's share now and a sample ago; and the gain that brings it to the white noise's power.
const PINK_POLES: [f32; 6] = [0.99886, 0.99332, 0.969, 0.8665, 0.55, -0.7616];
const PINK_GAINS: [f32; 6] = [0.0555179, 0.0750759, 0.153852, 0.3104856, 0.5329522, -0.016898];
const PINK_NOW: f32 = 0.5362;
const PINK_LAST: f32 = 0.115926;
const PINK_LEVEL: f32 = 1.0 / 3.043;

/// One voice's noise.
#[derive(Clone, Debug)]
pub struct ElectraNoise {
    rate: f64,
    seed: u32,
    pink: [f32; 6],
    last: f32,
    /// The filters' states: a state-variable filter's two, or the brown's integrator.
    s1: f32,
    s2: f32,
    /// The held noise: its value and how far through its hold.
    held: f32,
    hold: f64,
    low: f32,
}

impl ElectraNoise {
    pub fn new(rate: f64, seed: u32) -> Self {
        Self { rate, seed: seed | 1, pink: [0.0; 6], last: 0.0, s1: 0.0, s2: 0.0, held: 0.0, hold: 1.0, low: 0.0 }
    }

    /// White noise of power 1.
    fn white(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0) * 3.0_f32.sqrt()
    }

    /// A state-variable filter's low and band outputs at `hertz` and `q`, of input `x`.
    fn svf(&mut self, x: f32, hertz: f64, q: f32) -> (f32, f32) {
        let g = (std::f64::consts::PI * hertz.clamp(1.0, 0.45 * self.rate) / self.rate).tan() as f32;
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        let v3 = x - self.s2;
        let v1 = a1 * self.s1 + g * a1 * v3;
        let v2 = self.s2 + g * v1;
        self.s1 = 2.0 * v1 - self.s1;
        self.s2 = 2.0 * v2 - self.s2;
        (v2, v1)
    }

    /// The next sample of `colour` at a pitch of `hertz`, through the tone, -1 to 1.
    pub fn next(&mut self, colour: Colour, hertz: f64, tone: f32) -> f32 {
        let hertz = if hertz.is_finite() { hertz.abs().clamp(1.0, 0.5 * self.rate) } else { 1.0 };
        let w = self.white();
        let x = match colour {
            Colour::White => w,
            Colour::Pink => {
                let mut y = PINK_NOW * w + PINK_LAST * self.last;
                for k in 0..6 {
                    self.pink[k] = PINK_POLES[k] * self.pink[k] + PINK_GAINS[k] * w;
                    y += self.pink[k];
                }
                self.last = w;
                y * PINK_LEVEL
            }
            Colour::Brown => {
                // Leaking below 20 Hz, so that it stays about nothing.
                let p = (-std::f64::consts::TAU * 20.0 / self.rate).exp() as f32;
                self.s1 = p * self.s1 + w;
                self.s1 * (1.0 - p * p).sqrt()
            }
            Colour::Low(times) => {
                let corner = (f64::from(times) * hertz).min(0.45 * self.rate);
                // A Butterworth's noise bandwidth is 1.11 times its corner.
                let share = (2.0 * 1.11 * corner / self.rate).min(1.0) as f32;
                self.svf(w, corner, std::f32::consts::FRAC_1_SQRT_2).0 / share.sqrt()
            }
            Colour::Soft(times) => {
                let corner = (f64::from(times) * hertz).min(0.45 * self.rate);
                let g = (std::f64::consts::PI * corner / self.rate).tan() as f32;
                let a = g / (1.0 + g);
                let v = (w - self.s1) * a;
                let lp = v + self.s1;
                self.s1 = lp + v;
                // A one-pole's noise bandwidth is pi / 2 times its corner.
                let share = (std::f64::consts::PI * corner / self.rate).min(1.0) as f32;
                lp / share.sqrt()
            }
            Colour::Band(times, q) => {
                let centre = (f64::from(times) * hertz).min(0.45 * self.rate);
                let share = (std::f64::consts::PI * centre / (f64::from(q) * self.rate)).min(1.0) as f32;
                // The band output's peak is q; brought to 1.
                self.svf(w, centre, q).1 / q.max(1e-3) / share.sqrt()
            }
            Colour::Held(times, low) => {
                let speed = f64::from(times) * hertz / self.rate;
                self.hold += speed;
                if self.hold >= 1.0 {
                    self.hold -= self.hold.floor();
                    self.held = w;
                }
                let corner = (f64::from(low) * hertz).min(0.45 * self.rate);
                let g = (std::f64::consts::PI * corner / self.rate).tan() as f32;
                let a = g / (1.0 + g);
                let v = (self.held - self.s1) * a;
                let lp = v + self.s1;
                self.s1 = lp + v;
                let share = (std::f64::consts::PI * corner / (f64::from(times) * hertz)).min(1.0) as f32;
                lp / share.sqrt()
            }
        };
        let corner = (f64::from(TONE_HARMONICS) * hertz).clamp(1.0, 0.49 * self.rate);
        tone_of(&mut self.low, x, corner, self.rate, tone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn power(colour: Colour, hertz: f64) -> f32 {
        let mut n = ElectraNoise::new(48_000.0, 7);
        let x: Vec<f32> = (0..96_000).map(|_| n.next(colour, hertz, 0.0)).collect();
        let tail = &x[24_000..];
        tail.iter().map(|v| v * v).sum::<f32>() / tail.len() as f32
    }

    #[test]
    fn every_colour_keeps_about_the_white_noise_s_power_at_any_pitch() {
        for colour in [
            Colour::White,
            Colour::Pink,
            Colour::Brown,
            Colour::Low(0.8),
            Colour::Soft(0.5),
            Colour::Band(1.0, 3.0),
            Colour::Held(2.0, 0.52),
        ] {
            for hertz in [65.4, 261.6] {
                let db = 10.0 * power(colour, hertz).log10();
                assert!(db.abs() < 2.5, "{colour:?} at {hertz} Hz: {db} dB");
            }
        }
    }
}

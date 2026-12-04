//! Serum's phaser, as its code builds it (serum-notes/serum-chorus.md, section 4): eight first-order
//! allpass stages in pairs, each pair at its own multiple of the frequency, their coefficients
//! swept up by a phase folded into a triangle, the right's phase the left's plus the stereo offset,
//! with feedback from the last stage to the first.
//!
//! ```text
//! p += rate / sample rate, wrapped;  t = the left's p or the right's p + stereo, wrapped and
//! folded to a triangle from 0 to a half (1 - t past a half)
//! c_i = 2 sin(PI' RATIOS_i frequency / sample rate) for each pair i, PI' Serum's 3.1419528
//! m = 1 + 2 (2^depth - 1) t;  a_i = (1 - c_i m) / (1 + c_i m)
//! u = x + feedback y;  through each stage: o = s - a u, s = u + a o, u = o;  y = u
//! out = dry x + wet y
//! ```

/// The pairs' multiples of the frequency: Serum's spread of a half (1 + 3/2, 1 + 1/2, 1 - 1/4,
/// 1 - 3/8).
pub const RATIOS: [f32; 4] = [2.5, 1.5, 0.75, 0.625];

/// Serum's pi, which is not quite pi.
const SERUM_PI: f32 = 3.141_952_8;

/// The highest frequency, in hertz, as Serum holds it.
pub const HIGHEST: f32 = 10_000.0;

#[derive(Clone, Copy, Debug)]
pub struct PhaserSettings {
    /// Hertz.
    pub rate: f64,
    /// Hertz, the lowest the first pair sits at before its multiple.
    pub frequency: f32,
    /// Octaves the stages sweep up by at the triangle's top, nearly, where the frequency is well
    /// below the sample rate's half.
    pub depth: f32,
    pub feedback: f32,
    /// Cycles, the right's phase ahead of the left's.
    pub stereo: f64,
    pub dry: f32,
    pub wet: f32,
}

#[derive(Clone, Copy, Default)]
struct Chain {
    stages: [f32; 8],
    last: f32,
}

impl Chain {
    fn next(&mut self, x: f32, a: &[f32; 4], feedback: f32) -> f32 {
        let mut u = x + feedback * self.last;
        for (i, s) in self.stages.iter_mut().enumerate() {
            let a = a[i / 2];
            let o = *s - a * u;
            *s = u + a * o;
            u = o;
        }
        self.last = u;
        u
    }
}

pub struct SpreadPhaser {
    chains: [Chain; 2],
    phase: f64,
    rate: f64,
    /// The frequency the coefficients were last worked out at, and them.
    frequency: f32,
    c: [f32; 4],
}

impl SpreadPhaser {
    pub fn new(sample_rate: f64) -> Self {
        Self { chains: [Chain::default(); 2], phase: 0.0, rate: sample_rate, frequency: f32::NAN, c: [0.0; 4] }
    }

    /// Silence, as when it was made; the phase carries on where it was.
    pub fn clear(&mut self) {
        self.chains = [Chain::default(); 2];
    }

    pub fn next(&mut self, x: [f32; 2], s: &PhaserSettings) -> [f32; 2] {
        self.phase += s.rate.max(0.0) / self.rate;
        self.phase -= self.phase.floor();
        let frequency = s.frequency.clamp(0.0, HIGHEST);
        if frequency != self.frequency {
            self.frequency = frequency;
            for (c, ratio) in self.c.iter_mut().zip(RATIOS) {
                *c = 2.0 * (SERUM_PI * ratio * frequency / self.rate as f32).sin();
            }
        }
        let swing = 2.0 * (s.depth.clamp(0.0, 8.0).exp2() - 1.0);
        let feedback = s.feedback.clamp(-0.99, 0.99);
        let mut out = [0.0f32; 2];
        for c in 0..2 {
            let mut t = self.phase + if c == 1 { s.stereo } else { 0.0 };
            t -= t.floor();
            if t > 0.5 {
                t = 1.0 - t;
            }
            let m = 1.0 + swing * t as f32;
            let a = self.c.map(|c| (1.0 - c * m) / (1.0 + c * m));
            let y = self.chains[c].next(x[c], &a, feedback);
            out[c] = s.dry * x[c] + s.wet * y;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> PhaserSettings {
        PhaserSettings { rate: 0.0, frequency: 565.69, depth: 0.0, feedback: 0.0, stereo: 0.0, dry: 0.0, wet: 1.0 }
    }

    #[test]
    fn with_no_feedback_it_passes_every_frequency_at_its_level() {
        // Allpass stages alone: a sine at any frequency comes out at the level it went in.
        for hz in [100.0f64, 1_000.0, 8_000.0] {
            let mut p = SpreadPhaser::new(48_000.0);
            let s = settings();
            let mut energy = [0.0f64; 2];
            for i in 0..48_000 {
                let x = (std::f64::consts::TAU * hz * i as f64 / 48_000.0).sin() as f32;
                let y = p.next([x, x], &s)[0];
                if i >= 24_000 {
                    energy[0] += f64::from(x * x);
                    energy[1] += f64::from(y * y);
                }
            }
            assert!((energy[1] / energy[0] - 1.0).abs() < 1e-3, "{hz} Hz: {energy:?}");
        }
    }

    #[test]
    fn mixed_half_and_half_it_cuts_notches() {
        // Dry and wet alike: somewhere the eight stages turn a sine over, and it all but vanishes.
        let mut quietest = f64::MAX;
        for k in 0..60 {
            let hz = 50.0 * 1.1f64.powi(k);
            let mut p = SpreadPhaser::new(48_000.0);
            let s = PhaserSettings { dry: 0.5, wet: 0.5, ..settings() };
            let mut energy = 0.0;
            for i in 0..24_000 {
                let x = (std::f64::consts::TAU * hz * i as f64 / 48_000.0).sin() as f32;
                let y = p.next([x, x], &s)[0];
                if i >= 12_000 {
                    energy += f64::from(y * y);
                }
            }
            quietest = quietest.min(energy / 6_000.0);
        }
        assert!(quietest < 0.01, "the deepest notch keeps {quietest} of the power");
    }

    #[test]
    fn it_stays_finite_with_everything_at_its_most() {
        let mut p = SpreadPhaser::new(44_100.0);
        let s = PhaserSettings {
            rate: 20.0,
            frequency: 10_000.0,
            depth: 5.0,
            feedback: 1.0,
            stereo: 0.5,
            dry: 1.0,
            wet: 1.0,
        };
        for i in 0..100_000 {
            let x = if i % 89 < 44 { 2.0 } else { -2.0 };
            let y = p.next([x, -x], &s);
            assert!(y[0].is_finite() && y[1].is_finite() && y[0].abs() < 1e3);
        }
    }
}

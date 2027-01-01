//! Electra X's noise oscillator, as measured: each of its noises is white noise coloured by a
//! filter that follows the pitch, or by none, at a level of its own. Each colour's power is kept
//! at the white noise's whatever the pitch, as Electra keeps it (within a dB from C2 to C4); the
//! level each has against the white is the import's to set.
//!
//! The colours were fitted to Electra's spectra at C2 and C4 (docs/electra.md, section 5.2):
//! white; pink, the same at every pitch; brown, falling 6 dB an octave; a one-pole or two-pole
//! low pass at a multiple of the pitch; a band pass about it; noise held at a multiple of the
//! pitch then low passed; a square whose cycles' lengths wander, Bandlimited; and a resonant low
//! pass, Lowpass, whose Q, as Bandpass's, is its pulse width's. The tone is the wavetable oscillator's, about the pitch.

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
    /// A square at the pitch, each cycle's length drawn afresh within this share either side of
    /// its own: Electra's Bandlimited, which its pulse width spreads from a tone to a noise.
    Square(f32),
    /// A two-pole low pass at this many times the pitch, of this Q: Electra's Lowpass, which its
    /// pulse width makes resonant.
    Resonant(f32, f32),
}

/// The Q of Electra's Lowpass and Bandpass noises by their pulse width (Pw, 0 to 1), alike for
/// both: read from each one's skirts at 2 and 3 times the pitch, its power brought to 1 (within
/// about 15 percent of each other and of a least-squares fit up to 0.7; past 0.7 each is all but
/// a sine) (work/electra bp2.py and bp4.py).
pub fn width_q(width: f32) -> f32 {
    const AT: [(f32, f32); 14] = [
        (0.0, 1.1),
        (0.05, 1.4),
        (0.1, 1.9),
        (0.15, 2.4),
        (0.2, 3.7),
        (0.25, 4.7),
        (0.3, 6.8),
        (0.4, 12.4),
        (0.5, 28.0),
        (0.6, 49.0),
        (0.7, 80.0),
        (0.8, 230.0),
        (0.9, 260.0),
        (1.0, 345.0),
    ];
    let w = width.clamp(0.0, 1.0);
    for pair in AT.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        if w <= x1 {
            // Between the points, evenly in its logarithm.
            return libm::expf(libm::logf(y0) + (libm::logf(y1) - libm::logf(y0)) * (w - x0) / (x1 - x0));
        }
    }
    AT[13].1
}

/// Bandlimited's jitter by its pulse width (Pw, 0 to 1), fitted to Electra's power by octave
/// from a quarter of the pitch to eight times at C2 and C4, each within about 1 dB
/// (work/electra bl7.py and bl8.py).
pub fn square_jitter(width: f32) -> f32 {
    const AT: [(f32, f32); 6] = [(0.0, 0.0), (0.03, 0.06), (0.1, 0.14), (0.3, 0.43), (0.5, 0.51), (1.0, 0.67)];
    let w = width.clamp(0.0, 1.0);
    for pair in AT.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        if w <= x1 {
            return y0 + (y1 - y0) * (w - x0) / (x1 - x0);
        }
    }
    AT[5].1
}

/// PolyBLEP's correction for a step of 2 at `t`, through a cycle that moves `dt` a sample.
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
    /// The square's place in its cycle and the cycle's length against the pitch's.
    phase: f64,
    stretch: f64,
}

impl ElectraNoise {
    pub fn new(rate: f64, seed: u32) -> Self {
        Self {
            rate,
            seed: seed | 1,
            pink: [0.0; 6],
            last: 0.0,
            s1: 0.0,
            s2: 0.0,
            held: 0.0,
            hold: 1.0,
            low: 0.0,
            phase: 0.0,
            stretch: 1.0,
        }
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
            Colour::Resonant(times, q) => {
                let corner = (f64::from(times) * hertz).min(0.45 * self.rate);
                // A two-pole low pass's noise bandwidth is pi / 2 times its corner times its Q.
                let share = (std::f64::consts::PI * corner * f64::from(q.max(0.5)) / self.rate).min(1.0) as f32;
                self.svf(w, corner, q.max(0.5)).0 / share.sqrt()
            }
            Colour::Square(jitter) => {
                let dt = (hertz / self.rate / self.stretch).min(0.5);
                let t = self.phase;
                let mut y = if t < 0.5 { 1.0 } else { -1.0 };
                y += blep(t, dt);
                y -= blep((t + 0.5) % 1.0, dt);
                self.phase += dt;
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                    let u = w / 3.0_f32.sqrt();
                    self.stretch = 1.0 + f64::from(jitter.clamp(0.0, 0.9) * u);
                }
                y as f32
            }
        };
        let corner = (f64::from(TONE_HARMONICS) * hertz).clamp(1.0, 0.49 * self.rate);
        tone_of(&mut self.low, x, corner, self.rate, tone)
    }
}

/// When Electra's noise syncs the oscillator after it, as measured: not where the noise heard
/// crosses zero, nor on its cycles, but where a noise of its own crosses zero rising, a curve
/// (Catmull-Rom's) through a fresh value from -1 to 1 each half cycle of the pitch. It comes
/// round 2 cycles of the pitch apart on average, 1.7 at the median, and at least about 0.7, as
/// Electra's do from C2 to C4 (work/electra nsync1.py, nsync2.py).
#[derive(Clone, Debug)]
pub struct SyncNoise {
    rate: f64,
    seed: u32,
    phase: f64,
    points: [f32; 4],
    last: f32,
}

impl SyncNoise {
    pub fn new(rate: f64, seed: u32) -> Self {
        let mut noise = Self { rate, seed: seed | 1, phase: 0.0, points: [0.0; 4], last: 0.0 };
        for k in 0..4 {
            noise.points[k] = noise.draw();
        }
        noise.last = noise.points[1];
        noise
    }

    fn draw(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// Moves on a sample at `hertz`: whether the sync comes round on it.
    pub fn next(&mut self, hertz: f64) -> bool {
        let hertz = if hertz.is_finite() { hertz.abs().min(0.5 * self.rate) } else { 0.0 };
        self.phase += 2.0 * hertz / self.rate;
        while self.phase >= 1.0 {
            self.phase -= 1.0;
            self.points = [self.points[1], self.points[2], self.points[3], 0.0];
            self.points[3] = self.draw();
        }
        let t = self.phase as f32;
        let [xm, x0, x1, x2] = self.points;
        let c1 = 0.5 * (x1 - xm);
        let c2 = xm - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
        let c3 = 0.5 * (x2 - xm) + 1.5 * (x0 - x1);
        let y = ((c3 * t + c2) * t + c1) * t + x0;
        let rose = self.last < 0.0 && y >= 0.0;
        self.last = y;
        rose
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_noise_comes_round_every_two_cycles_or_so() {
        let mut noise = SyncNoise::new(48_000.0, 7);
        let (hz, samples) = (100.0, 4_800_000);
        let mut at = Vec::new();
        for n in 0..samples {
            if noise.next(hz) {
                at.push(n);
            }
        }
        let gaps: Vec<f64> = at.windows(2).map(|w| (w[1] - w[0]) as f64 * hz / 48_000.0).collect();
        let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
        let least = gaps.iter().cloned().fold(f64::MAX, f64::min);
        assert!((1.8..2.25).contains(&mean), "{mean}");
        assert!(least > 0.25, "{least}");
    }

    fn power(colour: Colour, hertz: f64) -> f32 {
        let mut n = ElectraNoise::new(48_000.0, 7);
        // Long enough that a band a few hertz wide is many bands' worth of samples.
        let x: Vec<f32> = (0..984_000).map(|_| n.next(colour, hertz, 0.0)).collect();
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
            Colour::Square(0.0),
            Colour::Square(0.5),
            Colour::Resonant(1.0, 1.1),
            Colour::Resonant(1.0, 28.0),
            Colour::Band(1.0, 28.0),
        ] {
            for hertz in [65.4, 261.6] {
                let db = 10.0 * power(colour, hertz).log10();
                assert!(db.abs() < 2.5, "{colour:?} at {hertz} Hz: {db} dB");
            }
        }
    }

    #[test]
    fn the_square_is_a_square_still_and_spreads_as_its_jitter_grows() {
        // At no jitter its third harmonic is 9.5 dB under the first, and nothing is at the
        // second; jittered, the second's octave fills as Electra's does at a pulse width of 0.3.
        let band = |jitter: f32, lo: f64, hi: f64| {
            let mut n = ElectraNoise::new(48_000.0, 3);
            let x: Vec<f32> = (0..96_000).map(|_| n.next(Colour::Square(jitter), 100.0, 0.0)).collect();
            let (mut p, mut all) = (0.0, 0.0);
            // A plain DFT over the band, a hertz a step.
            let mut f = 20.0;
            while f < 2000.0 {
                let (mut re, mut im) = (0.0f64, 0.0f64);
                for (i, v) in x[48_000..].iter().enumerate().step_by(2) {
                    let a = std::f64::consts::TAU * f * i as f64 / 48_000.0;
                    re += f64::from(*v) * a.cos();
                    im += f64::from(*v) * a.sin();
                }
                let e = re * re + im * im;
                all += e;
                if f >= lo && f < hi {
                    p += e;
                }
                f += 1.0;
            }
            10.0 * (p / all).log10()
        };
        assert!(band(0.0, 141.0, 283.0) < -40.0);
        let spread = band(square_jitter(0.3), 141.0, 283.0);
        assert!((spread + 9.0).abs() < 3.0, "{spread}");
    }
}

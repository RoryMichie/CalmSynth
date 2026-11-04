//! Surge XT's Vocoder, ported from Surge's VocoderEffect.cpp and VectorizedSVFilter.cpp
//! (GPL-3.0-or-later; CREDITS.md, section 1). The carrier is the sound the effect is on; the
//! modulator is a second sound (Surge's audio input).
//!
//! Up to 20 bands, in fours, spaced evenly in pitch from the lowest frequency to the highest. Each
//! band is a band pass made of two Chamberlin state variable filters one after the other, the one
//! tuned a little below the band and the other a little above (by `0.4 / Q`), each of Q
//! `20 (1 + q / 2)`. The modulator goes through its band's pair; the square of what comes out,
//! held to 6 and gated, is followed by a one-pole, and its square root scales the carrier before
//! the carrier goes through its own band's pair. The bands are summed, times 4:
//!
//! ```text
//! m      = gain * modulator                    gain = 10^((dB + 24) / 20), smoothed
//! e      = min(bp_m(m)^2, 6), 0 below gate^2   gate = 10^((gate dB + dB + 24) / 20)
//! env    = env (1 - r) + r e                   r = 0.001 * 2^(4 env follow)
//! out    = x (1 - mix) + mix * 4 sum_bands bp_c(x sqrt(env))
//! ```
//!
//! Each state variable filter, per sample, f = 2 sin(pi f / rate) and q = 1 / Q:
//!
//! ```text
//! L += f B;  H = (x q - L) - q B;  B += f H     (twice, the second taking the first's B)
//! ```
//!
//! The modulator's bands may sit elsewhere than the carrier's: its centre moved by up to 0.3 of
//! the half-span, and its span widened or narrowed by up to 0.7 of itself (Surge's Center and
//! Range), never past 60 semitones above 440 Hz.
//!
//! Surge works out its bands' tuning once every 64 blocks of 32 samples, the first time when it
//! begins; its gain, gate, envelope rate and mix every block. So does this, counting its own
//! blocks, so that it is the same whatever the host's blocks.
//!
//! Where it differs from Surge: Surge's fast square root (an approximate reciprocal of an
//! approximate reciprocal square root, good to about 12 bits) is the exact square root here, and
//! its decibels are read from its table of whole decibels drawn straight between, here worked out
//! exactly (within 0.06 dB of Surge's).
//!
//! Tested below: a band rings at its frequency and not an octave away; with the modulator silent
//! the vocoder is silent; a modulator in one band's range lets the carrier through near there.

use super::super::db_to_linear;
use super::super::fx::BlockLine;

/// The most bands.
pub const BANDS: usize = 20;
const GROUPS: usize = BANDS / 4;
/// Blocks between retunings of the bands.
const RETUNE: usize = 64;

/// Where the modulator comes from: both sides summed, the left, the right, or each side its
/// own (Surge's Input).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModulatorInput {
    Mono,
    Left,
    Right,
    Stereo,
}

/// The controls, in Surge's units: decibels, semitones from 440 Hz, and -1 to 1 or 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    pub gain: f32,
    pub gate: f32,
    pub env_follow: f32,
    pub q: f32,
    pub min_freq: f32,
    pub max_freq: f32,
    pub mod_range: f32,
    pub mod_center: f32,
    pub mix: f32,
}

impl Controls {
    /// Every control finite, a NaN or infinite one taken as Surge's default.
    fn finite(self) -> Self {
        let or = |x: f32, d: f32| if x.is_finite() { x } else { d };
        Self {
            gain: or(self.gain, 0.0),
            gate: or(self.gate, -96.0),
            env_follow: or(self.env_follow, 0.0),
            q: or(self.q, 0.0),
            min_freq: or(self.min_freq, -15.47),
            max_freq: or(self.max_freq, 49.0),
            mod_range: or(self.mod_range, 0.0),
            mod_center: or(self.mod_center, 0.0),
            mix: or(self.mix, 1.0),
        }
    }
}

/// Four of Surge's VectorizedSVFilter: four band passes side by side.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Svf4 {
    l1: [f32; 4],
    b1: [f32; 4],
    l2: [f32; 4],
    b2: [f32; 4],
    f1: [f32; 4],
    f2: [f32; 4],
    q: [f32; 4],
}

impl Svf4 {
    /// SetCoeff: each lane's frequency as a share of the rate.
    fn set_coeff(&mut self, omega: [f32; 4], q: f32, spread: f32) {
        let calc_f = |o: f32| (2.0 * libm::sin(std::f64::consts::PI * f64::from(o))) as f32;
        for i in 0..4 {
            self.f1[i] = calc_f(omega[i] * (1.0 - spread));
            self.f2[i] = calc_f(omega[i] * (1.0 + spread));
            self.q[i] = 1.0 / q;
        }
    }

    fn copy_coeff(&mut self, other: &Svf4) {
        self.f1 = other.f1;
        self.f2 = other.f2;
        self.q = other.q;
    }

    #[inline]
    fn bpf(&mut self, input: [f32; 4]) -> [f32; 4] {
        for i in 0..4 {
            self.l1[i] += self.f1[i] * self.b1[i];
            let h1 = (input[i] * self.q[i] - self.l1[i]) - self.q[i] * self.b1[i];
            self.b1[i] += self.f1[i] * h1;
            self.l2[i] += self.f2[i] * self.b2[i];
            let h2 = (self.b1[i] * self.q[i] - self.l2[i]) - self.q[i] * self.b2[i];
            self.b2[i] += self.f2[i] * h2;
        }
        self.b2
    }
}

/// Surge's vSum: (x0 + x2) + (x1 + x3).
#[inline]
fn v_sum(x: [f32; 4]) -> f32 {
    (x[0] + x[2]) + (x[1] + x[3])
}

/// Surge XT's vocoder.
#[derive(Clone, Debug)]
pub struct Vocoder {
    rate: f32,
    input: ModulatorInput,
    /// Bands in use, a multiple of 4 from 4 to 20.
    bands: usize,
    carrier_l: [Svf4; GROUPS],
    carrier_r: [Svf4; GROUPS],
    modulator: [Svf4; GROUPS],
    modulator_r: [Svf4; GROUPS],
    env: [[f32; 4]; GROUPS],
    env_r: [[f32; 4]; GROUPS],
    gain: BlockLine,
    gain_r: BlockLine,
    /// Surge's block counter, mBI.
    block_index: usize,
    /// Samples into the block.
    at: usize,
    started: bool,
    // The block's values.
    rate_env: f32,
    gate_level: f32,
    wet: f32,
}

impl Vocoder {
    /// A vocoder of `bands` (rounded down to a multiple of 4, from 4 to 20) at `rate`.
    pub fn new(bands: usize, input: ModulatorInput, rate: f64) -> Self {
        let bands = bands.clamp(4, BANDS);
        Self {
            rate: rate as f32,
            input,
            bands: bands - bands % 4,
            carrier_l: [Svf4::default(); GROUPS],
            carrier_r: [Svf4::default(); GROUPS],
            modulator: [Svf4::default(); GROUPS],
            modulator_r: [Svf4::default(); GROUPS],
            env: [[0.0; 4]; GROUPS],
            env_r: [[0.0; 4]; GROUPS],
            gain: BlockLine::default(),
            gain_r: BlockLine::default(),
            block_index: 0,
            at: 0,
            started: false,
            rate_env: 0.0,
            gate_level: 0.0,
            wet: 0.0,
        }
    }

    /// Everything it holds of the sound forgotten, as when it was made.
    pub fn clear(&mut self) {
        *self = Self::new(self.bands, self.input, f64::from(self.rate));
    }

    /// Surge's setvars: the bands tuned.
    fn tune(&mut self, c: &Controls) {
        let q = 20.0 * (1.0 + 0.5 * c.q);
        let spread = 0.4 / q;
        let active = self.bands;
        let mut flo = c.min_freq.clamp(-36.0, 36.0);
        let mut fhi = c.max_freq.clamp(0.0, 60.0);
        if flo > fhi {
            std::mem::swap(&mut flo, &mut fhi);
        }
        let df = (fhi - flo) / (active - 1) as f32;
        let hzlo = 440.0 * libm::powf(2.0, flo / 12.0);
        let dhz = libm::powf(2.0, df / 12.0);
        let mut fb = hzlo;
        let mut mb = fb;
        let mut mdhz = dhz;
        let (mc, mx) = (c.mod_center, c.mod_range);
        let separate = mc != 0.0 || mx != 0.0;
        if separate {
            let f_dist = fhi - flo;
            let half = f64::from(f_dist / 2.0);
            let m_mid = half + f64::from(flo) + 0.3 * f64::from(mc) * half;
            let m_lo = m_mid - half * (1.0 + 0.7 * f64::from(mx));
            let mut d_m = half * 2.0 * (1.0 + 0.7 * f64::from(mx)) / (active - 1) as f64;
            let m_hi = m_lo + d_m * (active - 1) as f64;
            if m_hi > 60.0 {
                d_m = (60.0 - m_lo) / (active - 1) as f64;
            }
            mb = (440.0 * libm::pow(2.0, m_lo / 12.0)) as f32;
            mdhz = libm::pow(2.0, d_m / 12.0) as f32;
        }
        let inv = 1.0 / self.rate;
        let mut freq = [0.0f32; 4];
        let mut freq_m = [0.0f32; 4];
        for i in 0..active.min(BANDS) {
            freq[i & 3] = fb * inv;
            freq_m[i & 3] = mb * inv;
            if i & 3 == 3 {
                let j = i >> 2;
                self.carrier_l[j].set_coeff(freq, q, spread);
                let left = self.carrier_l[j];
                self.carrier_r[j].copy_coeff(&left);
                if separate {
                    self.modulator[j].set_coeff(freq_m, q, spread);
                    if self.input == ModulatorInput::Stereo {
                        self.modulator_r[j].set_coeff(freq_m, q, spread);
                    } else {
                        let m = self.modulator[j];
                        self.modulator_r[j].copy_coeff(&m);
                    }
                } else {
                    self.modulator[j].copy_coeff(&left);
                    let right = self.carrier_r[j];
                    self.modulator_r[j].copy_coeff(&right);
                }
            }
            fb *= dhz;
            mb *= mdhz;
        }
    }

    /// The block's start: Surge's process up to its loop over samples.
    fn begin_block(&mut self, c: &Controls) {
        if !self.started {
            self.started = true;
            self.tune(c);
        }
        self.block_index = (self.block_index + 1) & (RETUNE - 1);
        if self.block_index == 0 {
            self.tune(c);
        }
        self.wet = c.mix;
        self.rate_env = 0.001 * libm::powf(2.0, 4.0 * c.env_follow);
        let gain = c.gain + 24.0;
        self.gain.set_target_smoothed(db_to_linear(gain));
        self.gain_r.set_target_smoothed(db_to_linear(gain));
        let gate = db_to_linear(c.gate + gain);
        self.gate_level = gate * gate;
    }

    /// Whether the next sample begins a block, where the controls are read; between, they are
    /// not, so a caller may skip working them out.
    pub fn block_starts(&self) -> bool {
        self.at == 0
    }

    /// One sample of the carrier `x` and the modulator `m`, each left and right, with the
    /// controls as they are; the vocoded sound.
    pub fn next(&mut self, x: [f32; 2], m: [f32; 2], controls: &Controls) -> [f32; 2] {
        if self.at == 0 {
            self.begin_block(&controls.finite());
        }
        let k = self.at;
        self.at = (self.at + 1) % super::super::BLOCK;
        let m = [if m[0].is_finite() { m[0] } else { 0.0 }, if m[1].is_finite() { m[1] } else { 0.0 }];
        let (mod_l, mod_r) = match self.input {
            ModulatorInput::Mono => (m[0] + m[1], 0.0),
            _ => (m[0], m[1]),
        };
        let mod_l = mod_l * self.gain.at(k);
        let mod_r = mod_r * self.gain_r.at(k);
        let rate = self.rate_env;
        let ratem1 = 1.0 - rate;
        let gate = self.gate_level;
        let groups = (self.bands >> 2).min(GROUPS);
        let mut left_sum = [0.0f32; 4];
        let mut right_sum = [0.0f32; 4];
        let shape = |e: f32| {
            let e = (e * e).min(6.0);
            if e >= gate { e } else { 0.0 }
        };
        if self.input == ModulatorInput::Stereo {
            for j in 0..groups {
                let ml = self.modulator[j].bpf([mod_l; 4]);
                let mr = self.modulator_r[j].bpf([mod_r; 4]);
                let mut gl = [0.0f32; 4];
                let mut gr = [0.0f32; 4];
                for i in 0..4 {
                    self.env[j][i] = self.env[j][i] * ratem1 + rate * shape(ml[i]);
                    self.env_r[j][i] = self.env_r[j][i] * ratem1 + rate * shape(mr[i]);
                    gl[i] = x[0] * self.env[j][i].sqrt();
                    gr[i] = x[1] * self.env_r[j][i].sqrt();
                }
                let cl = self.carrier_l[j].bpf(gl);
                let cr = self.carrier_r[j].bpf(gr);
                for i in 0..4 {
                    left_sum[i] += cl[i];
                    right_sum[i] += cr[i];
                }
            }
        } else {
            let input = if self.input == ModulatorInput::Right { mod_r } else { mod_l };
            for j in 0..groups {
                let me = self.modulator[j].bpf([input; 4]);
                let mut gl = [0.0f32; 4];
                let mut gr = [0.0f32; 4];
                for i in 0..4 {
                    self.env[j][i] = self.env[j][i] * ratem1 + rate * shape(me[i]);
                    let s = self.env[j][i].sqrt();
                    gl[i] = x[0] * s;
                    gr[i] = x[1] * s;
                }
                let cl = self.carrier_l[j].bpf(gl);
                let cr = self.carrier_r[j].bpf(gr);
                for i in 0..4 {
                    left_sum[i] += cl[i];
                    right_sum[i] += cr[i];
                }
            }
        }
        let in_mul = (1.0 - f64::from(self.wet)) as f32;
        [x[0] * in_mul + self.wet * v_sum(left_sum) * 4.0, x[1] * in_mul + self.wet * v_sum(right_sum) * 4.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn controls() -> Controls {
        Controls {
            gain: 0.0,
            gate: -96.0,
            env_follow: 0.0,
            q: 0.0,
            min_freq: 12.0 * (180.0f32 / 440.0).log2(),
            max_freq: 12.0 * (7500.0f32 / 440.0).log2(),
            mod_range: 0.0,
            mod_center: 0.0,
            mix: 1.0,
        }
    }

    fn sine(f: f64, n: usize) -> f32 {
        (2.0 * std::f64::consts::PI * f * n as f64 / RATE).sin() as f32
    }

    /// One band pass pair passes its own frequency and stops one an octave off.
    #[test]
    fn a_band_rings_at_its_frequency() {
        let measure = |f: f64| {
            let mut svf = Svf4::default();
            let q = 20.0;
            svf.set_coeff([(1000.0 / RATE) as f32; 4], q, 0.4 / q);
            let mut peak = 0.0f32;
            for n in 0..48_000 {
                let y = svf.bpf([sine(f, n); 4])[0];
                if n > 24_000 {
                    peak = peak.max(y.abs());
                }
            }
            peak
        };
        let at = measure(1000.0);
        let off = measure(2000.0);
        assert!(at > 20.0 * off, "{at} {off}");
    }

    /// A silent modulator leaves the carrier silent at a mix of 1.
    #[test]
    fn a_silent_modulator_is_silence() {
        let mut v = Vocoder::new(20, ModulatorInput::Mono, RATE);
        let c = controls();
        let mut most = 0.0f32;
        for n in 0..9_600 {
            let saw = ((n as f32 * 440.0 / 48_000.0) % 1.0) * 2.0 - 1.0;
            let y = v.next([saw, saw], [0.0, 0.0], &c);
            most = most.max(y[0].abs());
        }
        assert_eq!(most, 0.0);
    }

    /// A modulator at 1 kHz lets a carrier at 1 kHz through far louder than one at 200 Hz, and
    /// the carrier's own level is what comes out, roughly.
    #[test]
    fn the_modulator_opens_its_band() {
        let run = |carrier: f64| {
            let mut v = Vocoder::new(20, ModulatorInput::Mono, RATE);
            let c = controls();
            let mut sum = 0.0f64;
            for n in 0..48_000 {
                let m = 0.25 * sine(1000.0, n);
                let x = sine(carrier, n);
                let y = v.next([x, x], [m, m], &c);
                if n > 24_000 {
                    sum += f64::from(y[0]).powi(2);
                }
            }
            (sum / 24_000.0).sqrt()
        };
        let near = run(1000.0);
        let far = run(200.0);
        assert!(near > 10.0 * far, "{near} {far}");
        assert!(near > 0.01, "{near}");
    }
}

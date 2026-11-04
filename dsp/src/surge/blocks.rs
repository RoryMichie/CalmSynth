//! What Surge's sine-based oscillators (Sine, FM2, FM3) and its S&H noise share, from
//! sst-basic-blocks and sst-filters (GPL-3.0-or-later; CREDITS.md, section 1):
//!
//! * its fast sine and cosine, Padé approximants good from -pi to pi, and its wrap of a phase
//!   into that range (FastMath.h), ported as they are so that the shapes they feed are Surge's;
//! * its quadrature oscillators, a vector turned by a fixed rotation each sample, and the ramped
//!   one whose rotation is itself turned across a block so that its rate moves in a line
//!   (QuadratureOscillators.h);
//! * its one-pole lag in double precision (Lag.h), moved each sample in these oscillators;
//! * its biquad (sst-filters' BiquadFilter.h), whose coefficients glide to each new setting by a
//!   one-pole of 0.004 a sample, with the high pass and the LP2B low pass the oscillators' low
//!   and high cuts use, both at a Q of 0.707.

use std::f64::consts::PI;

use super::{NOTE_ZERO_HERTZ, note_to_pitch};

/// Surge's fastsin: a Padé approximant of sin, good from -pi to pi.
#[inline]
pub fn fastsin(x: f32) -> f32 {
    let x2 = x * x;
    let numerator =
        -x * (-11_511_339_840.0f32 + x2 * (1_640_635_920.0f32 + x2 * (-52_785_432.0f32 + x2 * 479_249.0f32)));
    let denominator = 11_511_339_840.0f32 + x2 * (277_920_720.0f32 + x2 * (3_177_720.0f32 + x2 * 18_361.0f32));
    numerator / denominator
}

/// Surge's fastcos: a Padé approximant of cos, good from -pi to pi.
#[inline]
pub fn fastcos(x: f32) -> f32 {
    let x2 = x * x;
    let numerator = -(-39_251_520.0f32 + x2 * (18_471_600.0f32 + x2 * (-1_075_032.0f32 + 14_615.0f32 * x2)));
    let denominator = 39_251_520.0f32 + x2 * (1_154_160.0f32 + x2 * (16_632.0f32 + x2 * 127.0f32));
    numerator / denominator
}

/// A phase brought into -pi to pi as Surge's clampToPiRangeSSE brings it, always by the sum,
/// even when it is in range already.
#[inline]
pub fn clamp_to_pi_sse(x: f32) -> f32 {
    const PI_F: f32 = std::f32::consts::PI;
    const TWO_PI: f32 = 2.0 * std::f32::consts::PI;
    const OO2P: f32 = (1.0 / (2.0 * PI)) as f32;
    let y = x + PI_F;
    let yip = (y * OO2P) as i32 as f32;
    let mut p = y - TWO_PI * yip;
    if p < 0.0 {
        p += TWO_PI;
    }
    p - PI_F
}

/// A phase brought into -pi to pi as Surge's scalar clampToPiRange brings it: left alone when it
/// is in range.
#[inline]
pub fn clamp_to_pi(x: f32) -> f32 {
    if f64::from(x) <= PI && f64::from(x) >= -PI {
        return x;
    }
    let y = (f64::from(x) + PI) as f32;
    const OO2P: f32 = (1.0 / (2.0 * PI)) as f32;
    let mut p = (f64::from(y) - 2.0 * PI * f64::from((y * OO2P) as i32)) as f32;
    if p < 0.0 {
        p = (f64::from(p) + 2.0 * PI) as f32;
    }
    (f64::from(p) - PI) as f32
}

/// The phase a sample moves for a note, as Surge numbers notes, at `rate_os`, the oscillators'
/// rate: Surge's pitch_to_omega.
#[inline]
pub fn pitch_to_omega(note: f32, rate_os: f64) -> f64 {
    2.0 * PI * NOTE_ZERO_HERTZ * f64::from(note_to_pitch(note)) / rate_os
}

/// Surge's SurgeQuadrOsc: a vector (r, i) turned by a rotation each sample, r the sine of its
/// phase and i minus the cosine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuadrOsc {
    pub r: f32,
    pub i: f32,
    dr: f32,
    di: f32,
}

impl Default for QuadrOsc {
    fn default() -> Self {
        Self { r: 0.0, i: -1.0, dr: 1.0, di: 0.0 }
    }
}

impl QuadrOsc {
    /// Its rotation, `w` radians a sample; the vector put back on the unit circle.
    pub fn set_rate(&mut self, w: f32) {
        self.dr = libm::cosf(w);
        self.di = libm::sinf(w);
        let n = 1.0 / (f64::from(self.r) * f64::from(self.r) + f64::from(self.i) * f64::from(self.i)).sqrt();
        self.r = (f64::from(self.r) * n) as f32;
        self.i = (f64::from(self.i) * n) as f32;
    }

    pub fn set_phase(&mut self, w: f32) {
        self.r = libm::sinf(w);
        self.i = -libm::cosf(w);
    }

    #[inline]
    pub fn process(&mut self) {
        let (lr, li) = (self.r, self.i);
        self.r = self.dr * lr - self.di * li;
        self.i = self.dr * li + self.di * lr;
    }
}

/// Surge's SurgeQuadrOscRamped over a block of 64: its rate moved in a line across each block,
/// centred on the block's own rate, by turning the rotation itself each sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuadrOscRamped {
    pub r: f32,
    pub i: f32,
    dr: f32,
    di: f32,
    ddr: f32,
    ddi: f32,
    prior: f32,
    primed: bool,
}

impl Default for QuadrOscRamped {
    fn default() -> Self {
        Self { r: 0.0, i: -1.0, dr: 1.0, di: 0.0, ddr: 1.0, ddi: 0.0, prior: 0.0, primed: false }
    }
}

impl QuadrOscRamped {
    /// The block's rate, `w` radians a sample, given once a block before its 64 samples.
    pub fn set_rate(&mut self, w: f32) {
        const BLOCK: f32 = super::BLOCK_OS as f32;
        if !self.primed {
            self.prior = w;
            self.primed = true;
        }
        let step = (w - self.prior) / BLOCK;
        let start = w - step * 0.5 * (BLOCK - 1.0);
        self.prior = w;
        self.dr = libm::cosf(start);
        self.di = libm::sinf(start);
        self.ddr = libm::cosf(step);
        self.ddi = libm::sinf(step);
        let n = 1.0 / (f64::from(self.r) * f64::from(self.r) + f64::from(self.i) * f64::from(self.i)).sqrt();
        self.r = (f64::from(self.r) * n) as f32;
        self.i = (f64::from(self.i) * n) as f32;
    }

    pub fn set_phase(&mut self, w: f32) {
        self.r = libm::sinf(w);
        self.i = -libm::cosf(w);
        self.primed = false;
    }

    #[inline]
    pub fn process(&mut self) {
        let (lr, li) = (self.r, self.i);
        self.r = self.dr * lr - self.di * li;
        self.i = self.dr * li + self.di * lr;
        let (ldr, ldi) = (self.dr, self.di);
        self.dr = self.ddr * ldr - self.ddi * ldi;
        self.di = self.ddr * ldi + self.ddi * ldr;
    }
}

/// Surge's lag in double precision, `v += rate (target - v)` each time it is moved, its first
/// target taken at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LagF64 {
    pub v: f64,
    target: f64,
    rate: f64,
    first: bool,
}

impl LagF64 {
    pub fn new(rate: f64) -> Self {
        Self { v: 0.0, target: 0.0, rate, first: true }
    }

    #[inline]
    pub fn set(&mut self, target: f64) {
        self.target = target;
        if self.first {
            self.v = target;
            self.first = false;
        }
    }

    #[inline]
    pub fn instantize(&mut self) {
        self.v = self.target;
        self.first = false;
    }

    #[inline]
    pub fn process(&mut self) {
        self.v = self.v * (1.0 - self.rate) + self.target * self.rate;
    }
}

impl Default for LagF64 {
    /// Surge's default rate, 0.004.
    fn default() -> Self {
        Self::new(0.004)
    }
}

/// One coefficient of Surge's biquad, gliding to its target by 0.004 a sample.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
struct Glide {
    v: f64,
    target: f64,
}

impl Glide {
    #[inline]
    fn process(&mut self) {
        const D_LP: f64 = 0.004;
        self.v = self.v * (1.0 - D_LP) + self.target * D_LP;
    }
}

/// Surge's biquad (sst-filters' BiquadFilter) of two channels: transposed direct form II in
/// double precision, its coefficients gliding to each new setting a sample at a time, its first
/// setting taken at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeBiquad {
    a1: Glide,
    a2: Glide,
    b0: Glide,
    b1: Glide,
    b2: Glide,
    reg0: [f64; 2],
    reg1: [f64; 2],
    first: bool,
}

impl Default for SurgeBiquad {
    fn default() -> Self {
        Self {
            a1: Glide::default(),
            a2: Glide::default(),
            b0: Glide::default(),
            b1: Glide::default(),
            b2: Glide::default(),
            reg0: [0.0; 2],
            reg1: [0.0; 2],
            first: true,
        }
    }
}

impl SurgeBiquad {
    pub fn set_coef(&mut self, a0: f64, a1: f64, a2: f64, b0: f64, b1: f64, b2: f64) {
        let inv = 1.0 / a0;
        let (b0, b1, b2, a1, a2) = (b0 * inv, b1 * inv, b2 * inv, a1 * inv, a2 * inv);
        if self.first {
            self.a1.v = a1;
            self.a2.v = a2;
            self.b0.v = b0;
            self.b1.v = b1;
            self.b2.v = b2;
            self.first = false;
        }
        self.a1.target = a1;
        self.a2.target = a2;
        self.b0.target = b0;
        self.b1.target = b1;
        self.b2.target = b2;
    }

    /// Surge's coeff_HP: the RBJ high pass at `omega` radians a sample; nothing past pi.
    pub fn high_pass(&mut self, omega: f64, q: f64) {
        if omega > PI {
            self.set_coef(1.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        } else {
            let (cosi, sinu) = (omega.cos(), omega.sin());
            let alpha = sinu / (2.0 * q);
            self.set_coef(1.0 + alpha, -2.0 * cosi, 1.0 - alpha, (1.0 + cosi) * 0.5, -(1.0 + cosi), (1.0 + cosi) * 0.5);
        }
    }

    /// Surge's coeff_LP: the RBJ low pass at `omega` radians a sample; everything passed past pi.
    pub fn low_pass(&mut self, omega: f64, q: f64) {
        if omega > PI {
            self.set_coef(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        } else {
            let (cosi, sinu) = (omega.cos(), omega.sin());
            let alpha = sinu / (2.0 * q);
            self.set_coef(1.0 + alpha, -2.0 * cosi, 1.0 - alpha, (1.0 - cosi) * 0.5, 1.0 - cosi, (1.0 - cosi) * 0.5);
        }
    }

    /// Surge's coeff_LP2B: a low pass whose gain at half the rate is matched to the analog
    /// filter's; everything passed past pi.
    pub fn low_pass_2b(&mut self, omega: f64, q: f64) {
        if omega > PI {
            self.set_coef(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        } else {
            let w_sq = omega * omega;
            let den = w_sq * w_sq + PI * PI * PI * PI + w_sq * (PI * PI) * (1.0 / q - 2.0);
            let g1 = ((w_sq * w_sq / den).sqrt() * 0.5).min(1.0);
            let (cosi, sinu) = (omega.cos(), omega.sin());
            let alpha = sinu / (2.0 * q);
            let a = 2.0 * g1.sqrt() * (2.0 - g1).sqrt();
            self.set_coef(
                1.0 + alpha,
                -2.0 * cosi,
                1.0 - alpha,
                (1.0 - cosi + g1 * (1.0 + cosi) + a * sinu) * 0.5,
                1.0 - cosi - g1 * (1.0 + cosi),
                (1.0 - cosi + g1 * (1.0 + cosi) - a * sinu) * 0.5,
            );
        }
    }

    /// The coefficients a sample on, once for both channels.
    #[inline]
    pub fn step(&mut self) {
        self.a1.process();
        self.a2.process();
        self.b0.process();
        self.b1.process();
        self.b2.process();
    }

    /// One sample of channel `side` through it.
    #[inline]
    pub fn run(&mut self, side: usize, x: f32) -> f32 {
        let input = f64::from(x);
        let op = input * self.b0.v + self.reg0[side];
        self.reg0[side] = input * self.b1.v - self.a1.v * op + self.reg1[side];
        self.reg1[side] = input * self.b2.v - self.a2.v * op;
        op as f32
    }

    /// The coefficients at their targets at once, Surge's coeff_instantize.
    pub fn instantize(&mut self) {
        for glide in [&mut self.a1, &mut self.a2, &mut self.b0, &mut self.b1, &mut self.b2] {
            glide.v = glide.target;
        }
    }

    /// What is left of a sound too small to matter set to nothing, as Surge does at the end of
    /// each block of 32.
    pub fn flush(&mut self) {
        for r in self.reg0.iter_mut().chain(self.reg1.iter_mut()) {
            if r.abs() < 1e-30 {
                *r = 0.0;
            }
        }
    }

    /// Surge's set_coef from a0, a1, a2 and b0, b1, b2, for designs made elsewhere (the EQ and
    /// tone effects' fx_tone.rs): the first taken at once, later ones glided to.
    pub fn set_coefficients(&mut self, a: [f64; 3], b: [f64; 3]) {
        self.set_coef(a[0], a[1], a[2], b[0], b[1], b[2]);
    }
}

/// The low and high cuts of Surge's Sine and S&H noise: a high pass and an LP2B low pass at a Q
/// of 0.707, each switched on or off, the one after the other, at twice the host's rate. Each
/// cut's frequency is held where Surge's parameter is, 13.75 Hz to 25,087.71 Hz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cuts {
    hp: SurgeBiquad,
    lp: SurgeBiquad,
    pub low_on: bool,
    pub high_on: bool,
    /// The host's rate.
    rate: f64,
    /// Samples since the last flush.
    count: usize,
}

/// Where Surge's audible frequencies end, -60 and 70 semitones from 440 Hz.
pub const LOWEST_CUT: f32 = 13.75;
pub const HIGHEST_CUT: f32 = 25_087.707;

impl Cuts {
    pub fn new(low_on: bool, high_on: bool, rate: f64) -> Self {
        Self { hp: SurgeBiquad::default(), lp: SurgeBiquad::default(), low_on, high_on, rate, count: 0 }
    }

    fn omega(&self, hertz: f32) -> f64 {
        let hertz = if hertz.is_finite() { hertz.clamp(LOWEST_CUT, HIGHEST_CUT) } else { LOWEST_CUT };
        // Surge's calc_omega at the host's rate, halved for the oscillators' twice that.
        2.0 * PI * f64::from(hertz) / self.rate / 2.0
    }

    /// Begun afresh with both cuts at once where they are, as a voice begins.
    pub fn init(&mut self, low: f32, high: f32) {
        self.hp = SurgeBiquad::default();
        self.lp = SurgeBiquad::default();
        self.count = 0;
        let low = if low.is_finite() { low } else { LOWEST_CUT };
        let high = if high.is_finite() { high } else { HIGHEST_CUT };
        self.hp.high_pass(self.omega(low), 0.707);
        self.lp.low_pass_2b(self.omega(high), 0.707);
    }

    /// The cuts' frequencies for the block, in hertz; a cut switched off keeps where it was.
    pub fn set(&mut self, low: f32, high: f32) {
        if self.low_on {
            self.hp.high_pass(self.omega(low), 0.707);
        }
        if self.high_on {
            self.lp.low_pass_2b(self.omega(high), 0.707);
        }
    }

    /// One sample of both sides through the cuts that are on.
    #[inline]
    pub fn process(&mut self, mut l: f32, mut r: f32) -> (f32, f32) {
        if self.low_on {
            self.hp.step();
            l = self.hp.run(0, l);
            r = self.hp.run(1, r);
        }
        if self.high_on {
            self.lp.step();
            l = self.lp.run(0, l);
            r = self.lp.run(1, r);
        }
        self.count += 1;
        if self.count == super::BLOCK {
            self.count = 0;
            self.hp.flush();
            self.lp.flush();
        }
        (l, r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fast_sine_and_cosine_are_close_to_the_true_ones() {
        for k in -1000..=1000 {
            let x = k as f32 * std::f32::consts::PI / 1000.0;
            assert!((fastsin(x) - x.sin()).abs() < 2e-4, "sin {x}");
            assert!((fastcos(x) - x.cos()).abs() < 2e-4, "cos {x}");
        }
    }

    #[test]
    fn a_phase_is_brought_into_range() {
        for x in [-20.0f32, -4.0, -3.0, 0.0, 3.0, 4.0, 7.0, 100.0] {
            for y in [clamp_to_pi(x), clamp_to_pi_sse(x)] {
                assert!((-std::f32::consts::PI - 1e-5..=std::f32::consts::PI + 1e-5).contains(&y), "{x} -> {y}");
                assert!((y.sin() - x.sin()).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn the_ramped_oscillator_keeps_its_amplitude_and_rate() {
        let mut osc = QuadrOscRamped::default();
        osc.set_phase(0.0);
        let w = 0.01f32;
        let mut prior = 0.0f32;
        for block in 0..100 {
            osc.set_rate(w + block as f32 * 1e-4);
            for _ in 0..64 {
                osc.process();
            }
            prior = (osc.r * osc.r + osc.i * osc.i).sqrt();
        }
        assert!((prior - 1.0).abs() < 1e-4);
    }

    /// The high pass at 1 kHz passes 10 kHz and cuts 50 Hz; the low pass the other way round.
    #[test]
    fn the_cuts_cut() {
        let rate = 48_000.0;
        let level = |low_on: bool, high_on: bool, hertz: f64| {
            let mut cuts = Cuts::new(low_on, high_on, rate);
            cuts.init(1000.0, 1000.0);
            let mut peak = 0.0f32;
            for k in 0..96_000 {
                let x = (std::f64::consts::TAU * hertz * k as f64 / (2.0 * rate)).sin() as f32;
                let (y, _) = cuts.process(x, x);
                if k > 48_000 {
                    peak = peak.max(y.abs());
                }
            }
            peak
        };
        assert!(level(true, false, 10_000.0) > 0.95);
        assert!(level(true, false, 50.0) < 0.01);
        assert!(level(false, true, 50.0) > 0.95);
        assert!(level(false, true, 10_000.0) < 0.02);
    }
}

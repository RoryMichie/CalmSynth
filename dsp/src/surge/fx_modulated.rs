//! What Surge XT's modulated delays share (beside fx.rs, what its other effects share), ported from sst-basic-blocks and sst-filters (GPL-3.0-or-later;
//! CREDITS.md, section 1): the pieces its delays, chorus, flanger, phaser, rotary speaker, and
//! ensemble are built from.
//!
//! * [`Fader`], Surge's `lipol_ps_blocksz` (BlockInterpolators.h's `lipol_sse<32, false>`): a
//!   control moved in a line across a block of 32, from where the last block left it to its new
//!   target, reaching it on the block's last sample. Most effects set it with
//!   `set_target_smoothed`, which moves the target only a quarter of the way to what was asked
//!   each block, so that a control glides in over a few blocks. (Having no first-run check, a
//!   fader Surge sets that way from nothing starts a quarter of the way there, and rises over a
//!   few milliseconds when the effect is loaded; the ports here start them where they are set,
//!   [`Fader::set_instant`], as Surge's are by the time a note is played.)
//! * [`Biquad`], sst-filters' BiquadFilter: a biquad in transposed direct form II in double
//!   precision, each coefficient moved towards its target by a one-pole lag every sample,
//!   `c += 0.004 (target - c)`, the first coefficients taken at once; its designs (RBJ's low,
//!   high, band, and all pass, Surge's LP2B) in Surge's own arithmetic.
//! * [`envelope_rate_linear`], SurgeStorage's table of `32 / (rate 2^x)`, read between its
//!   sixteenth-octave entries as Surge reads it: what a free-running LFO's phase moves a block.
//! * The clippers Surge's delay puts in its feedback (Clippers.h), and its windowed-sinc read of a
//!   delay line between samples ([`sinc_read`]).

use super::tables::{FIR_M, FIR_N, sinc};

/// Samples in Surge's block, at which its effects work out their controls.
pub const BLOCK: usize = super::BLOCK;

/// Surge's `lipol_ps_blocksz`: a control moved in a line across a block of [`BLOCK`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fader {
    current: f32,
    target: f32,
    /// Where the line starts and how far it moves across the block.
    from: f32,
    by: f32,
}

impl Fader {
    /// The next block's target, the line running from the last one: Surge's `set_target`.
    #[inline]
    pub fn set_target(&mut self, f: f32) {
        self.current = self.target;
        self.target = f;
        self.update();
    }

    /// The next block's target a quarter of the way from the last one to `f`: Surge's
    /// `set_target_smoothed`.
    #[inline]
    pub fn set_target_smoothed(&mut self, f: f32) {
        self.current = self.target;
        self.target = 0.25 * f + 0.75 * self.target;
        self.update();
    }

    /// At `f` at once, all across the block: Surge's `set_target_instant`.
    #[inline]
    pub fn set_instant(&mut self, f: f32) {
        self.target = f;
        self.current = f;
        self.update();
    }

    /// At the target at once, all across the block: Surge's `instantize`.
    #[inline]
    pub fn instantize(&mut self) {
        self.current = self.target;
        self.update();
    }

    /// The target the line reaches.
    #[inline]
    pub fn target(&self) -> f32 {
        self.target
    }

    fn update(&mut self) {
        self.from = self.current;
        self.by = self.target - self.current;
        self.current = self.target;
    }

    /// The value at sample `k` of the block, from 0: the line reaches the target at `k` = 31.
    #[inline(always)]
    pub fn at(&self, k: usize) -> f32 {
        self.from + self.by * ((k + 1) as f32 * (1.0 / BLOCK as f32))
    }
}

/// sst-basic-blocks' scalar `lipol<float, 32, true>`: a control moved in a line across a block,
/// from its last target to its new one, read before each step, so that the block's first sample
/// hears the last target and the next block's first the new one. Its first target is taken at once.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ramp {
    pub v: f32,
    pub new_v: f32,
    dv: f32,
    started: bool,
}

impl Ramp {
    /// Surge's `newValue`.
    #[inline]
    pub fn new_value(&mut self, f: f32) {
        self.new_value_over(f, BLOCK);
    }

    /// Surge's `newValue` with the lipol's block size set to `samples`.
    #[inline]
    pub fn new_value_over(&mut self, f: f32, samples: usize) {
        self.v = self.new_v;
        self.new_v = f;
        if !self.started {
            self.v = f;
            self.started = true;
        }
        self.dv = (self.new_v - self.v) * (1.0 / samples as f32);
    }

    /// Surge's `instantize`.
    #[inline]
    pub fn instantize(&mut self) {
        self.v = self.new_v;
        self.dv = 0.0;
    }

    /// One sample's step, Surge's `process`.
    #[inline(always)]
    pub fn process(&mut self) {
        self.v += self.dv;
    }
}

/// sst-filters' BiquadFilter, in two channels.
#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    /// a1, a2, b0, b1, b2 now and where each is going.
    now: [f64; 5],
    target: [f64; 5],
    first: bool,
    registers: [[f64; 2]; 2],
}

impl Default for Biquad {
    fn default() -> Self {
        Self { now: [0.0; 5], target: [0.0; 5], first: true, registers: [[0.0; 2]; 2] }
    }
}

const LAG: f64 = 0.004;

impl Biquad {
    /// Silence, and the next coefficients taken at once: Surge's `suspend`.
    pub fn suspend(&mut self) {
        *self = Self::default();
    }

    /// Sets the coefficients' target from a0, a1, a2, b0, b1, b2 as Surge's `set_coef` does.
    pub fn set_coef(&mut self, a0: f64, a1: f64, a2: f64, b0: f64, b1: f64, b2: f64) {
        let inverse = 1.0 / a0;
        let target = [a1 * inverse, a2 * inverse, b0 * inverse, b1 * inverse, b2 * inverse];
        if self.first {
            self.now = target;
            self.first = false;
        }
        self.target = target;
    }

    /// The coefficients at their targets at once: Surge's `coeff_instantize`.
    pub fn instantize(&mut self) {
        self.now = self.target;
    }

    /// RBJ's low pass; none past pi.
    pub fn low_pass(&mut self, omega: f64, q: f64) {
        if omega > std::f64::consts::PI {
            self.set_coef(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        } else {
            let (cosi, sinu) = (libm::cos(omega), libm::sin(omega));
            let alpha = sinu / (2.0 * q);
            self.set_coef(1.0 + alpha, -2.0 * cosi, 1.0 - alpha, (1.0 - cosi) * 0.5, 1.0 - cosi, (1.0 - cosi) * 0.5);
        }
    }

    /// Surge's LP2B, a low pass keeping a little more of the top than RBJ's; none past pi.
    pub fn low_pass_2b(&mut self, omega: f64, q: f64) {
        use std::f64::consts::PI;
        if omega > PI {
            self.set_coef(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
            return;
        }
        let w_sq = omega * omega;
        let den = (w_sq * w_sq) + (PI * PI * PI * PI) + w_sq * (PI * PI) * (1.0 / q - 2.0);
        let g1 = (libm::sqrt((w_sq * w_sq) / den) * 0.5).min(1.0);
        let (cosi, sinu) = (libm::cos(omega), libm::sin(omega));
        let alpha = sinu / (2.0 * q);
        let a = 2.0 * libm::sqrt(g1) * libm::sqrt(2.0 - g1);
        self.set_coef(
            1.0 + alpha,
            -2.0 * cosi,
            1.0 - alpha,
            (1.0 - cosi + g1 * (1.0 + cosi) + a * sinu) * 0.5,
            1.0 - cosi - g1 * (1.0 + cosi),
            (1.0 - cosi + g1 * (1.0 + cosi) - a * sinu) * 0.5,
        );
    }

    /// RBJ's high pass; past pi, silence, as Surge's.
    pub fn high_pass(&mut self, omega: f64, q: f64) {
        if omega > std::f64::consts::PI {
            self.set_coef(1.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        } else {
            let (cosi, sinu) = (libm::cos(omega), libm::sin(omega));
            let alpha = sinu / (2.0 * q);
            self.set_coef(1.0 + alpha, -2.0 * cosi, 1.0 - alpha, (1.0 + cosi) * 0.5, -(1.0 + cosi), (1.0 + cosi) * 0.5);
        }
    }

    /// RBJ's band pass of constant peak gain, Surge's `coeff_BP`.
    pub fn band_pass(&mut self, omega: f64, q: f64) {
        let (cosi, sinu) = (libm::cos(omega), libm::sin(omega));
        let alpha = sinu / (2.0 * q);
        self.set_coef(1.0 + alpha, -2.0 * cosi, 1.0 - alpha, alpha, 0.0, -alpha);
    }

    /// RBJ's all pass; none outside 0 to pi.
    pub fn all_pass(&mut self, omega: f64, q: f64) {
        if !(0.0..=std::f64::consts::PI).contains(&omega) {
            self.set_coef(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        } else {
            let (cosi, sinu) = (libm::cos(omega), libm::sin(omega));
            let alpha = sinu / (2.0 * q);
            self.set_coef(1.0 + alpha, -2.0 * cosi, 1.0 - alpha, 1.0 - alpha, -2.0 * cosi, 1.0 + alpha);
        }
    }

    /// Surge's peakEQ: Orfanidis's band, `bandwidth` octaves wide, `gain` dB.
    pub fn peak(&mut self, omega: f64, bandwidth: f64, gain: f64) {
        let (a, b) = crate::reverb1::peak(omega, bandwidth, gain);
        self.set_coef(a[0], a[1], a[2], b[0], b[1], b[2]);
    }

    #[inline(always)]
    fn lag(&mut self) {
        for i in 0..5 {
            self.now[i] = self.now[i] * (1.0 - LAG) + self.target[i] * LAG;
        }
    }

    #[inline(always)]
    fn run(&mut self, side: usize, input: f64) -> f64 {
        let [a1, a2, b0, b1, b2] = self.now;
        let [r0, r1] = &mut self.registers[side];
        let op = input * b0 + *r0;
        *r0 = input * b1 - a1 * op + *r1;
        *r1 = input * b2 - a2 * op;
        op
    }

    /// One sample of both channels, the coefficients moved first: a sample of Surge's
    /// stereo `process_block`.
    #[inline(always)]
    pub fn process(&mut self, x: [f32; 2]) -> [f32; 2] {
        self.lag();
        [self.run(0, f64::from(x[0])) as f32, self.run(1, f64::from(x[1])) as f32]
    }

    /// One sample of both channels at the coefficients as they stand: Surge's
    /// `process_sample_nolag`.
    #[inline(always)]
    pub fn process_nolag(&mut self, x: [f32; 2]) -> [f32; 2] {
        [self.run(0, f64::from(x[0])) as f32, self.run(1, f64::from(x[1])) as f32]
    }

    /// One sample of the left channel alone: a sample of Surge's mono `process_block`.
    #[inline(always)]
    pub fn process_mono(&mut self, x: f32) -> f32 {
        self.lag();
        self.run(0, f64::from(x)) as f32
    }

    /// What Surge does at the end of each block it filters: registers below 10^-30 made 0.
    #[inline]
    pub fn flush(&mut self) {
        for side in &mut self.registers {
            for r in side {
                if r.abs() < 1e-30 {
                    *r = 0.0;
                }
            }
        }
    }
}

/// Surge's `calc_omega` for a frequency in hertz: 2 pi f / rate.
#[inline]
pub fn omega(hertz: f32, rate: f64) -> f64 {
    std::f64::consts::TAU * f64::from(hertz) / rate
}

/// SurgeStorage's `envelope_rate_linear(x)`: `32 / (rate 2^x)`, read from Surge's table of it at
/// every sixteenth of an octave from -16 and between its entries in a line, as Surge reads it.
/// An LFO of `f` Hz moves its phase `envelope_rate_linear(-log2 f)` a block.
pub fn envelope_rate_linear(x: f32, rate: f64) -> f32 {
    let entry = |i: i32| -> f32 {
        let i = i & 0x1ff;
        let k = rate * libm::pow(2.0, (f64::from(i) - 256.0) / 16.0) / BLOCK as f64;
        (1.0 / k) as f32
    };
    let x = if x.is_finite() { x.clamp(-16.0, 16.0) } else { 0.0 };
    let x = x * 16.0 + 256.0;
    let e = x as i32;
    let a = x - e as f32;
    (1.0 - a) * entry(e) + a * entry(e + 1)
}

/// Surge's cubic soft clip: x - (4/27) x^3, held from -1.5 to 1.5, so ±1 beyond.
#[inline(always)]
pub fn softclip(x: f32) -> f32 {
    let x = x.clamp(-1.5, 1.5);
    x * (-4.0 / 27.0) * (x * x) + x
}

/// Surge's tanh7: tanh's series to x^7, held from -1.139 to 1.139.
#[inline(always)]
pub fn tanh7(v: f32) -> f32 {
    let x = v.clamp(-1.139, 1.139);
    let xx = x * x;
    let x4 = xx * xx;
    let y = 1.0 + (-1.0 / 3.0) * xx + (2.0 / 15.0) * x4 + (-17.0 / 315.0) * (x4 * xx);
    y * x
}

/// Surge's hard clip at ±`limit`; a NaN lands on the limit, as Surge's min and max put it.
#[inline(always)]
pub fn hardclip(x: f32, limit: f32) -> f32 {
    let x = if x < limit { x } else { limit };
    if x > -limit { x } else { -limit }
}

/// Surge's read of a delay line between samples, as its delay and chorus read: `buffer` a power
/// of two long, written up to (not including) `wpos + k`, read `time` samples back from
/// `wpos + k - FIR_N` through the 1x sinc's 12 taps. The whole part of `time` is held from 32
/// to the line's length less 13, and the place between samples to Surge's 256.
#[inline(always)]
pub fn sinc_read(buffer: &[f32], wpos: usize, time: f32, k: usize) -> f32 {
    let length = buffer.len();
    let mask = length - 1;
    let longest = (length - FIR_N - 1) as i32;
    let whole = if time.is_nan() { BLOCK as i32 } else { (time as i32).min(longest).max(BLOCK as i32) };
    let rp = (wpos as i64 - i64::from(whole) + k as i64 - FIR_N as i64) as usize & mask;
    let place = ((FIR_M as f32 * ((whole + 1) as f32 - time)) as i32).clamp(0, FIR_M as i32 - 1) as usize;
    let table = &sinc().table_1x[place * FIR_N..place * FIR_N + FIR_N];
    let mut sum = [0.0f32; 4];
    for i in 0..FIR_N {
        sum[i & 3] += table[i] * buffer[(rp + i) & mask];
    }
    (sum[0] + sum[2]) + (sum[1] + sum[3])
}

/// Surge's `trixpan_blocks`: a sound of two channels moved towards one side by `pan`, -1 being
/// all left and 1 all right, 0 as it was.
#[inline(always)]
pub fn trixpan(pan: f32, x: [f32; 2]) -> [f32; 2] {
    let a = pan.max(0.0);
    let b = pan.min(0.0);
    [(1.0 - a) * x[0] - b * x[1], a * x[0] + (1.0 + b) * x[1]]
}

/// Surge's width: the side scaled by `width`, the mid as it was.
#[inline(always)]
pub fn widen(x: [f32; 2], width: f32) -> [f32; 2] {
    let m = 0.5 * (x[0] + x[1]);
    let s = 0.5 * (x[0] - x[1]) * width;
    [m + s, m - s]
}

/// `x`, or `or` where it is not finite.
#[inline(always)]
pub fn finite(x: f32, or: f32) -> f32 {
    if x.is_finite() { x } else { or }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_smoothed_fader_moves_a_quarter_of_the_way_each_block() {
        let mut fader = Fader::default();
        fader.set_target_smoothed(1.0);
        fader.instantize();
        assert_eq!(fader.at(0), 0.25);
        fader.set_target_smoothed(1.0);
        assert!((fader.at(31) - 0.4375).abs() < 1e-7);
        assert!((fader.at(15) - (0.25 + 0.1875 * 0.5)).abs() < 1e-6);
    }

    #[test]
    fn the_envelope_rate_is_a_block_of_the_lfos_cycle() {
        // 1 Hz at 48 kHz moves 32 / 48000 a block; between entries the table is read in a line.
        assert!((envelope_rate_linear(0.0, 48_000.0) - 32.0 / 48_000.0).abs() < 1e-9);
        let between = envelope_rate_linear(-1.5, 48_000.0);
        assert!((between / (32.0 * 2f32.powf(1.5) / 48_000.0) - 1.0).abs() < 3e-4, "{between}");
    }

    #[test]
    fn the_clippers_hold_where_surges_do() {
        assert_eq!(softclip(3.0), 1.5 - 4.0 / 27.0 * 3.375);
        assert!((softclip(3.0) - 1.0).abs() < 1e-6);
        assert!((tanh7(0.5) - 0.5f32.tanh()).abs() < 1e-3);
        assert_eq!(hardclip(f32::NAN, 1.0), 1.0);
        assert_eq!(hardclip(9.0, 8.0), 8.0);
    }

    /// A line read a whole number of samples back gives what was written then, the sinc's middle.
    #[test]
    fn the_sinc_read_finds_a_sample_written_so_long_ago() {
        let mut buffer = vec![0.0f32; 1024];
        buffer[100] = 1.0;
        // Read at wpos + k = 200 with a time t: the tap's middle is FIR_N / 2 = 6 places on from
        // rp, so the 1 at 100 is heard at time = 200 - 100 - 6 = 94, give or take the kernel.
        let heard: Vec<f32> = (90..99).map(|t| sinc_read(&buffer, 200, t as f32, 0)).collect();
        let loudest = heard.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        assert!(heard[loudest] > 0.8, "{heard:?}");
    }

    #[test]
    fn a_low_pass_passes_dc_and_a_high_pass_stops_it() {
        let mut low = Biquad::default();
        low.low_pass_2b(omega(1000.0, 48_000.0), 0.707);
        let mut high = Biquad::default();
        high.high_pass(omega(1000.0, 48_000.0), 0.707);
        let (mut l, mut h) = (0.0, 0.0);
        for _ in 0..48_000 {
            l = low.process([1.0; 2])[0];
            h = high.process([1.0; 2])[0];
        }
        assert!((l - 1.0).abs() < 1e-4 && h.abs() < 1e-4, "{l} {h}");
    }
}

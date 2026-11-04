//! Surge XT's Convolution, ported from Surge's ConvolutionEffect.cpp, with sst-filters'
//! CytomicTilt.h and sst-basic-blocks' SSESincDelayLine.h (GPL-3.0-or-later; CREDITS.md,
//! section 1). The convolving itself is CalmSynth's own (calmsynth_dsp::convolve), at no latency
//! as Surge's two-stage convolver is.
//!
//! The impulse response is made ready once, when the module is built, as Surge's `prep_ir`
//! makes it: each of its first two channels (one channel is both) brought from its own rate to
//! the rate times the size, so that played at the rate it is stretched by the size; then a share,
//! the start, cut from its front, or with reverse on from its end, and with reverse the part past
//! the reverse point turned back to front; then scaled so that the louder channel's energy (its
//! sum of squares) is a half, by no more than twice, and not at all where the energy is below
//! 0.001:
//!
//! ```text
//! ir    = resampled(channel, its rate -> rate * size)
//! ir    = ir[floor(n start)..]                           reverse off
//! ir    = ir[..n - floor(n start)], reversed from floor(n' reverse)   reverse on
//! scale = min(sqrt(1 / (2 max(E_left, E_right))), 2)     if max(E) > 0.001
//! ```
//!
//! As it plays, each block of 32: the sound is written into a sinc-read delay line of 2^19
//! samples and, once a pre-delay has ever been asked for, read back that many samples late (but
//! never less than six, the sinc's half-length), the delay following a one-pole of 0.001 a step,
//! held for the block; then convolved; then through the tilt (two of Andrew Simper's
//! trapezoidal state variable filters as a low shelf and a high shelf about the tilt centre, each
//! its A 10^(slope / 40), so that the bottom falls by the slope in dB and the top rises by it, their coefficients moved in a line across the block), a low cut and a
//! high cut (Surge's biquads at a Q of 0.707), each where switched on; then mixed with the sound.
//!
//! Two things of Surge's that look like slips are kept, since its patches sound by them: its
//! delay line reads a sample nearer than asked (its kernel's centre falls on the seventh tap at a
//! whole sample), so a pre-delay of d samples is d - 1 and the least, six, is five; and the
//! kernel is the table Surge made for its oscillators at twice the rate, cut off at 0.455 of half
//! the rate it is read at, so once a pre-delay has been set the convolved sound loses what is
//! above about 11 kHz at 48 kHz.
//!
//! Where it differs from Surge: Surge brings the response to the rate with r8brain's resampler,
//! this with CalmSynth's windowed sinc (calmsynth_dsp::convolve), which may differ in its last
//! few samples and in what it keeps of the top octave; a response is cut at 30 seconds, as the
//! convolver cuts it; its decibels are worked out exactly rather than read from Surge's table.
//!
//! Tested below: an impulse through it is the response, scaled as Surge scales it; a pre-delay
//! delays it; reverse turns the tail back to front; the tilt tilts.

use std::sync::Arc;

use super::super::blocks::SurgeBiquad;
use super::super::common::Lag;
use super::super::db_to_linear;
use super::super::filter_unit::fast_tan;
use super::super::fx::{BLOCK, BlockLine, omega_of};
use super::super::tables::{FIR_M, FIR_N, sinc};
use crate::convolve::{Convolution, Impulse, resampled};

/// The delay line's length, Surge's.
pub const DELAY_LENGTH: usize = 1 << 19;
/// The cuts' Q.
const Q: f64 = 0.707;

/// How the response is shaped before it is used: Surge's Size (0.5 to 2), Start (0 to 0.9),
/// and Reverse From (0 to 0.5, or none where Surge's is switched off).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaping {
    pub size: f64,
    pub start: f64,
    pub reverse: Option<f64>,
}

/// Surge's normalize: the louder channel's energy brought to a half, by at most twice.
fn normalize(left: &mut [f32], right: &mut [f32]) {
    let energy = |s: &[f32]| s.iter().fold(0.0f32, |a, &f| a + f * f);
    let most = energy(left).max(energy(right));
    if most > 1e-3 {
        let scale = (1.0 / (2.0 * most)).sqrt().min(2.0);
        for f in left.iter_mut().chain(right.iter_mut()) {
            *f *= scale;
        }
    }
}

/// The response made ready at `rate` from `channels` recorded at `recorded` hertz, as Surge's
/// prep_ir makes it; nothing for an empty one.
pub fn prepare(channels: &[&[f32]], recorded: f64, rate: f64, shaping: Shaping) -> Option<Arc<Impulse>> {
    let first = channels.first().filter(|c| !c.is_empty())?;
    let size = shaping.size.clamp(0.5, 2.0);
    let to = rate * size;
    let left = resampled(first, recorded, to);
    let right = match channels.get(1) {
        Some(r) if !r.is_empty() => {
            let mut r = resampled(r, recorded, to);
            r.resize(left.len(), 0.0);
            r
        }
        _ => left.clone(),
    };
    let (mut left, mut right) = (left, right);
    let n = left.len();
    let start = shaping.start.clamp(0.0, 0.9);
    let cut = (n as f64 * start).floor() as usize;
    match shaping.reverse {
        Some(from) => {
            left.truncate(n - cut);
            right.truncate(n - cut);
            let d = (left.len() as f64 * from.clamp(0.0, 0.5)).floor() as usize;
            left[d..].reverse();
            right[d..].reverse();
        }
        None => {
            left.drain(..cut);
            right.drain(..cut);
        }
    }
    if left.is_empty() {
        return None;
    }
    normalize(&mut left, &mut right);
    Some(Arc::new(Impulse::new(&[&left, &right], rate, rate, false)))
}

/// sst-filters' CytomicTilt: a low shelf then a high shelf, Simper's SVF, sharing g and k.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Tilt {
    ic1_lo: [f32; 2],
    ic2_lo: [f32; 2],
    ic1_hi: [f32; 2],
    ic2_hi: [f32; 2],
    /// a1, a2, a3, m0Lo, m1Lo, m2Lo, m0Hi, m1Hi, m2Hi, and how each moves a sample.
    c: [f32; 9],
    d: [f32; 9],
    started: bool,
}

impl Tilt {
    fn coefficients(freq: f32, res: f32, sr_inv: f32, amp: f32) -> [f32; 9] {
        let conorm = (freq * sr_inv).clamp(0.0, 0.499);
        let res = res.clamp(0.0, 0.98);
        let g = fast_tan(std::f32::consts::PI * conorm);
        let k = 2.0 - 2.0 * res;
        let gk = g + k;
        let a1 = 1.0 / (1.0 + g * gk);
        let a2 = g * a1;
        let a3 = g * a2;
        let inv_a = 1.0 / amp;
        let m0_hi = amp * amp;
        [a1, a2, a3, 1.0, k * (inv_a - 1.0), inv_a * inv_a - 1.0, m0_hi, k * (1.0 - amp) * amp, 1.0 - m0_hi]
    }

    /// setCoeff, at once.
    fn set(&mut self, freq: f32, res: f32, sr_inv: f32, amp: f32) {
        self.c = Self::coefficients(freq, res, sr_inv, amp);
    }

    /// setCoeffForBlock: from where they are to the new ones over the block, the first time at
    /// once.
    fn set_for_block(&mut self, freq: f32, res: f32, sr_inv: f32, amp: f32) {
        let prior = self.c;
        let target = Self::coefficients(freq, res, sr_inv, amp);
        let prior = if self.started { prior } else { target };
        self.started = true;
        for i in 0..9 {
            self.d[i] = (target[i] - prior[i]) * (1.0 / BLOCK as f32);
            self.c[i] = prior[i];
        }
    }

    #[inline]
    fn step(&mut self, v: [f32; 2]) -> [f32; 2] {
        let [a1, a2, a3, m0l, m1l, m2l, m0h, m1h, m2h] = self.c;
        let mut out = [0.0; 2];
        for s in 0..2 {
            let v0 = v[s];
            let v3 = v0 - self.ic2_lo[s];
            let v1 = a1 * self.ic1_lo[s] + a2 * v3;
            let v2 = self.ic2_lo[s] + (a2 * self.ic1_lo[s] + a3 * v3);
            self.ic1_lo[s] = 2.0 * v1 - self.ic1_lo[s];
            self.ic2_lo[s] = 2.0 * v2 - self.ic2_lo[s];
            let lsv = m0l * v0 + (m1l * v1 + m2l * v2);
            let nv3 = lsv - self.ic2_hi[s];
            let nv1 = a1 * self.ic1_hi[s] + a2 * nv3;
            let nv2 = self.ic2_hi[s] + (a2 * self.ic1_hi[s] + a3 * nv3);
            self.ic1_hi[s] = 2.0 * nv1 - self.ic1_hi[s];
            self.ic2_hi[s] = 2.0 * nv2 - self.ic2_hi[s];
            out[s] = m0h * lsv + (m1h * nv1 + m2h * nv2);
        }
        for i in 0..9 {
            self.c[i] += self.d[i];
        }
        out
    }
}

/// sst-basic-blocks' SSESincDelayLine: a line read between samples by Surge's 12-tap sinc.
struct SincDelay {
    buffer: Box<[f32]>,
    wp: usize,
}

impl SincDelay {
    fn new() -> Self {
        Self { buffer: vec![0.0; DELAY_LENGTH + FIR_N].into_boxed_slice(), wp: 0 }
    }

    #[inline]
    fn write(&mut self, f: f32) {
        self.buffer[self.wp] = f;
        if self.wp < FIR_N {
            self.buffer[self.wp + DELAY_LENGTH] = f;
        }
        self.wp = (self.wp + 1) & (DELAY_LENGTH - 1);
    }

    #[inline]
    fn read(&self, delay: f32) -> f32 {
        let i_delay = delay as i32;
        let frac = delay - i_delay as f32;
        let offset = ((1.0 - frac) * FIR_M as f32) as usize * FIR_N * 2;
        let read = (self.wp as i32 - i_delay - (FIR_N >> 1) as i32) as usize & (DELAY_LENGTH - 1);
        let table = &sinc().table[offset..offset + FIR_N];
        let mut lanes = [0.0f32; 4];
        for group in 0..3 {
            for k in 0..4 {
                lanes[k] += self.buffer[read + 4 * group + k] * table[4 * group + k];
            }
        }
        (lanes[0] + lanes[2]) + (lanes[1] + lanes[3])
    }
}

/// Which of the filters after the convolver are switched on (Surge's tilt center, low cut, and
/// high cut, each deactivatable).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    pub tilt: bool,
    pub low_cut: bool,
    pub high_cut: bool,
}

/// The controls: the pre-delay in seconds, the tilt centre in hertz and slope in dB, the cuts in
/// hertz, the mix from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    pub delay: f32,
    pub tilt_center: f32,
    pub tilt_slope: f32,
    pub low_cut: f32,
    pub high_cut: f32,
    pub mix: f32,
}

impl Controls {
    fn finite(self) -> Self {
        let or = |x: f32, d: f32| if x.is_finite() { x } else { d };
        Self {
            delay: or(self.delay, 0.0).clamp(0.0, 1.0),
            tilt_center: or(self.tilt_center, 523.25),
            tilt_slope: or(self.tilt_slope, 0.0),
            low_cut: or(self.low_cut, 13.75).max(1.0),
            high_cut: or(self.high_cut, 25_087.707).max(1.0),
            mix: or(self.mix, 1.0),
        }
    }
}

/// What runs once there is a response.
struct Running {
    convolution: Convolution,
    delay: [SincDelay; 2],
    delay_time: Lag,
    latched: bool,
    delaying: bool,
    delay_now: f32,
    mix: BlockLine,
    low: SurgeBiquad,
    high: SurgeBiquad,
    tilt: Tilt,
}

/// Surge XT's convolution.
pub struct SurgeConvolution {
    running: Option<Box<Running>>,
    switches: Switches,
    rate: f64,
    at: usize,
    started: bool,
}

impl SurgeConvolution {
    /// With `impulse` made ready by [`prepare`], or none, which passes the sound as it is, as
    /// Surge's does with no response loaded.
    pub fn new(impulse: Option<Arc<Impulse>>, switches: Switches, rate: f64) -> Self {
        let running = impulse.map(|impulse| {
            Box::new(Running {
                convolution: Convolution::new(impulse),
                delay: [SincDelay::new(), SincDelay::new()],
                delay_time: Lag::new(0.001),
                latched: false,
                delaying: false,
                delay_now: 0.0,
                mix: BlockLine::default(),
                low: SurgeBiquad::default(),
                high: SurgeBiquad::default(),
                tilt: Tilt::default(),
            })
        });
        Self { running, switches, rate, at: 0, started: false }
    }

    /// The bytes [`new`](Self::new) allocates beyond the convolution's own state.
    pub fn memory(with_impulse: bool) -> usize {
        if with_impulse { size_of::<Running>() + 2 * (DELAY_LENGTH + FIR_N) * size_of::<f32>() } else { 0 }
    }

    /// Whether the next sample begins a block, where the controls are read.
    pub fn block_starts(&self) -> bool {
        self.at == 0
    }

    fn begin_block(&mut self, c: &Controls) {
        let rate = self.rate;
        let Some(r) = self.running.as_deref_mut() else { return };
        let sr_inv = (1.0 / rate) as f32;
        let tilt_amp = db_to_linear(c.tilt_slope * 0.5);
        if !self.started {
            // Surge's init: the cuts and tilt at once, the mix from nothing to where it is.
            self.started = true;
            r.low.high_pass(omega_of(f64::from(c.low_cut), rate), Q);
            r.high.low_pass(omega_of(f64::from(c.high_cut), rate), Q);
            r.low.instantize();
            r.high.instantize();
            r.tilt.set(c.tilt_center, 0.0, sr_inv, tilt_amp);
            r.mix.set_target(c.mix);
        }
        r.low.high_pass(omega_of(f64::from(c.low_cut), rate), Q);
        r.high.low_pass(omega_of(f64::from(c.high_cut), rate), Q);
        r.tilt.set_for_block(c.tilt_center, 0.0, sr_inv, tilt_amp);
        r.mix.set_target_smoothed(c.mix);
        let delay_samples = (rate as f32) * c.delay;
        if delay_samples > 0.0 {
            r.latched = true;
        }
        r.delay_time.set(delay_samples);
        r.delay_time.process();
        r.delaying = r.delay_time.v != 0.0 || r.latched;
        r.delay_now = r.delay_time.v.max((FIR_N / 2) as f32).min((DELAY_LENGTH - FIR_N - 1) as f32);
    }

    /// One sample of each side in, with the controls as they are; the sound out.
    pub fn next(&mut self, x: [f32; 2], controls: &Controls) -> [f32; 2] {
        if self.at == 0 {
            self.begin_block(&controls.finite());
        }
        let k = self.at;
        self.at = (self.at + 1) % BLOCK;
        let switches = self.switches;
        let Some(r) = self.running.as_deref_mut() else { return x };
        let x = [if x[0].is_finite() { x[0] } else { 0.0 }, if x[1].is_finite() { x[1] } else { 0.0 }];
        r.delay[0].write(x[0]);
        r.delay[1].write(x[1]);
        let d = if r.delaying {
            if k < BLOCK - 1 {
                r.delay_time.process();
            }
            [r.delay[0].read(r.delay_now), r.delay[1].read(r.delay_now)]
        } else {
            x
        };
        let mut wet = r.convolution.next(d);
        if switches.tilt {
            wet = r.tilt.step(wet);
        }
        if switches.low_cut {
            r.low.step();
            wet = [r.low.run(0, wet[0]), r.low.run(1, wet[1])];
        }
        if switches.high_cut {
            r.high.step();
            wet = [r.high.run(0, wet[0]), r.high.run(1, wet[1])];
        }
        if k == BLOCK - 1 {
            r.low.flush();
            r.high.flush();
        }
        [r.mix.fade(k, x[0], wet[0]), r.mix.fade(k, x[1], wet[1])]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn controls() -> Controls {
        Controls { delay: 0.0, tilt_center: 523.25, tilt_slope: 0.0, low_cut: 13.75, high_cut: 25_087.707, mix: 1.0 }
    }

    /// A decaying response of 2000 samples, its right half as loud as its left.
    fn response() -> (Vec<f32>, Vec<f32>) {
        let left: Vec<f32> =
            (0..2000).map(|n| (-(n as f32) / 300.0).exp() * if n % 2 == 0 { 1.0 } else { -0.5 }).collect();
        let right = left.iter().map(|x| x * 0.5).collect();
        (left, right)
    }

    fn impulse_through(shaping: Shaping, c: Controls, n: usize) -> Vec<[f32; 2]> {
        let (l, r) = response();
        let impulse = prepare(&[&l, &r], RATE, RATE, shaping);
        let mut conv = SurgeConvolution::new(impulse, Switches::default(), RATE);
        (0..n).map(|i| conv.next(if i == 0 { [1.0, 1.0] } else { [0.0, 0.0] }, &c)).collect()
    }

    const PLAIN: Shaping = Shaping { size: 1.0, start: 0.0, reverse: None };

    /// The response comes out as it is, scaled so that the left's energy is a half.
    #[test]
    fn an_impulse_is_the_response_normalized() {
        let out = impulse_through(PLAIN, controls(), 2100);
        let (l, r) = response();
        let energy: f32 = l.iter().map(|x| x * x).sum();
        let scale = (1.0 / (2.0 * energy)).sqrt();
        for n in 0..2000 {
            assert!((out[n][0] - l[n] * scale).abs() < 1e-5, "{n}: {} {}", out[n][0], l[n] * scale);
            assert!((out[n][1] - r[n] * scale).abs() < 1e-5, "{n}");
        }
        let got: f32 = out.iter().map(|y| y[0] * y[0]).sum();
        assert!((got - 0.5).abs() < 1e-3, "{got}");
    }

    /// A pre-delay of 10 ms, 480 samples, delays it by 479: Surge's sinc line, read at a whole
    /// number of samples, centres its kernel a sample nearer than it is asked.
    #[test]
    fn a_pre_delay_delays() {
        let c = Controls { delay: 0.01, ..controls() };
        let out = impulse_through(PLAIN, c, 3000);
        // The response's first tap is its loudest; the sinc rings a little either side of it.
        let loudest = (0..out.len()).max_by(|&a, &b| out[a][0].abs().total_cmp(&out[b][0].abs())).unwrap();
        assert_eq!(loudest, 479);
        assert!(out[..470].iter().all(|y| y[0].abs() < 1e-3));
    }

    /// Reverse from 0 turns the whole response back to front: its loudest at the end.
    #[test]
    fn reverse_turns_it_round() {
        let out = impulse_through(Shaping { reverse: Some(0.0), ..PLAIN }, controls(), 2100);
        let early: f32 = out[..200].iter().map(|y| y[0].abs()).sum();
        let late: f32 = out[1800..2000].iter().map(|y| y[0].abs()).sum();
        assert!(late > 10.0 * early, "{early} {late}");
    }

    /// A tilt slope of 12 dB about 500 Hz lifts the top by 12 dB and lowers the bottom by 12, each
    /// shelf's A being 10^(slope / 40) and its gain A^2.
    #[test]
    fn the_tilt_tilts() {
        let mut tilt = Tilt::default();
        tilt.set_for_block(500.0, 0.0, (1.0 / RATE) as f32, db_to_linear(12.0 * 0.5));
        let gain = |tilt: &mut Tilt, f: f64| {
            let mut t = *tilt;
            let mut peak = 0.0f32;
            for n in 0..48_000 {
                let x = (2.0 * std::f64::consts::PI * f * n as f64 / RATE).sin() as f32;
                let y = t.step([x, x])[0];
                if n > 24_000 {
                    peak = peak.max(y.abs());
                }
            }
            20.0 * peak.log10()
        };
        let low = gain(&mut tilt, 30.0);
        let high = gain(&mut tilt, 15_000.0);
        assert!((low + 12.0).abs() < 1.0, "{low}");
        assert!((high - 12.0).abs() < 1.0, "{high}");
    }
}

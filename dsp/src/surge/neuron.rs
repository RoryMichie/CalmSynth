//! Surge XT's Neuron, Jatin Chowdhury's (ChowDSP), ported from Surge's
//! src/common/dsp/effects/chowdsp/NeuronEffect.cpp with its shared SmoothedValue.h,
//! chowdsp_DelayLine, and Oversampling.h, and sst-basic-blocks' FXModControl.h, its LFO
//! (GPL-3.0-or-later; CREDITS.md, section 1): a distortion made of a gated recurrent unit, the
//! cell of a recurrent neural network, whose memory is a short delay, so that it rings as a comb.
//!
//! ```text
//! at four times the rate, each channel:
//!   f = sigmoid(Wf x + Uf y' + bf)
//!   y = f y' + (1 - f) tanh(Wh x + Uh f y')
//!   y' = the delay line's output, y delayed by d = rate 4 / (2 2 pi f) (1 + lfo / 2) samples
//! Wf = 20 squash, Wh = db_to_linear(drive held to 0 to 1), Uf = 5 stab, Uh = 0.9 asymmetry,
//! bf = 6 bias - 1; the right's comb is the separation's semitones above the left's.
//! after: a high pass, a makeup gain, the width (a multiplier of the side), and the gain
//! ```
//!
//! Many of its quirks are Surge's and kept so that it sounds as Surge's does:
//!
//! * The drive is held to 0 to 1 before it is taken as decibels, so that Surge's -24 to 24 dB
//!   control moves Wh only from 1 to 1.12 over its top 1 dB.
//! * Each of Wf, Wh, Uf, Uh, and bf glides linearly over 200 of its steps to a new value, and each
//!   is stepped by both channels, twice a sample at the higher rate; the delays glide over 200
//!   steps of one a sample.
//! * The DC blocker's frequency is given as 35 / rate where Surge's biquad takes radians, so it
//!   is at 35 / (2 pi) Hz, about 5.6 Hz.
//! * The LFO's value moves a 32nd of the way to its new value each step but is stepped 128 times
//!   a block, so it goes four times as far as it means to and falls back at the next block.
//! * Going up, each of the two halfbands (order 6, soft) halves the sound.
//! * The width begins at nothing and the gain at nothing, each moving a quarter of the way to its
//!   value a block, as Surge's lipols do from where its init leaves them.
//!
//! Surge works out its controls once a block of 32; so does this, at its own count of samples
//! from when it was made, so that it is the same whatever the host's blocks.
//!
//! Where it differs from Surge: Surge's LFO keeps four lanes, of which the Neuron hears one, and
//! draws its random values for each from one clock-seeded stream; here only the heard lane is
//! kept, and its noise and sample-and-hold draw from a fixed stream (common.rs's Random), so a
//! render is the same every time. Tempo sync of the LFO's rate is not ported. Surge's delay line
//! keeps a channel for each of two lines it does not use; they are not kept.
//!
//! Tested below: with the comb far above hearing and no LFO, a quiet sine comes out finite and
//! heard; each LFO shape stays within -1 to 1 where Surge's does; the delay line delays.

use std::f64::consts::PI;

use super::BLOCK;
use super::blocks::SurgeBiquad;
use super::common::Random;
use super::fx_tone::{HalfRate, LipolBlock, db_to_linear, high_pass};

/// The steps of the parameters' glides, Surge's numSteps.
const STEPS: i32 = 200;
/// The delay line's length, Surge's 1 << 18 plus one, its totalSize.
pub const DELAY_TOTAL: usize = (1 << 18) + 1;

/// chowdsp's SmoothedValue, linear: a value that walks to each new target in a fixed number of
/// steps.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Smoothed {
    current: f32,
    target: f32,
    countdown: i32,
    step: f32,
}

impl Smoothed {
    fn new(value: f32) -> Self {
        Self { current: value, target: value, countdown: 0, step: 0.0 }
    }

    fn set_target(&mut self, value: f32) {
        if value == self.target {
            return;
        }
        self.target = value;
        self.countdown = STEPS;
        self.step = (self.target - self.current) / STEPS as f32;
    }

    fn next(&mut self) -> f32 {
        if self.countdown <= 0 {
            return self.target;
        }
        self.countdown -= 1;
        if self.countdown > 0 {
            self.current += self.step;
        } else {
            self.current = self.target;
        }
        self.current
    }
}

/// sst-basic-blocks' plain lipol of a block of 32, with its first-run check.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LipolF {
    v: f32,
    new_v: f32,
    dv: f32,
    first: bool,
}

impl Default for LipolF {
    fn default() -> Self {
        Self { v: 0.0, new_v: 0.0, dv: 0.0, first: true }
    }
}

impl LipolF {
    fn new_value(&mut self, f: f32) {
        self.v = self.new_v;
        self.new_v = f;
        if self.first {
            self.v = f;
            self.first = false;
        }
        self.dv = (self.new_v - self.v) * (1.0 / BLOCK as f32);
    }

    fn process(&mut self) {
        self.v += self.dv;
    }
}

/// The LFO's shapes, Surge's `mod_waves`.
pub const LFO_SHAPES: usize = 7;

/// The table of the sine shape.
fn sine_table() -> &'static [f32; 8192] {
    static TABLE: std::sync::OnceLock<[f32; 8192]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(|i| libm::sin(2.0 * PI * i as f64 / 8192.0) as f32))
}

/// sst-basic-blocks' FXModControl, the one lane the Neuron hears: an LFO worked out at each
/// block's start and moved in a line across it.
#[derive(Clone, Debug)]
pub struct ModControl {
    phase: f32,
    held: f32,
    value: LipolF,
    depth: LipolF,
    random: Random,
}

impl ModControl {
    pub fn new() -> Self {
        Self {
            phase: 0.0,
            held: 0.0,
            value: LipolF::default(),
            depth: LipolF::default(),
            random: Random::new(0x4e65_7572),
        }
    }

    fn unif_pm1(&mut self) -> f32 {
        self.random.unit() * 2.0 - 1.0
    }

    /// `processStartOfBlock` with a width of 1, for lane 0: `rate` in cycles a block, or 0 for
    /// the LFO standing at `phase_offset`.
    pub fn start_of_block(&mut self, wave: usize, rate: f32, depth: f32, phase_offset: f32) {
        let this_rate = rate.max(0.0);
        let mut phase;
        let mut random_reset = false;
        if this_rate > 0.0 {
            self.phase = libm::fmod(f64::from(self.phase) + f64::from(this_rate), 1.0) as f32;
            phase = self.phase + phase_offset;
        } else {
            phase = phase_offset;
            if wave == 5 || wave == 6 {
                phase *= 16.0;
                if phase as i32 != self.phase as i32 {
                    random_reset = true;
                    self.phase = (phase as i32) as f32;
                }
            }
        }
        phase = libm::fmodf(phase, 1.0);
        let reset = (this_rate > 0.0 && phase - this_rate <= 0.0) || (this_rate == 0.0 && random_reset);
        let next = match wave {
            0 => {
                let ps = phase * 8192.0;
                let psi = (ps as i32).clamp(0, 8191) as usize;
                let psn = (psi + 1) & 8191;
                let psf = ps - psi as f32;
                let t = sine_table();
                t[psi] * (1.0 - psf) + psf * t[psn]
            }
            1 => 2.0 * (2.0 * phase - 1.0).abs() - 1.0,
            2 | 3 => {
                const CUT: f32 = 0.98;
                let saw = if phase > CUT {
                    2.0 * (1.0 - (phase - CUT) / (1.0 - CUT)) - 1.0
                } else {
                    (phase / CUT) * 2.0 - 1.0
                };
                if wave == 3 { -saw } else { saw }
            }
            4 => {
                const M: f32 = 1.0 / 0.01;
                if phase < 0.5 - 0.01 {
                    1.0
                } else if phase <= 0.5 {
                    -M * phase + M / 2.0
                } else if phase < 1.0 - 0.01 {
                    -1.0
                } else {
                    M * phase - M + 1.0
                }
            }
            6 => {
                if reset {
                    self.held = self.unif_pm1();
                }
                self.held
            }
            _ => {
                let rate = if rate == 0.0 { phase * 0.98 } else { this_rate };
                if reset {
                    self.held = self.unif_pm1();
                }
                let cv = self.value.v;
                let inc = (self.held - cv) * rate * 2.0;
                if rate >= 0.98 { self.held } else { (cv + inc).clamp(-1.0, 1.0) }
            }
        };
        self.value.new_value(next);
        self.depth.new_value(depth);
    }

    /// The LFO now, times its depth.
    pub fn value(&self) -> f32 {
        self.value.v * self.depth.v
    }

    /// One step along the block's line.
    pub fn process(&mut self) {
        self.value.process();
        self.depth.process();
    }
}

impl Default for ModControl {
    fn default() -> Self {
        Self::new()
    }
}

/// chowdsp's DelayLine with linear interpolation, one channel, its pointers moving backwards
/// through a buffer written twice over as chowdsp's are.
#[derive(Clone, Debug)]
struct DelayLine {
    buffer: Vec<f32>,
    write: usize,
    read: usize,
    delay_int: usize,
    frac: f32,
}

impl DelayLine {
    fn new() -> Self {
        Self { buffer: vec![0.0; 2 * DELAY_TOTAL + 4], write: 0, read: 0, delay_int: 0, frac: 0.0 }
    }

    /// A line of no storage, to stand in while one is moved.
    fn empty() -> Self {
        Self { buffer: Vec::new(), write: 0, read: 0, delay_int: 0, frac: 0.0 }
    }

    fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write = 0;
        self.read = 0;
    }

    fn back(p: usize) -> usize {
        let n = p + DELAY_TOTAL - 1;
        if n > DELAY_TOTAL { n - DELAY_TOTAL } else { n }
    }

    fn set_delay(&mut self, samples: f32) {
        let upper = (DELAY_TOTAL - 1) as f32;
        let d = if samples.is_finite() { samples.clamp(0.0, upper) } else { 0.0 };
        self.delay_int = libm::floorf(d) as usize;
        self.frac = d - self.delay_int as f32;
    }

    fn push(&mut self, x: f32) {
        self.buffer[self.write] = x;
        self.buffer[self.write + DELAY_TOTAL] = x;
        self.write = Self::back(self.write);
    }

    fn pop(&mut self) -> f32 {
        let i = (self.read + self.delay_int).min(self.buffer.len() - 2);
        let (a, b) = (self.buffer[i], self.buffer[i + 1]);
        self.read = Self::back(self.read);
        a + self.frac * (b - a)
    }
}

/// What the neuron is set to, read at each block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// Surge's drive in dB, held to 0 to 1 as Surge holds it.
    pub drive: f32,
    /// 0 to 1 each.
    pub squash: f32,
    pub stab: f32,
    pub asymmetry: f32,
    pub bias: f32,
    /// The comb's frequency in hertz, and the right's above it in semitones.
    pub comb: f32,
    pub separation: f32,
    /// The LFO's rate in hertz, used where it runs; its phase, 0 to 1, where it stands.
    pub lfo_rate: f32,
    pub lfo_phase: f32,
    /// 0 to 2.
    pub lfo_depth: f32,
    /// The width and gain in dB.
    pub width: f32,
    pub gain: f32,
}

/// Surge's Neuron.
#[derive(Clone, Debug)]
pub struct Neuron {
    rate: f64,
    lfo_wave: usize,
    lfo_runs: bool,
    wf: Smoothed,
    wh: Smoothed,
    uf: Smoothed,
    uh: Smoothed,
    bf: Smoothed,
    delay_smooth: [Smoothed; 2],
    delays: [DelayLine; 2],
    y1: [f32; 2],
    ups: [HalfRate; 2],
    downs: [HalfRate; 2],
    dc: SurgeBiquad,
    makeup: LipolBlock,
    width: LipolBlock,
    outgain: LipolBlock,
    lfo: ModControl,
    k: usize,
}

fn finite(x: f32, or: f32) -> f32 {
    if x.is_finite() { x } else { or }
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + libm::expf(-x))
}

impl Neuron {
    /// A neuron at `rate`, its LFO of shape `lfo_wave` (Surge's order: sine, triangle, saw, ramp,
    /// square, noise, sample and hold), running or standing at its phase.
    pub fn new(lfo_wave: usize, lfo_runs: bool, rate: f64) -> Self {
        Self::with_lines(lfo_wave, lfo_runs, rate, [DelayLine::new(), DelayLine::new()])
    }

    fn with_lines(lfo_wave: usize, lfo_runs: bool, rate: f64, delays: [DelayLine; 2]) -> Self {
        let mut dc = SurgeBiquad::default();
        let (a, b) = high_pass(35.0 / rate, 0.707);
        dc.set_coefficients(a, b);
        dc.instantize();
        let mut makeup = LipolBlock::default();
        makeup.set_target(1.0);
        let mut width = LipolBlock::default();
        width.instantize();
        let mut outgain = LipolBlock::default();
        outgain.set_target(0.0);
        Self {
            rate,
            lfo_wave: lfo_wave.min(LFO_SHAPES - 1),
            lfo_runs,
            wf: Smoothed::new(0.5),
            wh: Smoothed::new(0.5),
            uf: Smoothed::new(0.5),
            uh: Smoothed::new(0.5),
            bf: Smoothed::new(0.0),
            delay_smooth: [Smoothed::new(0.0); 2],
            delays,
            y1: [0.0; 2],
            ups: [HalfRate::new(3, false); 2],
            downs: [HalfRate::new(3, false); 2],
            dc,
            makeup,
            width,
            outgain,
            lfo: ModControl::new(),
            k: 0,
        }
    }

    /// Bytes of storage a neuron keeps beyond its own size: its two delay lines.
    pub fn storage() -> usize {
        2 * (2 * DELAY_TOTAL + 4) * size_of::<f32>()
    }

    /// Silence, as Surge's `init`, keeping the delay lines' storage.
    pub fn clear(&mut self) {
        let mut delays = std::mem::replace(&mut self.delays, [DelayLine::empty(), DelayLine::empty()]);
        for d in &mut delays {
            d.reset();
        }
        *self = Self::with_lines(self.lfo_wave, self.lfo_runs, self.rate, delays);
    }

    fn control(&mut self, c: &Controls) {
        let bias = finite(c.bias, 0.0).clamp(0.0, 1.0);
        let drive = finite(c.drive, 0.0).clamp(0.0, 1.0);
        self.wf.set_target(finite(c.squash, 0.5).clamp(0.0, 1.0) * 20.0);
        self.wh.set_target(db_to_linear(drive));
        self.uf.set_target(finite(c.stab, 0.5).clamp(0.0, 1.0) * 5.0);
        self.uh.set_target(finite(c.asymmetry, 1.0).clamp(0.0, 1.0) * 0.9);
        self.bf.set_target(bias * 6.0 - 1.0);
        let comb = finite(c.comb, 25_000.0).max(1e-3);
        let separation = libm::exp2f(finite(c.separation, 0.0) / 12.0);
        for (i, ratio) in [1.0f32, separation].into_iter().enumerate() {
            let angular = (2.0 * PI * f64::from(comb * ratio)) as f32;
            let seconds = 1.0 / angular;
            self.delay_smooth[i].set_target(seconds * 0.5 * self.rate as f32 * 4.0);
        }
        let depth = finite(c.lfo_depth, 0.0).clamp(0.0, 2.0);
        if self.lfo_runs {
            // Surge's envelope_rate_linear of minus the rate in octaves over 1 Hz: the cycles a
            // block of 32, read from its table of 1 / k at 16 entries an octave, where
            // k = (twice the rate) 2^((i - 256) / 16) / 64.
            let octaves = libm::log2f(finite(c.lfo_rate, 0.25).max(1e-9)).clamp(-8.0, 10.0);
            let x = -octaves * 16.0 + 256.0;
            let e = x as i32;
            let a = x - e as f32;
            let entry = |i: i32| {
                let i = i & 0x1ff;
                let k = (self.rate * 2.0) * libm::pow(2.0, (f64::from(i) - 256.0) / 16.0) / (2 * BLOCK) as f64;
                (1.0 / k) as f32
            };
            let rate = (1.0 - a) * entry(e) + a * entry(e + 1);
            self.lfo.start_of_block(self.lfo_wave, rate, depth, 0.0);
        } else {
            self.lfo.start_of_block(self.lfo_wave, 0.0, depth, finite(c.lfo_phase, 0.0).clamp(0.0, 1.0));
        }
        let makeup = (libm::expf(-0.11898 * drive) + 1.0) * (6.0 * libm::powf(bias, 7.5) + 0.9);
        self.makeup.set_target_smoothed(makeup);
        self.width.set_target_smoothed(db_to_linear(finite(c.width, 0.0)));
        self.outgain.set_target_smoothed(db_to_linear(finite(c.gain, 0.0)));
    }

    #[inline(always)]
    fn cell(&mut self, x: f32, y_prev: f32) -> f32 {
        let f = sigmoid(self.wf.next() * x + self.uf.next() * y_prev + self.bf.next());
        f * y_prev + (1.0 - f) * libm::tanhf(self.wh.next() * x + self.uh.next() * f * y_prev)
    }

    /// One sample, left and right; `c` is read at each block.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], c: &Controls) -> [f32; 2] {
        if self.k == 0 {
            self.control(c);
        }
        let k = self.k;
        let first = self.ups[0].up(x[0], x[1], true);
        let mut high = [[0.0f32; 4]; 2];
        for i in 0..2 {
            let second = self.ups[1].up(first[0][i], first[1][i], true);
            for j in 0..2 {
                high[0][2 * i + j] = second[0][j];
                high[1][2 * i + j] = second[1][j];
            }
        }
        for s in 0..4 {
            let l = self.cell(high[0][s], self.y1[0]);
            let r = self.cell(high[1][s], self.y1[1]);
            let lfo = 1.0 + 0.5 * self.lfo.value();
            for (i, y) in [l, r].into_iter().enumerate() {
                let d = self.delay_smooth[i].next() * lfo;
                self.delays[i].set_delay(d);
                self.delays[i].push(y);
            }
            for i in 0..2 {
                let y = self.delays[i].pop();
                self.y1[i] = if y.is_finite() { y } else { 0.0 };
            }
            high[0][s] = if l.is_finite() { l } else { 0.0 };
            high[1][s] = if r.is_finite() { r } else { 0.0 };
            self.lfo.process();
        }
        let mut mid = [[0.0f32; 2]; 2];
        for i in 0..2 {
            let (l, r) = self.downs[1].down([high[0][2 * i], high[0][2 * i + 1]], [high[1][2 * i], high[1][2 * i + 1]]);
            mid[0][i] = l;
            mid[1][i] = r;
        }
        let (l, r) = self.downs[0].down(mid[0], mid[1]);
        self.dc.step();
        let (l, r) = (self.dc.run(0, l), self.dc.run(1, r));
        let g = self.makeup.at(k);
        let (l, r) = (l * g, r * g);
        let m = 0.5 * (l + r);
        let s = 0.5 * (l - r) * self.width.at(k);
        let o = self.outgain.at(k);
        self.k += 1;
        if self.k == BLOCK {
            self.k = 0;
            self.dc.flush();
        }
        [(m + s) * o, (m - s) * o]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn controls() -> Controls {
        Controls {
            drive: 0.0,
            squash: 0.5,
            stab: 0.5,
            asymmetry: 1.0,
            bias: 0.0,
            comb: 25_087.7,
            separation: 0.5,
            lfo_rate: 0.25,
            lfo_phase: 0.0,
            lfo_depth: 0.0,
            width: 0.0,
            gain: 0.0,
        }
    }

    #[test]
    fn a_quiet_sine_comes_out_finite_and_heard() {
        let mut n = Neuron::new(0, true, 48_000.0);
        let c = controls();
        let mut peak = 0.0f32;
        for i in 0..48_000 {
            let x = 0.5 * (std::f64::consts::TAU * 220.0 * i as f64 / 48_000.0).sin() as f32;
            let y = n.next([x, x], &c);
            assert!(y[0].is_finite() && y[1].is_finite());
            if i > 24_000 {
                peak = peak.max(y[0].abs());
            }
        }
        assert!(peak > 0.01 && peak < 2.0, "{peak}");
    }

    #[test]
    fn every_lfo_shape_stays_within_one_at_full_depth() {
        for wave in 0..LFO_SHAPES {
            let mut lfo = ModControl::new();
            for _ in 0..2_000 {
                lfo.start_of_block(wave, 0.013, 1.0, 0.0);
                // A block's 32 steps, where the line reaches its target.
                for _ in 0..32 {
                    lfo.process();
                }
                assert!(lfo.value().abs() <= 1.0 + 1e-5, "{wave}: {}", lfo.value());
            }
        }
    }

    #[test]
    fn the_delay_line_delays() {
        let mut d = DelayLine::new();
        d.set_delay(10.5);
        let out: Vec<f32> = (0..40)
            .map(|i| {
                d.push(if i == 5 { 1.0 } else { 0.0 });
                d.pop()
            })
            .collect();
        assert_eq!(out[15], 0.5);
        assert_eq!(out[16], 0.5);
        assert_eq!(out.iter().sum::<f32>(), 1.0);
    }
}

//! Surge XT's Tape, Jatin Chowdhury's CHOW Tape Model as Surge keeps it, ported from Surge's
//! src/common/dsp/effects/chowdsp/TapeEffect.cpp and tape/ (HysteresisProcessor,
//! HysteresisProcessing, HysteresisOps, ToneControl, LossFilter, DegradeProcessor, DegradeNoise,
//! DegradeFilter, ChewProcessor, ChewDropout) with shared/Shelf.h and FIRFIlter.h
//! (GPL-3.0-or-later; CREDITS.md, section 1). Three sections, each of which can be switched off as
//! Surge's can, in turn:
//!
//! * Hysteresis. A first-order shelf (Abel and Berners) tilts the sound at 800 Hz by up to 18 dB,
//!   treble up and bass half as far down for a positive tone and the other way for a negative;
//!   then, at four times the rate, the Jiles-Atherton magnetisation of the tape is solved for
//!   each sample, the sound being the field H and the output the magnetisation M:
//!
//!   ```text
//!   dM/dt = H' (kap1 (M_an - M) / (nc delta k - alpha (M_an - M)) + c M_s/a L'(Q))
//!           / (1 - c alpha M_s/a L'(Q))
//!   Q = (H + alpha M) / a,  M_an = M_s L(Q),  L(x) = coth x - 1/x (Langevin)
//!   M_s = 0.5 + 1.5 (1 - saturation),  a = M_s / (0.01 + 6 drive),  c = sqrt(bias) - 0.01
//!   ```
//!
//!   by second- or fourth-order Runge-Kutta or by four or eight Newton-Raphson steps of the
//!   trapezoidal rule (the solver setting, Surge's deform menu), H' being the alpha-transform's
//!   derivative of H, (1.75 / T) (H - H_1) - 0.75 H'_1. The result is multiplied by a makeup
//!   (1 + 0.6 width) / (0.5 + 1.5 (1 - saturation)), brought down, and freed of DC by a high
//!   pass, then multiplied by 9 dB.
//! * Loss. The playback head's losses, as an FIR of 48 taps at 44.1 kHz (scaled with the rate)
//!   drawn from their frequency response at the speed in inches a second, and the spacing, gap,
//!   and tape thickness in microns:
//!
//!   ```text
//!   H(f) = exp(-k spacing) (1 - exp(-k thickness)) / (k thickness) sin(k gap / 2) / (k gap / 2)
//!   k = 2 pi max(f, 20) / speed
//!   ```
//!
//!   followed by the head bump, a peaking band at speed / (500 gap); new settings are crossfaded
//!   to over 1024 samples.
//! * Degrade. Chew: dropouts, stretches where the sound is raised to a power above 1 and darkened,
//!   coming and going at random; then noise at depth times amount, a one-pole low pass from 20 kHz
//!   down to 200 Hz as the amount rises, and a random gain, each scattered by the variance.
//!
//! Then the mix, which glides a quarter of the way to its setting each block of 32.
//!
//! Every setting is read once a block of 32, as Surge reads them, and each section glides as
//! chowdsp's smoothed values do (linear or multiplicative, over a fixed number of samples).
//!
//! Where it differs from Surge, and Surge's oddities kept:
//!
//! * Surge draws its randomness (noise, chew's timing, the degrade's scatter) from generators
//!   seeded by the system's random device, so no two runs of Surge are alike; here each comes from
//!   a stream of its own, seeded once, so that a render is the same every time.
//! * The SIMD form of the hysteresis is ported, the one Surge runs on x86: its tanh is a Pade
//!   approximant held within 5.7, and its fourth-order Runge-Kutta sums in its order.
//! * Kept: the hysteresis is solved with the host's sample period though it runs at four times
//!   the rate; its DC blocker's frequency is given as 35 / rate radians, about 5.6 Hz, not 35 Hz;
//!   the tone is tilted on the way in and not tilted back on the way out (Surge's processBlockOut
//!   is never called); the loss filter's taps are added to what they were before each redesign
//!   rather than replaced, the old taps carried in at one over the order; the speed is held to 30
//!   ips though Surge's control reaches 50; and the degrade's low pass and chew's at 22 kHz are
//!   always there when the degrade section is on, even at a depth of nothing.
//! * Kept too: chew's dropout power glides from 0 the first time a dropout is heard (its smoother
//!   only steps while the dropout runs), so with the degrade on, even at a depth of nothing, the
//!   first dropout, one to two seconds in, clicks at the low end; Surge's does the same, at a
//!   random moment.
//!
//! Tested below: the hysteresis saturates (its output grows more slowly than its input) and every
//! solver stays finite on a loud sine; the loss filter darkens more at lower speeds; and
//! testing/tests/surge_effects_chow.rs.

use std::f64::consts::PI;

use super::chowdsp::{Oversampling4, Smoothed};
use crate::surge::blocks::SurgeBiquad;
use crate::surge::common::Random;
use crate::surge::fx::{BLOCK, BlockLine, omega_of};

/// The hysteresis solvers, in Surge's menu order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Solver {
    Rk2,
    Rk4,
    Nr4,
    Nr8,
}

/// Which sections are on, and the solver: Surge's deactivations of Drive, Speed, and Depth, and
/// Drive's deform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sections {
    pub hysteresis: bool,
    pub loss: bool,
    pub degrade: bool,
    pub solver: Solver,
}

impl Default for Sections {
    fn default() -> Self {
        Self { hysteresis: true, loss: true, degrade: true, solver: Solver::Rk4 }
    }
}

/// Tape's controls at a block's start, in Surge's units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// 0 to 1.
    pub drive: f32,
    pub saturation: f32,
    pub bias: f32,
    /// -1 to 1.
    pub tone: f32,
    /// Inches a second, 1 to 30.
    pub speed: f32,
    /// Microns: 1 to 50, 0.1 to 20, 0.1 to 50.
    pub gap: f32,
    pub spacing: f32,
    pub thickness: f32,
    /// 0 to 1.
    pub depth: f32,
    pub amount: f32,
    pub variance: f32,
    pub mix: f32,
}

impl Default for Controls {
    /// Surge's defaults.
    fn default() -> Self {
        Self {
            drive: 0.85,
            saturation: 0.5,
            bias: 0.5,
            tone: 0.0,
            speed: 30.0,
            gap: 1.0,
            spacing: 0.1,
            thickness: 0.1,
            depth: 0.0,
            amount: 0.0,
            variance: 0.0,
            mix: 1.0,
        }
    }
}

fn held(x: f32, lo: f32, hi: f32) -> f32 {
    if x.is_finite() { x.clamp(lo, hi) } else { lo }
}

// ---------------------------------------------------------------------------------------------
// Hysteresis

const ALPHA: f64 = 1.6e-3;

/// HysteresisOps' HysteresisState: the model's parameters and what each evaluation leaves for
/// the derivative after it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct HState {
    m_s: f64,
    a: f64,
    k: f64,
    c: f64,
    nc: f64,
    m_s_oa: f64,
    m_s_oa_talpha: f64,
    m_s_oa_tc: f64,
    m_s_oa_tc_talpha: f64,
    m_s_oasq_tc_talpha: f64,
    m_s_oasq_tc_talphasq: f64,
    q: f64,
    m_diff: f64,
    l_prime: f64,
    kap1: f64,
    f1_denom: f64,
    coth: f64,
    near_zero: bool,
}

impl Default for HState {
    fn default() -> Self {
        let (m_s, c) = (1.0, 1.7e-1);
        let a = m_s / 4.0;
        Self {
            m_s,
            a,
            k: 0.47875,
            c,
            nc: 1.0 - c,
            m_s_oa: m_s / a,
            m_s_oa_talpha: ALPHA * m_s / a,
            m_s_oa_tc: c * m_s / a,
            m_s_oa_tc_talpha: ALPHA * c * m_s / a,
            m_s_oasq_tc_talpha: ALPHA * c * m_s / (a * a),
            m_s_oasq_tc_talphasq: ALPHA * ALPHA * c * m_s / (a * a),
            q: 0.0,
            m_diff: 0.0,
            l_prime: 0.0,
            kap1: 0.0,
            f1_denom: 0.0,
            coth: 0.0,
            near_zero: false,
        }
    }
}

/// HysteresisOps' tanhSIMD: a Pade approximant, held within 5.7.
#[inline]
fn tanh_simd(x: f64) -> f64 {
    let xc = x.clamp(-5.7, 5.7);
    let x2 = xc * xc;
    let numerator = xc * (2027025.0 + x2 * (270270.0 + x2 * (6930.0 + 36.0 * x2)));
    let denominator = 2027025.0 + x2 * (945945.0 + x2 * (51975.0 + x2 * (630.0 + x2)));
    numerator / denominator
}

#[inline]
fn signum(x: f64) -> f64 {
    (if 0.0 < x { 1.0 } else { 0.0 }) - (if x < 0.0 { 1.0 } else { 0.0 })
}

impl HState {
    #[inline]
    fn func(&mut self, m: f64, h: f64, h_d: f64) -> f64 {
        self.q = (h + m * ALPHA) * (1.0 / self.a);
        self.coth = 1.0 / tanh_simd(self.q);
        self.near_zero = self.q < 0.001 && self.q > -0.001;
        let langevin = if self.near_zero { self.q / 3.0 } else { self.coth - 1.0 / self.q };
        self.m_diff = langevin * self.m_s - m;
        let delta = (if h_d >= 0.0 { 1.0 } else { 0.0 }) - (if h_d < 0.0 { 1.0 } else { 0.0 });
        self.kap1 = if signum(delta) == signum(self.m_diff) { self.nc } else { 0.0 };
        self.l_prime = if self.near_zero { 1.0 / 3.0 } else { (1.0 / (self.q * self.q) - self.coth * self.coth) + 1.0 };
        self.f1_denom = self.nc * delta * self.k - ALPHA * self.m_diff;
        let f1 = self.kap1 * self.m_diff / self.f1_denom;
        let f2 = self.l_prime * self.m_s_oa_tc;
        let f3 = 1.0 - self.l_prime * self.m_s_oa_tc_talpha;
        h_d * (f1 + f2) / f3
    }

    /// The derivative of `func` by M, from what the last `func` left.
    #[inline]
    fn func_prime(&self, h_d: f64, dmdt: f64) -> f64 {
        let l_prime2 = if self.near_zero {
            self.q * (-2.0 / 15.0)
        } else {
            2.0 * (self.coth * (self.coth * self.coth - 1.0)) - 2.0 / (self.q * (self.q * self.q))
        };
        let m_diff2 = self.l_prime * self.m_s_oa_talpha - 1.0;
        let f1_p =
            self.kap1 * (m_diff2 / self.f1_denom + (self.m_diff * (ALPHA * m_diff2)) / (self.f1_denom * self.f1_denom));
        let f2_p = l_prime2 * self.m_s_oasq_tc_talpha;
        let f3_p = l_prime2 * (-self.m_s_oasq_tc_talphasq);
        let f3 = 1.0 - self.l_prime * self.m_s_oa_tc_talpha;
        (h_d * (f1_p + f2_p) - dmdt * f3_p) / f3
    }
}

/// HysteresisProcessing: one channel's model and its state.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Hysteresis {
    t: f64,
    t_alpha: f64,
    upper_lim: f64,
    m_n1: f64,
    h_n1: f64,
    h_d_n1: f64,
    hp: HState,
}

impl Hysteresis {
    fn new(rate: f64) -> Self {
        let t = 1.0 / rate;
        Self { t, t_alpha: t / 1.9, upper_lim: 20.0, m_n1: 0.0, h_n1: 0.0, h_d_n1: 0.0, hp: HState::default() }
    }

    fn cook(&mut self, drive: f32, width: f32, sat: f32) {
        let hp = &mut self.hp;
        hp.m_s = 0.5 + 1.5 * (1.0 - f64::from(sat));
        hp.a = hp.m_s / (0.01 + 6.0 * f64::from(drive));
        hp.c = (1.0 - f64::from(width)).sqrt() - 0.01;
        hp.k = 0.47875;
        self.upper_lim = 20.0;
        hp.nc = 1.0 - hp.c;
        hp.m_s_oa = hp.m_s / hp.a;
        hp.m_s_oa_talpha = ALPHA * hp.m_s_oa;
        hp.m_s_oa_tc = hp.c * hp.m_s_oa;
        hp.m_s_oa_tc_talpha = ALPHA * hp.m_s_oa_tc;
        hp.m_s_oasq_tc_talpha = hp.m_s_oa_tc_talpha / hp.a;
        hp.m_s_oasq_tc_talphasq = ALPHA * hp.m_s_oasq_tc_talpha;
    }

    #[inline]
    fn process(&mut self, solver: Solver, h: f64) -> f64 {
        let t = self.t;
        let mut h_d = (1.75 / t) * (h - self.h_n1) - 0.75 * self.h_d_n1;
        let (m_n1, h_n1, h_d_n1) = (self.m_n1, self.h_n1, self.h_d_n1);
        let hp = &mut self.hp;
        let mut m = match solver {
            Solver::Rk2 => {
                let k1 = hp.func(m_n1, h_n1, h_d_n1) * t;
                let k2 = hp.func(m_n1 + k1 * 0.5, (h + h_n1) * 0.5, (h_d + h_d_n1) * 0.5) * t;
                m_n1 + k2
            }
            Solver::Rk4 => {
                let h_half = (h + h_n1) * 0.5;
                let h_d_half = (h_d + h_d_n1) * 0.5;
                let k1 = hp.func(m_n1, h_n1, h_d_n1) * t;
                let k2 = hp.func(m_n1 + k1 * 0.5, h_half, h_d_half) * t;
                let k3 = hp.func(m_n1 + k2 * 0.5, h_half, h_d_half) * t;
                let k4 = hp.func(m_n1 + k3, h, h_d) * t;
                let (sixth, third) = (1.0 / 6.0, 1.0 / 3.0);
                m_n1 + (k1 * sixth + (k2 * third + (k3 * third + k4 * sixth)))
            }
            Solver::Nr4 | Solver::Nr8 => {
                let steps = if solver == Solver::Nr4 { 4 } else { 8 };
                let mut m = m_n1;
                let last = hp.func(m_n1, h_n1, h_d_n1);
                for _ in 0..steps {
                    let dmdt = hp.func(m, h, h_d);
                    let prime = hp.func_prime(h_d, dmdt);
                    let num = (m - m_n1) - self.t_alpha * (dmdt + last);
                    let den = 1.0 - self.t_alpha * prime;
                    m -= num / den;
                }
                m
            }
        };
        if m.is_nan() || m > self.upper_lim {
            m = 0.0;
            h_d = 0.0;
        }
        self.m_n1 = m;
        self.h_n1 = h;
        self.h_d_n1 = h_d;
        m
    }
}

/// HysteresisProcessor: both channels at four times the rate, their smoothed controls, and the
/// DC blocker.
#[derive(Clone, Copy, Debug)]
struct HysteresisProcessor {
    drive: Smoothed,
    width: Smoothed,
    sat: Smoothed,
    makeup: Smoothed,
    procs: [Hysteresis; 2],
    os: Oversampling4,
    dc_blocker: SurgeBiquad,
    smoothing: bool,
}

impl HysteresisProcessor {
    fn new(rate: f64) -> Self {
        let mut made = Self {
            drive: Smoothed::linear(0.0),
            width: Smoothed::linear(0.0),
            sat: Smoothed::linear(0.0),
            makeup: Smoothed::multiplicative(1.0),
            procs: [Hysteresis::new(rate); 2],
            os: Oversampling4::default(),
            dc_blocker: SurgeBiquad::default(),
            smoothing: false,
        };
        for s in [&mut made.drive, &mut made.width, &mut made.sat, &mut made.makeup] {
            s.reset(500);
        }
        made.dc_blocker.high_pass(35.0 / rate, 0.707);
        made.dc_blocker.instantize();
        made
    }

    /// The block's settings, and whether they glide this block.
    fn set_params(&mut self, drive: f32, sat: f32, bias: f32) {
        let width = 1.0 - bias;
        let makeup = (1.0 + 0.6 * width) / (0.5 + 1.5 * (1.0 - sat));
        self.drive.set_target(drive);
        self.sat.set_target(sat);
        self.width.set_target(width);
        self.makeup.set_target(makeup);
        self.smoothing = self.drive.is_smoothing() || self.width.is_smoothing() || self.sat.is_smoothing();
    }

    #[inline]
    fn process(&mut self, solver: Solver, l: f32, r: f32) -> (f32, f32) {
        let (mut ul, mut ur) = self.os.up(l, r);
        for i in 0..4 {
            if self.smoothing {
                let (d, s, w) = (self.drive.next(), self.sat.next(), self.width.next());
                for p in &mut self.procs {
                    p.cook(d, w, s);
                }
            }
            let makeup = f64::from(self.makeup.next());
            ul[i] = (self.procs[0].process(solver, f64::from(ul[i])) * makeup) as f32;
            ur[i] = (self.procs[1].process(solver, f64::from(ur[i])) * makeup) as f32;
        }
        let (dl, dr) = self.os.down(ul, ur);
        self.dc_blocker.step();
        (self.dc_blocker.run(0, dl), self.dc_blocker.run(1, dr))
    }
}

// ---------------------------------------------------------------------------------------------
// Tone

/// A first-order shelf, chowdsp's ShelfFilter.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shelf {
    b: [f32; 2],
    a1: f32,
    z1: f32,
}

impl Shelf {
    fn calc(&mut self, low: f32, high: f32, fc: f32, fs: f32) {
        if low == high {
            self.b = [low, 0.0];
            self.a1 = 0.0;
            return;
        }
        let rho = (high / low).sqrt();
        let k = (1.0 / (PI * f64::from(fc) / f64::from(fs)).tan()) as f32;
        let (bs, as_) = ([high / rho, low], [1.0 / rho, 1.0]);
        let a0 = as_[0] * k + as_[1];
        self.b = [(bs[0] * k + bs[1]) / a0, (-bs[0] * k + bs[1]) / a0];
        self.a1 = (-as_[0] * k + as_[1]) / a0;
    }

    #[inline]
    fn run(&mut self, x: f32) -> f32 {
        let y = self.z1 + x * self.b[0];
        self.z1 = x * self.b[1] - y * self.a1;
        y
    }
}

/// ToneStage: a shelf a side, its gains and frequency gliding over 50 ms.
#[derive(Clone, Copy, Debug)]
struct ToneStage {
    tone: [Shelf; 2],
    low: [Smoothed; 2],
    high: [Smoothed; 2],
    freq: [Smoothed; 2],
    fs: f32,
    /// Whether each side glides this block.
    smoothing: [bool; 2],
}

impl ToneStage {
    fn new(rate: f64) -> Self {
        let mut made = Self {
            tone: [Shelf::default(); 2],
            low: [Smoothed::multiplicative(1.0); 2],
            high: [Smoothed::multiplicative(1.0); 2],
            freq: [Smoothed::multiplicative(500.0); 2],
            fs: rate as f32,
            smoothing: [false; 2],
        };
        for ch in 0..2 {
            for s in [&mut made.low[ch], &mut made.high[ch], &mut made.freq[ch]] {
                s.reset_seconds(rate, 0.05);
            }
            let (l, h, f) = (made.low[ch].target(), made.high[ch].target(), made.freq[ch].target());
            made.tone[ch].calc(l, h, f, made.fs);
        }
        made
    }

    fn set(values: &mut [Smoothed; 2], value: f32) {
        if value == values[0].target() {
            return;
        }
        values[0].set_target(value);
        values[1].set_target(value);
    }

    /// The block's settings: Surge's processBlockIn.
    fn set_block(&mut self, bass: f32, treble: f32) {
        Self::set(&mut self.low, libm::powf(10.0, 18.0 * bass * 0.05));
        Self::set(&mut self.high, libm::powf(10.0, 18.0 * treble * 0.05));
        Self::set(&mut self.freq, 800.0);
        for ch in 0..2 {
            self.smoothing[ch] =
                self.low[ch].is_smoothing() || self.high[ch].is_smoothing() || self.freq[ch].is_smoothing();
        }
    }

    #[inline]
    fn run(&mut self, ch: usize, x: f32) -> f32 {
        if self.smoothing[ch] {
            let (l, h, f) = (self.low[ch].next(), self.high[ch].next(), self.freq[ch].next());
            self.tone[ch].calc(l, h, f, self.fs);
        }
        self.tone[ch].run(x)
    }
}

// ---------------------------------------------------------------------------------------------
// Loss

/// The longest loss filter: 48 taps at 44.1 kHz, scaled to rates up to 384 kHz and more.
const MOST_ORDER: usize = 512;
const FADE_LENGTH: i32 = 1024;

/// chowdsp's FIRFilter of two channels, its state written backwards and doubled so that each
/// output is one straight inner product.
#[derive(Clone, Copy, Debug)]
struct Fir {
    h: [f32; MOST_ORDER],
    z: [[f32; 2 * MOST_ORDER]; 2],
    z_ptr: usize,
}

impl Fir {
    const EMPTY: Self = Self { h: [0.0; MOST_ORDER], z: [[0.0; 2 * MOST_ORDER]; 2], z_ptr: 0 };

    #[inline]
    fn push(&mut self, order: usize, l: f32, r: f32) {
        let p = self.z_ptr;
        self.z[0][p] = l;
        self.z[0][p + order] = l;
        self.z[1][p] = r;
        self.z[1][p + order] = r;
    }

    #[inline]
    fn advance(&mut self, order: usize) {
        self.z_ptr = if self.z_ptr == 0 { order - 1 } else { self.z_ptr - 1 };
    }

    #[inline]
    fn process(&mut self, order: usize, l: f32, r: f32) -> (f32, f32) {
        self.push(order, l, r);
        let p = self.z_ptr;
        let mut out = [0.0f32; 2];
        for (ch, o) in out.iter_mut().enumerate() {
            let z = &self.z[ch][p..p + order];
            *o = z.iter().zip(&self.h[..order]).fold(0.0f32, |acc, (a, b)| acc + a * b);
        }
        self.advance(order);
        (out[0], out[1])
    }

    #[inline]
    fn bypassed(&mut self, order: usize, l: f32, r: f32) {
        self.push(order, l, r);
        self.advance(order);
    }
}

#[derive(Clone, Copy, Debug)]
struct LossFilter {
    filters: [Fir; 2],
    bump: SurgeBiquad,
    active: usize,
    fade_count: i32,
    /// This block's fade: the gain at its start and its step a sample.
    cur_gain: f32,
    increment: f32,
    fading: bool,
    /// Speed, spacing, gap, thickness, now and at the last design.
    cur: [f32; 4],
    prev: [f32; 4],
    fs: f32,
    order: usize,
    current: [f32; MOST_ORDER],
    hcoefs: [f32; MOST_ORDER],
}

impl LossFilter {
    fn new(rate: f64) -> Self {
        let fs = rate as f32;
        let order = ((48.0 * (fs / 44_100.0)) as usize).clamp(2, MOST_ORDER);
        let mut made = Self {
            filters: [Fir::EMPTY; 2],
            bump: SurgeBiquad::default(),
            active: 0,
            fade_count: 0,
            cur_gain: 1.0,
            increment: 0.0,
            fading: false,
            cur: [30.0, 0.1, 1.0, 0.1],
            prev: [30.0, 0.1, 1.0, 0.1],
            fs,
            order,
            current: [0.0; MOST_ORDER],
            hcoefs: [0.0; MOST_ORDER],
        };
        made.bump.peak_eq(omega_of(100.0, rate), 0.5, 0.0);
        made.bump.instantize();
        made.calc_coefs();
        let coefs = made.current;
        for f in &mut made.filters {
            f.h = coefs;
        }
        made
    }

    fn calc_coefs(&mut self) {
        let n = self.order;
        let [speed, spacing, gap, thick] = self.cur;
        let bin_width = self.fs / n as f32;
        for k in 0..n / 2 {
            let freq = k as f32 * bin_width;
            let wave_number = 2.0 * PI * f64::from(freq.max(20.0)) / f64::from(speed * 0.0254);
            let thick_k = wave_number * f64::from(thick * 1.0e-6);
            let gap_k = wave_number * f64::from(gap * 1.0e-6) / 2.0;
            let mut hk = (-wave_number * f64::from(spacing * 1.0e-6)).exp() as f32;
            hk = (f64::from(hk) * ((1.0 - (-thick_k).exp()) / thick_k)) as f32;
            hk = (f64::from(hk) * (gap_k.sin() / gap_k)) as f32;
            self.hcoefs[k] = hk;
            self.hcoefs[n - k - 1] = hk;
        }
        for i in 0..n / 2 {
            let idx = n / 2 + i;
            for k in 0..n {
                let term = f64::from(self.hcoefs[k])
                    * (2.0 * PI * f64::from(k as f32) * f64::from(i as f32) / f64::from(n as f32)).cos();
                self.current[idx] = (f64::from(self.current[idx]) + term) as f32;
            }
            self.current[idx] /= n as f32;
            self.current[n / 2 - i] = self.current[idx];
        }
        // The head bump.
        let gap_m = gap * 1.0e-6;
        let bump_freq = speed * 0.0254 / (gap_m * 500.0);
        let gain = (1.5 * (1000.0 - (bump_freq - 100.0).abs()) / 100.0).max(1.0);
        self.bump.peak_eq(omega_of(f64::from(bump_freq), f64::from(self.fs)), 0.5, 20.0 * f64::from(gain).log10());
    }

    /// The block's settings, and its fade.
    fn set_block(&mut self, settings: [f32; 4]) {
        self.cur = settings;
        if self.cur != self.prev && self.fade_count == 0 {
            self.calc_coefs();
            let other = 1 - self.active;
            self.filters[other].h = self.current;
            self.fade_count = FADE_LENGTH;
            self.prev = self.cur;
        }
        self.fading = self.fade_count > 0;
        if self.fading {
            let start = self.fade_count as f32 / FADE_LENGTH as f32;
            self.fade_count -= self.fade_count.min(BLOCK as i32);
            let end = self.fade_count as f32 / FADE_LENGTH as f32;
            self.increment = (end - start) / BLOCK as f32;
            self.cur_gain = start;
        }
    }

    #[inline]
    fn run(&mut self, l: f32, r: f32) -> (f32, f32) {
        let order = self.order;
        let other = 1 - self.active;
        let (mut yl, mut yr);
        if self.fading {
            (yl, yr) = self.filters[self.active].process(order, l, r);
            let (fl, fr) = self.filters[other].process(order, l, r);
            let fade = 1.0 - self.cur_gain;
            yl = yl * self.cur_gain + fl * fade;
            yr = yr * self.cur_gain + fr * fade;
            self.cur_gain += self.increment;
        } else {
            self.filters[other].bypassed(order, l, r);
            (yl, yr) = self.filters[self.active].process(order, l, r);
        }
        self.bump.step();
        (self.bump.run(0, yl), self.bump.run(1, yr))
    }

    /// At a block's end: the fade done, the other filter becomes the one heard.
    fn end_block(&mut self) {
        if self.fading && self.fade_count == 0 {
            self.active = 1 - self.active;
        }
        self.bump.flush();
    }
}

// ---------------------------------------------------------------------------------------------
// Degrade

/// chowdsp's DegradeFilter: a one-pole low pass whose frequency glides multiplicatively.
#[derive(Clone, Copy, Debug)]
struct DegradeFilter {
    freq: Smoothed,
    fs: f32,
    b: [f32; 2],
    a1: f32,
    z1: f32,
}

impl DegradeFilter {
    fn new(rate: f32, steps: i32) -> Self {
        let mut made = Self { freq: Smoothed::multiplicative(20_000.0), fs: rate, b: [1.0, 0.0], a1: 0.0, z1: 0.0 };
        made.freq.reset(200);
        if steps > 0 {
            made.freq.reset(steps);
        }
        made.freq.set_current_and_target(made.freq.target());
        made.calc(made.freq.current());
        made
    }

    fn calc(&mut self, fc: f32) {
        let wc = (2.0 * PI * f64::from(fc) / f64::from(self.fs)) as f32;
        let c = 1.0 / libm::tanf(wc / 2.0);
        let a0 = c + 1.0;
        self.b = [1.0 / a0, 1.0 / a0];
        self.a1 = (1.0 - c) / a0;
    }

    #[inline]
    fn run(&mut self, x: f32) -> f32 {
        if self.freq.is_smoothing() {
            let f = self.freq.next();
            self.calc(f);
        }
        let y = self.z1 + x * self.b[0];
        self.z1 = x * self.b[1] - y * self.a1;
        y
    }
}

/// chowdsp's DegradeNoise: uniform noise from -0.5 to 0.5 at a gain moved in a line over a block
/// when it changes.
#[derive(Clone, Copy, Debug)]
struct DegradeNoise {
    cur: f32,
    prev: f32,
    random: Random,
    /// Whether this block moves from `prev` to `cur`.
    moving: bool,
}

impl DegradeNoise {
    #[inline]
    fn run(&mut self, n: usize, x: f32) -> f32 {
        let u = self.random.unit() - 0.5;
        if self.moving {
            let t = n as f32 / BLOCK as f32;
            x + u * (self.cur * t + self.prev * (1.0 - t))
        } else {
            x + u * self.cur
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Degrade {
    noise: [DegradeNoise; 2],
    filter: [DegradeFilter; 2],
    gain: BlockLine,
    random: Random,
    fs: f32,
}

impl Degrade {
    fn new(rate: f32, seed: u64) -> Self {
        let noise = |s| DegradeNoise { cur: 0.0, prev: 0.0, random: Random::new(seed + s), moving: false };
        let mut gain = BlockLine::default();
        gain.set_target(1.0);
        Self {
            noise: [noise(1), noise(2)],
            filter: [DegradeFilter::new(rate, 20); 2],
            gain,
            random: Random::new(seed + 3),
            fs: rate,
        }
    }

    fn set_block(&mut self, depth: f32, amount: f32, variance: f32) {
        let freq = 200.0 * libm::powf(20_000.0 / 200.0, 1.0 - amount);
        for ch in 0..2 {
            self.noise[ch].cur = 0.5 * depth * amount;
            let u = self.random.unit() - 0.5;
            let f = (freq + variance * (freq / 0.6) * u).min(0.49 * self.fs);
            self.filter[ch].freq.set_target(f);
        }
        let u = self.random.unit() - 0.5;
        let gain_db = (variance * 36.0 * u).min(3.0);
        self.gain.set_target_smoothed(libm::powf(10.0, gain_db * 0.05));
        for noise in &mut self.noise {
            noise.moving = noise.cur != noise.prev;
        }
    }

    #[inline]
    fn run(&mut self, n: usize, l: f32, r: f32) -> (f32, f32) {
        let l = self.noise[0].run(n, l);
        let r = self.noise[1].run(n, r);
        let l = self.filter[0].run(l);
        let r = self.filter[1].run(r);
        let g = self.gain.at(n);
        (l * g, r * g)
    }

    fn end_block(&mut self) {
        for noise in &mut self.noise {
            if noise.moving {
                noise.prev = noise.cur;
            }
        }
    }
}

/// chowdsp's ChewProcessor and ChewDropout.
#[derive(Clone, Copy, Debug)]
struct Chew {
    freq: f32,
    depth: f32,
    var: f32,
    mix: f32,
    power: f32,
    mix_smooth: Smoothed,
    power_smooth: [Smoothed; 2],
    /// Whether the dropout is heard this block.
    dropping: bool,
    filter: [DegradeFilter; 2],
    random02: Random,
    random01: Random,
    samples_until_change: i32,
    crinkled: bool,
    counter: i32,
    rate: f32,
}

impl Chew {
    fn new(rate: f32, seed: u64) -> Self {
        let steps = (f64::from(rate) * 0.02) as i32;
        let mut mix_smooth = Smoothed::linear(0.0);
        mix_smooth.reset_seconds(f64::from(rate), 0.01);
        let mut power = Smoothed::linear(0.0);
        power.reset_seconds(f64::from(rate), 0.005);
        let mut made = Self {
            freq: 0.0,
            depth: 0.0,
            var: 0.0,
            mix: 0.0,
            power: 0.0,
            mix_smooth,
            power_smooth: [power; 2],
            dropping: false,
            filter: [DegradeFilter::new(rate, steps); 2],
            random02: Random::new(seed + 11),
            random01: Random::new(seed + 12),
            samples_until_change: 0,
            crinkled: false,
            counter: 0,
            rate,
        };
        made.samples_until_change = made.dry_time();
        made
    }

    fn u02(&mut self) -> f32 {
        2.0 * self.random02.unit()
    }

    fn dry_time(&mut self) -> i32 {
        let t_scale = libm::powf(self.freq, 0.1);
        let var_scale = libm::powf(self.u02(), self.var);
        let low = ((1.0 - f64::from(t_scale)) * f64::from(self.rate) * f64::from(var_scale)) as i32;
        let high = ((2.0 - 1.99 * f64::from(t_scale)) * f64::from(self.rate) * f64::from(var_scale)) as i32;
        low + (self.random01.unit() * (high - low) as f32) as i32
    }

    fn wet_time(&mut self) -> i32 {
        let t_scale = libm::powf(self.freq, 0.1);
        let start = 0.2 + 0.8 * self.depth;
        let end = start - (0.001 + 0.01 * self.depth);
        let var_scale = libm::pow(f64::from(self.u02()), f64::from(self.var));
        let low = ((1.0 - f64::from(t_scale)) * f64::from(self.rate) * var_scale) as i32;
        let high =
            (((1.0 - f64::from(t_scale)) + f64::from(start - end * t_scale)) * f64::from(self.rate) * var_scale) as i32;
        low + (self.random01.unit() * (high - low) as f32) as i32
    }

    fn set_block(&mut self, freq: f32, depth: f32, var: f32) {
        self.freq = freq;
        self.depth = depth;
        self.var = var;
        let high_freq = 22_000f32.min(0.49 * self.rate);
        let change = high_freq - 5000.0;
        let set = |filter: &mut [DegradeFilter; 2], f: f32| {
            filter[0].freq.set_target(f);
            filter[1].freq.set_target(f);
        };
        if self.freq == 0.0 {
            self.mix = 0.0;
            set(&mut self.filter, high_freq);
        } else if self.freq == 1.0 {
            self.mix = 1.0;
            self.power = 3.0 * self.depth;
            set(&mut self.filter, high_freq - change * self.depth);
        } else if self.counter >= self.samples_until_change {
            self.counter = 0;
            self.crinkled = !self.crinkled;
            if self.crinkled {
                self.mix = 1.0;
                self.power = (1.0 + self.u02()) * self.depth;
                set(&mut self.filter, high_freq - change * self.depth);
                self.samples_until_change = self.wet_time();
            } else {
                self.mix = 0.0;
                set(&mut self.filter, high_freq);
                self.samples_until_change = self.dry_time();
            }
        } else {
            self.power = (1.0 + self.u02()) * self.depth;
            if self.crinkled {
                set(&mut self.filter, high_freq - change * self.depth);
            }
        }
        self.mix_smooth.set_target(self.mix);
        for p in &mut self.power_smooth {
            p.set_target(1.0 + self.power);
        }
        self.dropping = !(self.mix_smooth.target() == 0.0 && !self.mix_smooth.is_smoothing());
    }

    #[inline]
    fn dropout(&mut self, ch: usize, x: f32) -> f32 {
        let sign = if x > 0.0 {
            1.0
        } else if x < 0.0 {
            -1.0
        } else {
            0.0
        };
        libm::powf(x.abs(), self.power_smooth[ch].next()) * sign
    }

    #[inline]
    fn run(&mut self, mut l: f32, mut r: f32) -> (f32, f32) {
        if self.dropping {
            let mix = self.mix_smooth.next();
            l = mix * self.dropout(0, l) + (1.0 - mix) * l;
            r = mix * self.dropout(1, r) + (1.0 - mix) * r;
        }
        (self.filter[0].run(l), self.filter[1].run(r))
    }

    fn end_block(&mut self) {
        self.counter += BLOCK as i32;
    }
}

// ---------------------------------------------------------------------------------------------

/// Surge XT's Tape.
#[derive(Clone, Copy, Debug)]
pub struct Tape {
    rate: f64,
    seed: u64,
    hysteresis: HysteresisProcessor,
    tone: ToneStage,
    loss: LossFilter,
    degrade: Degrade,
    chew: Chew,
    makeup: BlockLine,
    mix: BlockLine,
    count: usize,
    /// The sections on this block.
    on: Sections,
}

impl Tape {
    pub fn new(rate: f64, seed: u64) -> Self {
        let mut makeup = BlockLine::default();
        makeup.set_target(libm::powf(10.0, 9.0 / 20.0));
        makeup.instantize();
        let mut mix = BlockLine::default();
        mix.set_target(1.0);
        mix.instantize();
        Self {
            rate,
            seed,
            hysteresis: HysteresisProcessor::new(rate),
            tone: ToneStage::new(rate),
            loss: LossFilter::new(rate),
            degrade: Degrade::new(rate as f32, seed),
            chew: Chew::new(rate as f32, seed),
            makeup,
            mix,
            count: 0,
            on: Sections::default(),
        }
    }

    /// Begun again, as Surge's init.
    pub fn clear(&mut self) {
        *self = Self::new(self.rate, self.seed);
    }

    /// One sample of each side.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], c: &Controls, sections: Sections) -> [f32; 2] {
        let k = self.count;
        if k == 0 {
            self.on = sections;
            if sections.hysteresis {
                let (drive, sat, bias) =
                    (held(c.drive, 0.0, 1.0), held(c.saturation, 0.0, 1.0), held(c.bias, 0.0, 1.0));
                let tone = if c.tone.is_finite() { c.tone.clamp(-1.0, 1.0) } else { 0.0 };
                self.hysteresis.set_params(drive, sat, bias);
                let (bass, treble) = if tone > 0.0 {
                    (-0.5 * tone.abs(), tone.abs())
                } else if tone < 0.0 {
                    (tone.abs(), -0.5 * tone.abs())
                } else {
                    (0.0, 0.0)
                };
                self.tone.set_block(bass, treble);
            }
            if sections.loss {
                self.loss.set_block([
                    held(c.speed, 1.0, 30.0),
                    held(c.spacing, 0.1, 20.0),
                    held(c.gap, 1.0, 50.0),
                    held(c.thickness, 0.1, 50.0),
                ]);
            }
            if sections.degrade {
                let (depth, amount, variance) =
                    (held(c.depth, 0.0, 1.0), held(c.amount, 0.0, 1.0), held(c.variance, 0.0, 1.0));
                self.chew.set_block(0.9 - amount * 0.8, depth * 0.15, variance);
                self.degrade.set_block(depth, amount, variance);
            }
            self.mix.set_target_smoothed(held(c.mix, 0.0, 1.0));
        }
        let (mut l, mut r) = (x[0], x[1]);
        if self.on.hysteresis {
            l = self.tone.run(0, l);
            r = self.tone.run(1, r);
            (l, r) = self.hysteresis.process(self.on.solver, l, r);
            let m = self.makeup.at(k);
            l *= m;
            r *= m;
        }
        if self.on.loss {
            (l, r) = self.loss.run(l, r);
        }
        if self.on.degrade {
            (l, r) = self.chew.run(l, r);
            (l, r) = self.degrade.run(k, l, r);
        }
        let out = [self.mix.fade(k, x[0], l), self.mix.fade(k, x[1], r)];
        self.count = (k + 1) % BLOCK;
        if self.count == 0 {
            if self.on.hysteresis {
                self.hysteresis.dc_blocker.flush();
            }
            if self.on.loss {
                self.loss.end_block();
            }
            if self.on.degrade {
                self.chew.end_block();
                self.degrade.end_block();
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn peak(tape: &mut Tape, controls: &Controls, sections: Sections, amplitude: f32, hertz: f32) -> f32 {
        let mut most = 0.0f32;
        for n in 0..48_000 {
            let x = amplitude * (n as f32 * 2.0 * std::f32::consts::PI * hertz / RATE as f32).sin();
            let y = tape.next([x, x], controls, sections);
            assert!(y[0].is_finite() && y[1].is_finite());
            if n > 24_000 {
                most = most.max(y[0].abs());
            }
        }
        most
    }

    /// The hysteresis alone saturates: 160 times the input (8, which is 2 at the four times rate,
    /// a quarter as loud) is less than 80 times the output, with every solver, and all stay
    /// finite.
    #[test]
    fn the_hysteresis_saturates_with_every_solver() {
        for solver in [Solver::Rk2, Solver::Rk4, Solver::Nr4, Solver::Nr8] {
            let sections = Sections { hysteresis: true, loss: false, degrade: false, solver };
            let controls = Controls::default();
            let quiet = peak(&mut Tape::new(RATE, 1), &controls, sections, 0.05, 220.0);
            let loud = peak(&mut Tape::new(RATE, 1), &controls, sections, 8.0, 220.0);
            assert!(quiet > 1e-3, "{solver:?}: {quiet}");
            assert!(loud / quiet < 160.0 * 0.5, "{solver:?}: {quiet} -> {loud}");
        }
    }

    /// The loss filter darkens: a high sine is quieter at a slow speed with a wide gap than at
    /// full speed, while a low one is near enough the same.
    #[test]
    fn the_loss_filter_darkens_at_slow_speeds() {
        let sections = Sections { hysteresis: false, loss: true, degrade: false, solver: Solver::Rk4 };
        let fast = Controls { speed: 30.0, gap: 1.0, ..Controls::default() };
        let slow = Controls { speed: 3.0, gap: 20.0, spacing: 5.0, ..Controls::default() };
        let high_fast = peak(&mut Tape::new(RATE, 1), &fast, sections, 0.5, 8_000.0);
        let high_slow = peak(&mut Tape::new(RATE, 1), &slow, sections, 0.5, 8_000.0);
        assert!(high_slow < 0.1 * high_fast, "{high_fast} {high_slow}");
        let low_fast = peak(&mut Tape::new(RATE, 1), &fast, sections, 0.5, 100.0);
        assert!((low_fast - 0.5).abs() < 0.05, "{low_fast}");
    }

    /// The degrade at a depth adds noise to silence.
    #[test]
    fn the_degrade_adds_noise() {
        let sections = Sections { hysteresis: false, loss: false, degrade: true, solver: Solver::Rk4 };
        let controls = Controls { depth: 1.0, amount: 1.0, variance: 0.5, ..Controls::default() };
        let noise = peak(&mut Tape::new(RATE, 1), &controls, sections, 0.0, 100.0);
        assert!(noise > 0.01, "{noise}");
    }
}

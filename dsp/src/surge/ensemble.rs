//! Surge XT's Ensemble, ported from Surge's src/common/dsp/effects/BBDEnsembleEffect.cpp and the
//! pieces of Jatin Chowdhury's chowdsp it is built from, chowdsp/bbd_utils/BBDDelayLine,
//! BBDFilterBank, and BBDNonlin, with chowdsp/shared/wdf_sse.h and omega.h
//! (GPL-3.0-or-later; CREDITS.md, section 1).
//!
//! A string ensemble's chorus: each channel is read by two delays, three delays in all shared
//! across the two (left reads 1 and 2, right reads 2 and 3), each delay swept by two sine LFOs a
//! third of a cycle apart from the other delays':
//!
//! ```text
//! centre     = stages / (2 clock rate)  ms,  scale = 0.95 centre / 0.8
//! t_n        = scale 0.6 ms lfo1_n + scale 0.2 ms lfo2_n + centre
//! in         = soft(0.75 input + feedback state)               (Surge's soft waveshaper table)
//! taps       = the delays' outputs at t_1, t_2 (left), t_2, t_3 (right)
//! fb state   = 0.49 sqrt(feedback (0.2 for a BBD)) (tap a + tap b), through two 50 Hz high passes
//! wet        = bbd_saturation(tap a) + bbd_saturation(tap b)   (and -8 dB for a BBD)
//! wet        = reconstruction filter (two 2-pole low passes), widened, mixed
//! ```
//!
//! The delays are either a digital line read through Surge's sinc (after an anti-alias low pass)
//! or chowdsp's bucket-brigade model: a line of 128 to 4096 buckets clocked at
//! 2 stages / delay, its input and output filtered by banks of four complex one-pole filters whose
//! responses are evaluated at the clock's ticks between samples, and a saturation that is a wave
//! digital model of the BBD's output transistor (a diode, three capacitors by the alpha
//! transform at 0.4, a resistor, and the transistor's current as a lookup of
//! 2e-9 |0.1 Vg - 0.001 Vp|^0.33), mixed with the clean tap by the saturation control.
//!
//! Its controls are worked out once a block of 32 at its own count of samples, so that it is the
//! same whatever the host's blocks; the BBDs' filter frequency is set every fourth block, as
//! Surge's.

use super::fx_modulated::{self as fx, BLOCK, Biquad, Fader, Ramp};
use super::tables::{FIR_M, FIR_N, sinc};
use super::waveshapers::{Shape, lookup_waveshape};

/// The delay types: Surge's digital delay and its BBDs' stages.
pub const STAGES: [usize; 7] = [512, 128, 256, 512, 1024, 2048, 4096];
const DELAY1_MS: f32 = 0.6;
const DELAY2_MS: f32 = 0.2;
const SINC_LENGTH: usize = 8192;
const TABLE: usize = 8192;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct C {
    re: f32,
    im: f32,
}

impl C {
    const fn new(re: f32, im: f32) -> Self {
        Self { re, im }
    }
    fn mul(self, o: C) -> C {
        C::new(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
    fn scale(self, s: f32) -> C {
        C::new(self.re * s, self.im * s)
    }
    fn add(self, o: C) -> C {
        C::new(self.re + o.re, self.im + o.im)
    }
    fn exp(self) -> C {
        let m = libm::expf(self.re);
        C::new(m * libm::cosf(self.im), m * libm::sinf(self.im))
    }
    fn arg(self) -> f32 {
        libm::atan2f(self.im, self.re)
    }
    fn powf(self, t: f32) -> C {
        let r = libm::hypotf(self.re, self.im);
        if r == 0.0 {
            return C::default();
        }
        let (m, a) = (libm::powf(r, t), self.arg() * t);
        C::new(m * libm::cosf(a), m * libm::sinf(a))
    }
    fn div(self, o: C) -> C {
        let d = o.re * o.re + o.im * o.im;
        C::new((self.re * o.re + self.im * o.im) / d, (self.im * o.re - self.re * o.im) / d)
    }
}

const I_ROOT: [C; 4] = [
    C::new(-10329.2715, -329.848),
    C::new(-10329.2715, 329.848),
    C::new(366.990557, -1811.4318),
    C::new(366.990557, 1811.4318),
];
const I_POLE: [C; 4] =
    [C::new(-55482.0, -25082.0), C::new(-55482.0, 25082.0), C::new(-26292.0, -59437.0), C::new(-26292.0, 59437.0)];
const O_ROOT: [C; 4] =
    [C::new(-11256.0, -99566.0), C::new(-11256.0, 99566.0), C::new(-13802.0, -24606.0), C::new(-13802.0, 24606.0)];
const O_POLE: [C; 4] =
    [C::new(-51468.0, -21437.0), C::new(-51468.0, 21437.0), C::new(-26276.0, -59699.0), C::new(-26276.0, 59699.0)];

/// chowdsp's input or output filter bank: four complex one-poles.
#[derive(Clone, Copy, Debug)]
struct Bank {
    output: bool,
    ts: f32,
    poles: [C; 4],
    /// The input bank's roots, or the output bank's root / pole.
    g: [C; 4],
    pole_corr: [C; 4],
    angle: [f32; 4],
    /// The input bank's root_corr Ts, or the output bank's g pole_corr.
    coef: [C; 4],
    aplus: [C; 4],
    gcalc: [C; 4],
    x: [C; 4],
}

impl Bank {
    fn new(output: bool, ts: f32) -> Self {
        let g = if output { std::array::from_fn(|i| O_ROOT[i].div(O_POLE[i])) } else { I_ROOT };
        Self {
            output,
            ts,
            poles: if output { O_POLE } else { I_POLE },
            g,
            pole_corr: [C::default(); 4],
            angle: [0.0; 4],
            coef: [C::default(); 4],
            aplus: [C::default(); 4],
            gcalc: [C::new(1.0, 0.0); 4],
            x: [C::default(); 4],
        }
    }

    fn h0(&self) -> f32 {
        -self.g.iter().map(|c| c.re).sum::<f32>()
    }

    fn set_freq(&mut self, freq: f32) {
        let factor = freq / if self.output { 9500.0 } else { 9900.0 };
        for i in 0..4 {
            self.pole_corr[i] = self.poles[i].scale(factor * self.ts).exp();
            self.angle[i] = self.pole_corr[i].arg();
            self.coef[i] =
                if self.output { self.g[i].mul(self.pole_corr[i]) } else { self.g[i].scale(factor * self.ts) };
        }
    }

    fn set_time(&mut self, tn: f32) {
        let t = if self.output { 1.0 - tn } else { tn };
        for i in 0..4 {
            self.gcalc[i] = self.coef[i].mul(self.pole_corr[i].powf(t));
        }
    }

    fn set_delta(&mut self, delta: f32) {
        let sign = if self.output { -1.0 } else { 1.0 };
        for i in 0..4 {
            let a = self.angle[i] * delta * sign;
            self.aplus[i] = C::new(libm::cosf(a), libm::sinf(a));
        }
    }

    fn calc_g(&mut self) {
        for i in 0..4 {
            self.gcalc[i] = self.aplus[i].mul(self.gcalc[i]);
        }
    }
}

/// chowdsp's `BBDDelayLine`.
#[derive(Clone, Debug)]
struct Bbd {
    ts: f32,
    ts_bbd: f32,
    input: Bank,
    output: Bank,
    h0: f32,
    buffer: Vec<f32>,
    pointer: usize,
    old: f32,
    tn: f32,
    even: bool,
}

impl Bbd {
    fn new(stages: usize, rate: f64) -> Self {
        let ts = (1.0 / rate) as f32;
        let input = Bank::new(false, ts);
        let output = Bank::new(true, ts);
        let mut bbd = Self {
            ts,
            ts_bbd: ts,
            h0: output.h0(),
            input,
            output,
            buffer: vec![0.0; stages],
            pointer: 0,
            old: 0.0,
            tn: 0.0,
            even: true,
        };
        bbd.set_filter_freq(10_000.0);
        bbd.set_delay_time(0.005);
        bbd
    }

    fn set_filter_freq(&mut self, freq: f32) {
        self.input.set_freq(freq);
        self.input.set_time(self.tn);
        self.output.set_freq(freq);
        self.output.set_time(self.tn);
    }

    fn set_delay_time(&mut self, seconds: f32) {
        // Held above a microsecond, lest a depth past 1 turn the time below nothing.
        let clock = (2.0 * self.buffer.len() as f32) / if seconds > 1e-6 { seconds } else { 1e-6 };
        self.ts_bbd = 1.0 / clock;
        let double = 2.0 * self.ts_bbd;
        self.input.set_delta(double);
        self.output.set_delta(double);
    }

    fn process(&mut self, u: f32) -> f32 {
        let mut accum = [C::default(); 4];
        // A cap Surge has not, lest a time of nothing or less turn forever.
        let mut ticks = 0;
        while self.tn < self.ts && ticks < 1 << 16 {
            ticks += 1;
            if self.even {
                self.input.calc_g();
                let mut sum = 0.0f32;
                for i in 0..4 {
                    let (g, x) = (self.input.gcalc[i], self.input.x[i]);
                    sum += g.re * x.re - g.im * x.im;
                }
                self.buffer[self.pointer] = sum;
                self.pointer += 1;
                if self.pointer >= self.buffer.len() {
                    self.pointer = 0;
                }
            } else {
                let y = self.buffer[self.pointer];
                let delta = y - self.old;
                self.old = y;
                self.output.calc_g();
                for i in 0..4 {
                    accum[i] = accum[i].add(self.output.gcalc[i].scale(delta));
                }
            }
            self.even = !self.even;
            self.tn += self.ts_bbd;
        }
        self.tn -= self.ts;
        for i in 0..4 {
            self.input.x[i] = self.input.pole_corr[i].mul(self.input.x[i]).add(C::new(u, 0.0));
            self.output.x[i] = self.output.pole_corr[i].mul(self.output.x[i]).add(accum[i]);
        }
        let sum: f32 = accum.iter().map(|c| c.re).sum();
        self.h0 * self.old + sum
    }
}

/// chowdsp's wave digital model of the BBD's output stage, `BBDNonlin`, one lane.
#[derive(Clone, Copy, Debug)]
struct Nonlin {
    // The capacitors' a, b, z and their coefficients, and every port's b.
    cgk: Cap,
    cgp: Cap,
    cpk: Cap,
    // The adaptors' reflection coefficients.
    p1: [f32; 2],
    s1: [f32; 2],
    p2: [f32; 2],
    p3: [f32; 2],
    s2: [f32; 2],
    // Every node's reflected wave.
    b_is: f32,
    b_p1: f32,
    b_s1: f32,
    b_p2: f32,
    b_inv: f32,
    b_p3: f32,
    b_r: f32,
    b_s2: f32,
    r_is: f32,
    next_r_is: f32,
    log_val: f32,
    vp: f32,
    drive: f32,
}

#[derive(Clone, Copy, Debug)]
struct Cap {
    r: f32,
    b: f32,
    z: f32,
    b_coef: f32,
    a_coef: f32,
}

impl Cap {
    fn new(c: f32, fs: f32, alpha: f32) -> Self {
        Self {
            r: 1.0 / ((1.0 + alpha) * c * fs),
            b: 0.0,
            z: 0.0,
            b_coef: (1.0 - alpha) / 2.0,
            a_coef: (1.0 + alpha) / 2.0,
        }
    }
    fn reflected(&mut self) -> f32 {
        self.b = self.b_coef * self.b + self.a_coef * self.z;
        self.b
    }
    fn incident(&mut self, x: f32) {
        self.z = x;
    }
    fn voltage(&self) -> f32 {
        (self.z + self.b) * 0.5
    }
}

const IS_DIODE: f32 = 1.0e-10;
const VT: f32 = 0.025_85;

fn omega2(x: f32) -> f32 {
    let (x1, x2) = (-3.684_303_7f32, 1.972_967_4f32);
    let (a, b, c, d) = (9.451_797e-3f32, 1.126_446_4e-1f32, 4.451_353_9e-1f32, 5.836_596_7e-1f32);
    if x < x1 {
        0.0
    } else if x > x2 {
        x
    } else {
        d + x * (c + x * (b + x * a))
    }
}

fn nonlin_table() -> &'static [f32] {
    static TABLE: std::sync::OnceLock<Box<[f32]>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let n = 1usize << 16;
        let scale = n as f32 / 10.0;
        (0..n)
            .map(|i| {
                let x = i as f32 / scale - 5.0;
                (2.0e-9 * libm::pow(f64::from(x.abs()), f64::from(0.33f32))) as f32
            })
            .collect()
    })
}

fn current(x: f32) -> f32 {
    let table = nonlin_table();
    let scale = table.len() as f32 / 10.0;
    let idx = (((x + 5.0) * scale).max(0.0) as usize).min(table.len() - 1);
    let sgn = (0.0 < x) as i32 - (x < 0.0) as i32;
    sgn as f32 * table[idx]
}

impl Nonlin {
    fn new(rate: f64) -> Self {
        let fs = rate as f32;
        let alpha = 0.4;
        let (cgk, cgp, cpk) =
            (Cap::new(1.6e-12, fs, alpha), Cap::new(1.7e-12, fs, alpha), Cap::new(0.33e-12, fs, alpha));
        let r_is = 1.0e9f32;
        let r_vin = 1.0e-9f32;
        let r_gk = 2.7e3f32;
        let g = |r: f32| 1.0 / r;
        // P1 = Cpk || Is
        let g_p1 = g(cpk.r) + g(r_is);
        let p1 = [g(cpk.r) / g_p1, g(r_is) / g_p1];
        let r_p1 = 1.0 / g_p1;
        // S1 = Cgp + P1
        let r_s1 = cgp.r + r_p1;
        let s1 = [cgp.r / r_s1, r_p1 / r_s1];
        // P2 = Cgk || S1
        let g_p2 = g(cgk.r) + g(r_s1);
        let p2 = [g(cgk.r) / g_p2, g(r_s1) / g_p2];
        // P3 = -Vin || P2
        let g_p3 = g(r_vin) + g_p2;
        let p3 = [g(r_vin) / g_p3, g_p2 / g_p3];
        // S2 = Rgk + P3
        let r_s2 = r_gk + 1.0 / g_p3;
        let s2 = [r_gk / r_s2, (1.0 / g_p3) / r_s2];
        let next_r_is = r_s2 * IS_DIODE;
        Self {
            cgk,
            cgp,
            cpk,
            p1,
            s1,
            p2,
            p3,
            s2,
            b_is: 0.0,
            b_p1: 0.0,
            b_s1: 0.0,
            b_p2: 0.0,
            b_inv: 0.0,
            b_p3: 0.0,
            b_r: 0.0,
            b_s2: 0.0,
            r_is,
            next_r_is,
            log_val: libm::logf(next_r_is * (1.0 / VT)),
            vp: 0.0,
            drive: 0.5,
        }
    }

    fn process(&mut self, vg: f32) -> f32 {
        let is = current(0.1 * vg - 0.001 * self.vp);
        // S2's reflected wave, from the leaves up.
        self.b_is = 2.0 * (self.r_is * is);
        self.b_p1 = self.p1[0] * self.cpk.reflected() + self.p1[1] * self.b_is;
        self.b_s1 = -(self.cgp.reflected() + self.b_p1);
        self.b_p2 = self.p2[0] * self.cgk.reflected() + self.p2[1] * self.b_s1;
        self.b_inv = -vg;
        self.b_p3 = self.p3[0] * self.b_inv + self.p3[1] * self.b_p2;
        self.b_r = 0.0;
        self.b_s2 = -(self.b_r + self.b_p3);
        // The diode.
        let a = self.b_s2;
        let mut b = self.log_val + (a + self.next_r_is) * (1.0 / VT);
        b = omega2(b);
        let b_d = a + (2.0 * self.next_r_is - 2.0 * (VT * b));
        // And down again.
        let x = b_d;
        let sum = x + (self.b_r + self.b_p3);
        let a_p3 = self.b_p3 - self.s2[1] * sum;
        // P3: port 1 the inverter, port 2 P2.
        let diff = self.b_p2 - self.b_inv;
        let a_p2 = a_p3 + diff * -self.p3[0];
        // P2: port 1 Cgk, port 2 S1.
        let diff = self.b_s1 - self.cgk.b;
        self.cgk.incident(a_p2 + diff * self.p2[1]);
        let a_s1 = a_p2 + diff * -self.p2[0];
        // S1: port 1 Cgp, port 2 P1.
        let sum = a_s1 + (self.cgp.b + self.b_p1);
        self.cgp.incident(self.cgp.b - self.s1[0] * sum);
        let a_p1 = self.b_p1 - self.s1[1] * sum;
        // P1: port 1 Cpk, port 2 Is.
        let diff = self.b_is - self.cpk.b;
        self.cpk.incident(a_p1 + diff * self.p1[1]);
        self.vp = self.cpk.voltage();
        self.vp * self.drive + vg * (1.0 - self.drive)
    }
}

/// sst-basic-blocks' FXModControl, a sine as Surge's ensemble runs it: lane 0 of `rnd_single`.
#[derive(Clone, Copy, Debug)]
struct ModSine {
    phase: f32,
    value: Ramp,
    depth: Ramp,
}

fn sine_table() -> &'static [f32; TABLE] {
    static SINE: std::sync::OnceLock<Box<[f32; TABLE]>> = std::sync::OnceLock::new();
    SINE.get_or_init(|| {
        let mut table = Box::new([0.0f32; TABLE]);
        for (i, x) in table.iter_mut().enumerate() {
            *x = libm::sin(std::f64::consts::TAU * i as f64 / TABLE as f64) as f32;
        }
        table
    })
}

impl ModSine {
    fn new() -> Self {
        Self { phase: 0.0, value: Ramp::default(), depth: Ramp::default() }
    }

    fn start_block(&mut self, rate: f32, depth: f32, offset: f32) {
        let rate = rate.max(0.0);
        let first = if rate > 0.0 {
            self.phase = (self.phase + rate) % 1.0;
            self.phase + offset
        } else {
            offset
        };
        let p = first % 1.0;
        let ps = p * TABLE as f32;
        let psi = ps as i32;
        let psf = ps - psi as f32;
        let table = sine_table();
        let v = table[psi as usize & (TABLE - 1)] * (1.0 - psf) + psf * table[(psi + 1) as usize & (TABLE - 1)];
        self.value.new_value(v);
        self.depth.new_value(depth);
    }

    fn value(&self) -> f32 {
        self.value.v * self.depth.v
    }

    fn process(&mut self) {
        self.value.process();
        self.depth.process();
    }
}

/// The ensemble's controls, in natural units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// The anti-alias filter, in hertz as Surge shows it.
    pub input_filter: f32,
    /// The two LFOs' rates in hertz and depths from 0 to 1.
    pub rate1: f32,
    pub depth1: f32,
    pub rate2: f32,
    pub depth2: f32,
    /// The BBD's clock in kHz, from 1.5 to 100.
    pub clock: f32,
    /// From 0 to 1.
    pub saturation: f32,
    pub feedback: f32,
    /// From -1 to 1, the side's gain.
    pub width: f32,
    pub mix: f32,
    /// The reconstruction filter in hertz; past half the rate, none.
    pub output_filter: f32,
}

impl Default for Controls {
    /// Surge's defaults: both filters at 6 kHz, the LFOs at 0.18 Hz fully and 5.52 Hz at 0.6, a
    /// 40 kHz clock, no saturation or feedback, full width, all wet.
    fn default() -> Self {
        Self {
            input_filter: 6000.0,
            rate1: 0.18,
            depth1: 1.0,
            rate2: 5.52,
            depth2: 0.6,
            clock: 40.0,
            saturation: 0.0,
            feedback: 0.0,
            width: 1.0,
            mix: 1.0,
            output_filter: 6000.0,
        }
    }
}

/// Surge's Ensemble.
pub struct Ensemble {
    kind: usize,
    lfos: [[ModSine; 3]; 2],
    bbds: Vec<Bbd>,
    sinc_lines: [Vec<f32>; 2],
    sinc_wp: usize,
    nonlin: [Nonlin; 4],
    dc: [Biquad; 2],
    reconstruct: [Biquad; 2],
    sinc_input: Biquad,
    width: Fader,
    mix: Fader,
    fb_state: [f32; 2],
    block_counter: usize,
    output_on: bool,
    /// The block's delays in seconds (BBD) or samples (sinc), and its feedback gain.
    del: [f32; 3],
    fb_gain: f32,
    started: bool,
    rate: f64,
    k: usize,
}

impl Ensemble {
    /// Samples of storage an ensemble of `kind` takes.
    pub fn storage(kind: usize) -> usize {
        if kind == 0 { 2 * SINC_LENGTH } else { 4 * STAGES[kind.min(6)] }
    }

    /// Bytes an ensemble of `kind` allocates beyond itself.
    pub fn heap_bytes(kind: usize) -> usize {
        Self::storage(kind) * size_of::<f32>() + if kind == 0 { 0 } else { 4 * size_of::<Bbd>() }
    }

    /// An ensemble of `kind`: 0 the digital delay, 1 to 6 BBDs of 128 to 4096 stages.
    pub fn new(rate: f64, kind: usize) -> Self {
        let _ = (sinc(), sine_table(), nonlin_table());
        let kind = kind.min(6);
        let bbds = if kind == 0 { Vec::new() } else { (0..4).map(|_| Bbd::new(STAGES[kind], rate)).collect() };
        let sinc_lines =
            if kind == 0 { [vec![0.0; SINC_LENGTH], vec![0.0; SINC_LENGTH]] } else { [Vec::new(), Vec::new()] };
        let q = [1.0 / 0.7654, 1.0 / 1.8478];
        let mut dc = [Biquad::default(); 2];
        for i in 0..2 {
            dc[i].high_pass(fx::omega(50.0, rate), q[i]);
        }
        Self {
            kind,
            lfos: [[ModSine::new(); 3]; 2],
            bbds,
            sinc_lines,
            sinc_wp: 0,
            nonlin: [Nonlin::new(rate); 4],
            dc,
            reconstruct: [Biquad::default(); 2],
            sinc_input: Biquad::default(),
            width: Fader::default(),
            mix: Fader::default(),
            fb_state: [0.0; 2],
            block_counter: 0,
            output_on: true,
            del: [0.0; 3],
            fb_gain: 0.0,
            started: false,
            rate,
            k: 0,
        }
    }

    /// Silence, as when it was made.
    pub fn clear(&mut self) {
        *self = Self::new(self.rate, self.kind);
    }

    /// Surge's `calculateFilterParamFrequency`: 2 pi 400 2^(note / 12) Hz, times
    /// (clock / 100)^0.75, held to 25 kHz.
    fn filter_frequency(c: &Controls) -> f32 {
        let note = 12.0 * libm::log2f(fx::finite(c.input_filter, 6000.0).max(1e-3) / 440.0);
        let clock = fx::finite(c.clock, 40.0).max(0.01);
        let freq = std::f32::consts::TAU * 400.0 * libm::exp2f(note / 12.0);
        (freq * libm::powf(clock * 0.01, 0.75)).min(25_000.0)
    }

    fn control(&mut self, c: &Controls) {
        let f = fx::finite;
        let output = f(c.output_filter, 6000.0);
        self.output_on = fx::omega(output, self.rate) <= std::f64::consts::PI;
        for r in &mut self.reconstruct {
            r.low_pass(fx::omega(output.clamp(0.0, 1e9), self.rate), 0.7071);
            r.instantize();
        }
        for d in &mut self.dc {
            d.instantize();
        }
        self.sinc_input.low_pass(fx::omega(20_000.0, self.rate), 0.7071);
        self.sinc_input.instantize();

        let rate_of = |hz: f32| {
            let x = libm::log2f(f(hz, 1.0).max(1e-6)).clamp(-7.643_86, 5.322);
            fx::envelope_rate_linear(-x, self.rate)
        };
        let (rate1, rate2) = (rate_of(c.rate1), rate_of(c.rate2));
        let mut roff = 0.0f32;
        for i in 0..3 {
            self.lfos[0][i].start_block(rate1, f(c.depth1, 1.0), roff);
            self.lfos[1][i].start_block(rate2, f(c.depth2, 0.6), roff);
            roff += 1.0 / 3.0;
        }
        let clock = f(c.clock, 40.0).max(1.0);
        let centre = STAGES[self.kind] as f32 / (2.0 * clock);
        let scale = 0.95 * centre / (DELAY1_MS + DELAY2_MS);
        let saturation = f(c.saturation, 0.0);
        for n in &mut self.nonlin {
            n.drive = saturation;
        }
        let bbd = self.kind != 0;
        let feedback = f(c.feedback, 0.0).max(0.0) * if bbd { 0.2 } else { 1.0 };
        self.fb_gain = 0.49 * libm::powf(feedback, 0.5);
        if bbd {
            if self.block_counter == 3 {
                let cutoff = Self::filter_frequency(c);
                for b in &mut self.bbds {
                    b.set_filter_freq(cutoff);
                }
                self.block_counter = 0;
            } else {
                self.block_counter += 1;
            }
            self.del = [scale * DELAY1_MS * 0.001, scale * DELAY2_MS * 0.001, centre * 0.001];
        } else {
            let cutoff = Self::filter_frequency(c);
            self.sinc_input.low_pass(std::f64::consts::TAU * f64::from(cutoff) / self.rate, 0.7071);
            let sr = self.rate as f32;
            self.del = [scale * DELAY1_MS * 0.001 * sr, scale * DELAY2_MS * 0.001 * sr, centre * 0.001 * sr];
        }
        let width = f(c.width, 1.0).clamp(-1.0, 1.0);
        let mix = f(c.mix, 1.0).clamp(-1.0, 1.0);
        if self.started {
            self.width.set_target_smoothed(width);
            self.mix.set_target_smoothed(mix);
        } else {
            self.started = true;
            self.width.set_instant(width);
            self.mix.set_instant(mix);
        }
    }

    fn sinc_read(&self, side: usize, delay: f32) -> f32 {
        let line = &self.sinc_lines[side];
        let whole = if delay.is_finite() { delay as i64 } else { 0 };
        let frac = delay - whole as f32;
        let place = (((1.0 - frac) * FIR_M as f32) as i64).clamp(0, FIR_M as i64) as usize;
        let taps = &sinc().table[place * FIR_N * 2..place * FIR_N * 2 + FIR_N];
        let start = (self.sinc_wp as i64 - whole - (FIR_N >> 1) as i64) as usize;
        let mut sum = [0.0f32; 4];
        for i in 0..FIR_N {
            sum[i & 3] += line[start.wrapping_add(i) & (SINC_LENGTH - 1)] * taps[i];
        }
        (sum[0] + sum[2]) + (sum[1] + sum[3])
    }

    /// One sample of the ensemble, dry and wet mixed, of one sample of sound; the controls are
    /// read at each control step.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], controls: &Controls) -> [f32; 2] {
        if self.k == 0 {
            self.control(controls);
        }
        let k = self.k;
        let mut input = x;
        if self.kind == 0 {
            input = self.sinc_input.process(input);
        }
        let soft = |v: f32| lookup_waveshape(Shape::Soft, f64::from(v)) as f32;
        let l = soft(input[0] * 0.75 + self.fb_state[0]);
        let r = soft(input[1] * 0.75 + self.fb_state[1]);
        let t: [f32; 3] = std::array::from_fn(|i| {
            self.del[0] * self.lfos[0][i].value() + self.del[1] * self.lfos[1][i].value() + self.del[2]
        });
        let outs = if self.kind == 0 {
            for (side, v) in [l, r].into_iter().enumerate() {
                self.sinc_lines[side][self.sinc_wp] = v;
            }
            self.sinc_wp = (self.sinc_wp + 1) & (SINC_LENGTH - 1);
            [self.sinc_read(0, t[0]), self.sinc_read(0, t[1]), self.sinc_read(1, t[1]), self.sinc_read(1, t[2])]
        } else {
            for (bbd, time) in self.bbds.iter_mut().zip([t[0], t[1], t[1], t[2]]) {
                bbd.set_delay_time(time);
            }
            [self.bbds[0].process(l), self.bbds[1].process(l), self.bbds[2].process(r), self.bbds[3].process(r)]
        };
        let mut fb = [self.fb_gain * (outs[0] + outs[1]), self.fb_gain * (outs[2] + outs[3])];
        for d in &mut self.dc {
            fb = d.process_nolag(fb);
        }
        self.fb_state = fb;
        let shaped: [f32; 4] = std::array::from_fn(|i| self.nonlin[i].process(outs[i]));
        let mut wet = [shaped[0] + shaped[1], shaped[2] + shaped[3]];
        for row in &mut self.lfos {
            for lfo in row {
                lfo.process();
            }
        }
        if self.kind != 0 {
            let gain = super::db_to_linear(-8.0);
            wet = [wet[0] * gain, wet[1] * gain];
        }
        if self.output_on {
            for r in &mut self.reconstruct {
                wet = r.process(wet);
            }
        }
        let wet = fx::widen(wet, self.width.at(k));
        let mix = self.mix.at(k);
        let out = [x[0] * (1.0 - mix) + wet[0] * mix, x[1] * (1.0 - mix) + wet[1] * mix];
        self.k += 1;
        if self.k == BLOCK {
            self.k = 0;
            if self.kind == 0 {
                self.sinc_input.flush();
            }
            if self.output_on {
                for r in &mut self.reconstruct {
                    r.flush();
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// With the LFOs still, a BBD delays a low sine by about its centre's time and passes it at
    /// about its level: its output correlates best with the input that long ago.
    #[test]
    fn a_still_bbd_delays_by_its_centre() {
        let mut bbd = Bbd::new(256, RATE);
        bbd.set_filter_freq(10_000.0);
        bbd.set_delay_time(0.0032);
        let input: Vec<f32> = (0..24_000).map(|n| libm::sinf(n as f32 * 0.02)).collect();
        let out: Vec<f32> = input.iter().map(|&u| bbd.process(u)).collect();
        let best = (0..400)
            .max_by(|&a, &b| {
                let c = |lag: usize| -> f32 { (12_000..20_000).map(|n| out[n] * input[n - lag]).sum() };
                c(a).total_cmp(&c(b))
            })
            .unwrap();
        assert!((best as i32 - 154).abs() <= 10, "{best}");
        let level = (out[12_000..].iter().map(|x| x * x).sum::<f32>() / 12_000.0).sqrt();
        assert!(level > 0.35 && level < 1.5, "{level}");
    }

    /// At a drive of 0 the saturation passes the tap; at 1 it is the stage's own voltage, finite.
    #[test]
    fn the_saturation_passes_at_no_drive() {
        let mut n = Nonlin::new(RATE);
        n.drive = 0.0;
        assert_eq!(n.process(0.3), 0.3);
        n.drive = 1.0;
        for i in 0..10_000 {
            assert!(n.process(libm::sinf(i as f32 * 0.05)).is_finite());
        }
    }

    #[test]
    fn every_type_is_finite_and_heard() {
        for kind in 0..7 {
            let mut ensemble = Ensemble::new(RATE, kind);
            let c = Controls { feedback: 0.8, saturation: 0.5, ..Controls::default() };
            let out: Vec<f32> = (0..24_000).map(|n| ensemble.next([libm::sinf(n as f32 * 0.03); 2], &c)[0]).collect();
            assert!(out.iter().all(|x| x.is_finite()), "{kind}");
            let level = (out[12_000..].iter().map(|x| x * x).sum::<f32>() / 12_000.0).sqrt();
            assert!(level > 0.05, "{kind}: {level}");
        }
    }
}

//! Surge XT's FM2 oscillator, ported from Surge's FM2Oscillator.cpp (GPL-3.0-or-later;
//! CREDITS.md, section 1).
//!
//! A sine carrier whose phase two sine modulators bend, each at a whole-number ratio of the
//! carrier's frequency, the first pushed up and the second down by a shared offset so that they
//! beat; with feedback of the carrier's own output and a phase both modulators start from:
//!
//! ```text
//! out   = sin(phase + d1 m1 + d2 m2 + fb + 2 pi phase_offset + 32 pi depth^3 fm)
//! d     = 8 pi amount^3
//! fb    = |feedback| * (feedback < 0 ? lv^2 : lv), lv the last output or the mean of the last two
//! ```
//!
//! The modulators are Surge's ramped quadrature oscillators, their rates moved in a line across
//! each block of 64 samples at twice the host's rate, and the carrier's omega is ramped the same
//! way. Where it differs from Surge:
//!
//! * The drift's random walk, and a random start's phase, are drawn from a stream of the
//!   oscillator's own, not the C library's `rand()`.
//! * Surge's tuning tables are not here.
//!
//! Two things in Surge's code are kept as they are, though they look like slips: the offset in
//! hertz is divided by the host's rate and added to rates in radians at twice it, so a shown
//! 10 Hz moves each modulator by 10 / pi Hz; and a random start's phase, drawn in radians, is
//! multiplied by 2 pi again with the M1/2 phase before it is used.

use super::BLOCK_OS;
use super::blocks::{LagF64, QuadrOscRamped, pitch_to_omega};
use super::common::{DriftLfo, Random};

use std::f64::consts::PI;

/// Surge's calcmd: a modulator's amount, 0 to 1, as its depth in radians.
#[inline]
fn calcmd(x: f64) -> f64 {
    x * x * x * 8.0 * PI
}

/// The controls, in Surge's own units.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Controls {
    /// From 0 to 1: Surge's M1 Amount and M2 Amount.
    pub m1_amount: f32,
    pub m2_amount: f32,
    /// Surge's M1/2 Offset as get_extended gives it, in its hertz.
    pub offset: f32,
    /// From 0 to 1: Surge's M1/2 Phase.
    pub phase: f32,
    /// From -1 to 1, or -4 to 4 extended.
    pub feedback: f32,
    pub drift: f32,
    /// Surge's FM depth as a gain.
    pub fm_depth: f32,
}

impl Controls {
    fn finite(self) -> Self {
        let pick = |x: f32, limit: f32| if x.is_finite() { x.clamp(-limit, limit) } else { 0.0 };
        Self {
            m1_amount: pick(self.m1_amount, 1e2),
            m2_amount: pick(self.m2_amount, 1e2),
            offset: pick(self.offset, 1e6),
            phase: pick(self.phase, 1e3),
            feedback: pick(self.feedback, 1e3),
            drift: pick(self.drift, 1e3),
            fm_depth: pick(self.fm_depth, 1e3),
        }
    }
}

/// What is set when the oscillator is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    /// Each modulator's ratio to the carrier, 1 to 32: Surge's M1 Ratio and M2 Ratio.
    pub m1_ratio: u32,
    pub m2_ratio: u32,
    /// The mean of the last two outputs fed back, rather than the last.
    pub vintage: bool,
    pub retrigger: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Self { m1_ratio: 1, m2_ratio: 1, vintage: false, retrigger: false }
    }
}

/// One FM2 oscillator, one voice of Surge's.
#[derive(Clone, Debug)]
pub struct Fm2 {
    setup: Setup,
    rate: f64,
    rate_os: f64,
    phase: f64,
    oldout1: f64,
    oldout2: f64,
    omega_prior: f64,
    omega_prior_valid: bool,
    omega_curr: f64,
    omega_step: f64,
    rm1: QuadrOscRamped,
    rm2: QuadrOscRamped,
    drift_lfo: DriftLfo,
    fb_val: f32,
    fm_depth: LagF64,
    rel1: LagF64,
    rel2: LagF64,
    feedback: LagF64,
    phase_offset: LagF64,
    at: usize,
    random: Random,
}

impl Fm2 {
    pub fn new(setup: Setup, rate: f64, seed: u64) -> Self {
        let setup = Setup { m1_ratio: setup.m1_ratio.clamp(1, 32), m2_ratio: setup.m2_ratio.clamp(1, 32), ..setup };
        Self {
            setup,
            rate,
            rate_os: 2.0 * rate,
            phase: 0.0,
            oldout1: 0.0,
            oldout2: 0.0,
            omega_prior: 0.0,
            omega_prior_valid: false,
            omega_curr: 0.0,
            omega_step: 0.0,
            rm1: QuadrOscRamped::default(),
            rm2: QuadrOscRamped::default(),
            drift_lfo: DriftLfo::default(),
            fb_val: 0.0,
            fm_depth: LagF64::default(),
            rel1: LagF64::default(),
            rel2: LagF64::default(),
            feedback: LagF64::default(),
            phase_offset: LagF64::default(),
            at: 0,
            random: Random::new(seed),
        }
    }

    #[inline]
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    /// The voice begun with `controls`, on an oscillator as Surge makes it afresh for each voice.
    pub fn init(&mut self, controls: Controls) {
        let controls = controls.finite();
        let start = if self.setup.retrigger { 0.0 } else { 2.0 * PI * f64::from(self.random.unit()) - PI };
        self.oldout1 = 0.0;
        self.oldout2 = 0.0;
        self.drift_lfo.init(false, &mut self.random);
        self.omega_prior_valid = false;
        self.fb_val = 0.0;
        for lag in [&mut self.fm_depth, &mut self.rel1, &mut self.rel2, &mut self.feedback, &mut self.phase_offset] {
            *lag = LagF64::default();
        }
        let ph = (f64::from(controls.phase) + start) * 2.0 * PI;
        self.rm1 = QuadrOscRamped::default();
        self.rm2 = QuadrOscRamped::default();
        self.rm1.set_phase(ph as f32);
        self.rm2.set_phase(ph as f32);
        self.phase = -ph.sin() * (calcmd(f64::from(controls.m1_amount)) + calcmd(f64::from(controls.m2_amount))) - ph;
        self.at = 0;
    }

    /// The block begins at `pitch`, a note as Surge numbers them.
    pub fn begin_block(&mut self, pitch: f32, controls: Controls) {
        let controls = controls.finite();
        let pitch = if pitch.is_finite() { pitch } else { 60.0 };
        let driftlfo = self.drift_lfo.next(&mut self.random) * controls.drift;
        let carrier = pitch_to_omega(pitch + driftlfo, self.rate_os);
        let omega = PI.min(carrier);
        if !self.omega_prior_valid {
            self.omega_prior = omega;
            self.omega_prior_valid = true;
        }
        self.omega_step = (omega - self.omega_prior) / BLOCK_OS as f64;
        self.omega_curr = omega - self.omega_step * 0.5 * (BLOCK_OS - 1) as f64;
        self.omega_prior = omega;

        let sh = f64::from(controls.offset) / self.rate;
        self.fb_val = controls.feedback;
        self.rm1.set_rate(PI.min(carrier * f64::from(self.setup.m1_ratio) + sh) as f32);
        self.rm2.set_rate(PI.min(carrier * f64::from(self.setup.m2_ratio) - sh) as f32);
        self.rel1.set(calcmd(f64::from(controls.m1_amount)));
        self.rel2.set(calcmd(f64::from(controls.m2_amount)));
        self.feedback.set(f64::from(self.fb_val.abs()));
        self.phase_offset.set(2.0 * PI * f64::from(controls.phase));
        let d = f64::from(controls.fm_depth);
        self.fm_depth.set(32.0 * PI * d * d * d);
    }

    /// The next sample at twice the host's rate, the same on both sides, with `fm`, the
    /// modulating sound's sample.
    #[inline]
    pub fn next(&mut self, fm: f32) -> f32 {
        let fm = if fm.is_finite() { fm } else { 0.0 };
        self.rm1.process();
        self.rm2.process();
        let avg = if self.setup.vintage { (self.oldout1 + self.oldout2) / 2.0 } else { self.oldout1 };
        let fb_amt = if self.fb_val < 0.0 { avg * avg * self.feedback.v } else { avg * self.feedback.v };
        let mut out = (self.phase
            + self.rel1.v * f64::from(self.rm1.r)
            + self.rel2.v * f64::from(self.rm2.r)
            + fb_amt
            + self.phase_offset.v) as f32;
        out = (f64::from(out) + self.fm_depth.v * f64::from(fm)) as f32;
        self.oldout2 = self.oldout1;
        self.oldout1 = f64::from(out).sin();
        self.phase += self.omega_curr;
        self.omega_curr += self.omega_step;
        if self.phase > 2.0 * PI {
            self.phase -= 2.0 * PI;
        }
        self.rel1.process();
        self.rel2.process();
        self.feedback.process();
        self.phase_offset.process();
        self.fm_depth.process();
        self.at += 1;
        if self.at == BLOCK_OS {
            self.at = 0;
        }
        self.oldout1 as f32
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surge::note_of;

    const RATE: f64 = 48_000.0;

    fn run(setup: Setup, controls: Controls, note: f32, n: usize) -> Vec<f32> {
        let mut osc = Fm2::new(setup, RATE, 1);
        osc.init(controls);
        (0..n)
            .map(|_| {
                if osc.at_block_start() {
                    osc.begin_block(note, controls);
                }
                osc.next(0.0)
            })
            .collect()
    }

    fn level(x: &[f32], hertz: f64, rate: f64) -> f64 {
        let (mut s, mut c) = (0.0, 0.0);
        for (k, &v) in x.iter().enumerate() {
            let w = std::f64::consts::TAU * hertz * k as f64 / rate;
            s += v as f64 * w.sin();
            c += v as f64 * w.cos();
        }
        2.0 * (s * s + c * c).sqrt() / x.len() as f64
    }

    /// With no modulation, a sine.
    #[test]
    fn unmodulated_it_is_a_sine() {
        let made = run(Setup { retrigger: true, ..Setup::default() }, Controls::default(), note_of(440.0), 96_000);
        let made = &made[48_000..];
        assert!((level(made, 440.0, 2.0 * RATE) - 1.0).abs() < 0.01);
        assert!(level(made, 880.0, 2.0 * RATE) < 1e-3);
    }

    /// Phase modulation by a sine at the carrier's own frequency, index beta, gives harmonics at
    /// the Bessel functions' levels: J0(b) - J2(b) at the first and J1(b) + J3(b) at the second,
    /// sin(w t + b sin(w t)) summed into each.
    #[test]
    fn its_sidebands_are_bessels() {
        let amount = 0.5f32;
        let beta = calcmd(amount as f64);
        let made = run(
            Setup { retrigger: true, ..Setup::default() },
            Controls { m1_amount: amount, ..Controls::default() },
            note_of(220.0),
            96_000,
        );
        let made = &made[48_000..];
        let j = |n: i32| libm::jn(n, beta);
        let first = level(made, 220.0, 2.0 * RATE);
        let second = level(made, 440.0, 2.0 * RATE);
        assert!((first - (j(0) - j(2)).abs()).abs() < 0.01, "{first} against {}", j(0) - j(2));
        assert!((second - (j(1) + j(3)).abs()).abs() < 0.01, "{second} against {}", j(1) + j(3));
    }

    /// Everything at its extremes stays a number between -1 and 1.
    #[test]
    fn extremes_stay_bounded() {
        let controls = Controls {
            m1_amount: 1.0,
            m2_amount: 1.0,
            offset: 1000.0,
            phase: 0.3,
            feedback: -4.0,
            drift: 1.0,
            fm_depth: 2.0,
        };
        let mut osc = Fm2::new(Setup { m1_ratio: 32, m2_ratio: 7, vintage: true, retrigger: false }, RATE, 2);
        osc.init(controls);
        for k in 0..8192 {
            if osc.at_block_start() {
                osc.begin_block(100.0, controls);
            }
            let y = osc.next((k as f32 * 0.1).sin());
            assert!(y.is_finite() && y.abs() <= 1.0);
        }
    }
}

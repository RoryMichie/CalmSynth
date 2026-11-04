//! Surge XT's FM3 oscillator, ported from Surge's FM3Oscillator.cpp (GPL-3.0-or-later;
//! CREDITS.md, section 1).
//!
//! A sine carrier whose phase three sine modulators bend: two at a ratio of the carrier's
//! frequency, any ratio, or each at a fixed frequency of its own (Surge's absolute), and a third
//! always at a fixed frequency; with feedback of the carrier's own output:
//!
//! ```text
//! out = sin(phase + d1 m1 + d2 m2 + d3 m3 + fb + 32 pi depth^3 fm)
//! d   = 32 pi amount^3
//! fb  = |feedback| * (feedback < 0 ? lv^2 : lv), lv the last output or the mean of the last two
//! ```
//!
//! A ratio below 0, which a modulation can push it to, is taken as one over its size, as Surge
//! takes its extended range's lower half (where the ratio r is given here as r itself). The
//! modulators are Surge's ramped quadrature oscillators, their rates moved in a line across each
//! block of 64 samples at twice the host's rate, and the carrier's omega is ramped the same way.
//! Where it differs from Surge:
//!
//! * The drift's random walk, and a random start's phase, are drawn from a stream of the
//!   oscillator's own, not the C library's `rand()`.
//! * Surge's tuning tables are not here.

use super::BLOCK_OS;
use super::blocks::{LagF64, QuadrOscRamped, pitch_to_omega};
use super::common::{DriftLfo, Random};

use std::f64::consts::PI;

/// The controls, in Surge's own units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// From 0 to 1: Surge's M1, M2, and M3 Amount.
    pub m1_amount: f32,
    pub m2_amount: f32,
    pub m3_amount: f32,
    /// Modulator 1's and 2's ratio to the carrier, as Surge's get_extended gives it (a value
    /// below 0 taken as one over its size); or, where the setup makes it absolute, the note
    /// it plays at, as Surge numbers notes.
    pub m1: f32,
    pub m2: f32,
    /// Modulator 3's note, as Surge numbers notes: 60 plus Surge's M3 Frequency.
    pub m3_note: f32,
    /// From -1 to 1, or -4 to 4 extended.
    pub feedback: f32,
    pub drift: f32,
    /// Surge's FM depth as a gain.
    pub fm_depth: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            m1_amount: 0.0,
            m2_amount: 0.0,
            m3_amount: 0.0,
            m1: 1.0,
            m2: 1.0,
            m3_note: 60.0,
            feedback: 0.0,
            drift: 0.0,
            fm_depth: 0.0,
        }
    }
}

impl Controls {
    fn finite(self) -> Self {
        let d = Self::default();
        let pick = |x: f32, rest: f32, limit: f32| if x.is_finite() { x.clamp(-limit, limit) } else { rest };
        Self {
            m1_amount: pick(self.m1_amount, d.m1_amount, 1e2),
            m2_amount: pick(self.m2_amount, d.m2_amount, 1e2),
            m3_amount: pick(self.m3_amount, d.m3_amount, 1e2),
            m1: pick(self.m1, d.m1, 1e4),
            m2: pick(self.m2, d.m2, 1e4),
            m3_note: pick(self.m3_note, d.m3_note, 1e3),
            feedback: pick(self.feedback, d.feedback, 1e3),
            drift: pick(self.drift, d.drift, 1e3),
            fm_depth: pick(self.fm_depth, d.fm_depth, 1e3),
        }
    }
}

/// What is set when the oscillator is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Setup {
    /// Whether modulator 1 or 2 plays at a fixed frequency rather than a ratio: Surge's
    /// absolute on M1 Ratio and M2 Ratio.
    pub m1_absolute: bool,
    pub m2_absolute: bool,
    /// The mean of the last two outputs fed back, rather than the last.
    pub vintage: bool,
    pub retrigger: bool,
}

/// One FM3 oscillator, one voice of Surge's.
#[derive(Clone, Debug)]
pub struct Fm3 {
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
    am: QuadrOscRamped,
    drift_lfo: DriftLfo,
    fb_val: f32,
    fm_depth: LagF64,
    abs_depth: LagF64,
    rel1: LagF64,
    rel2: LagF64,
    feedback: LagF64,
    at: usize,
    random: Random,
}

/// A modulator's depth in radians from its amount, 0 to 1.
#[inline]
fn depth(x: f32) -> f64 {
    let x = f64::from(x);
    32.0 * PI * x * x * x
}

impl Fm3 {
    pub fn new(setup: Setup, rate: f64, seed: u64) -> Self {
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
            am: QuadrOscRamped::default(),
            drift_lfo: DriftLfo::default(),
            fb_val: 0.0,
            fm_depth: LagF64::default(),
            abs_depth: LagF64::default(),
            rel1: LagF64::default(),
            rel2: LagF64::default(),
            feedback: LagF64::default(),
            at: 0,
            random: Random::new(seed),
        }
    }

    #[inline]
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    /// The voice begun, on an oscillator as Surge makes it afresh for each voice.
    pub fn init(&mut self) {
        self.phase = if self.setup.retrigger { 0.0 } else { 2.0 * PI * f64::from(self.random.unit()) - PI };
        self.oldout1 = 0.0;
        self.oldout2 = 0.0;
        self.drift_lfo.init(false, &mut self.random);
        self.omega_prior_valid = false;
        self.fb_val = 0.0;
        for lag in [&mut self.fm_depth, &mut self.abs_depth, &mut self.rel1, &mut self.rel2, &mut self.feedback] {
            *lag = LagF64::default();
        }
        for osc in [&mut self.am, &mut self.rm1, &mut self.rm2] {
            *osc = QuadrOscRamped::default();
            osc.set_phase(self.phase as f32);
        }
        self.at = 0;
    }

    /// A modulator's rate: at its own note where absolute, else at its ratio of the carrier's.
    fn modulator_rate(&self, m: f32, absolute: bool, carrier: f64) -> f32 {
        if absolute {
            PI.min(pitch_to_omega(m, self.rate_os)) as f32
        } else {
            let m = if m < 0.0 { -1.0 / m } else { m };
            PI.min(carrier * f64::from(m)) as f32
        }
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

        self.fb_val = controls.feedback;
        let r1 = self.modulator_rate(controls.m1, self.setup.m1_absolute, carrier);
        let r2 = self.modulator_rate(controls.m2, self.setup.m2_absolute, carrier);
        self.rm1.set_rate(r1);
        self.rm2.set_rate(r2);
        self.am.set_rate(PI.min(pitch_to_omega(controls.m3_note, self.rate_os)) as f32);
        self.rel1.set(depth(controls.m1_amount));
        self.rel2.set(depth(controls.m2_amount));
        self.abs_depth.set(depth(controls.m3_amount));
        self.fm_depth.set(depth(controls.fm_depth));
        self.feedback.set(f64::from(self.fb_val.abs()));
    }

    /// The next sample at twice the host's rate, the same on both sides, with `fm`, the
    /// modulating sound's sample.
    #[inline]
    pub fn next(&mut self, fm: f32) -> f32 {
        let fm = if fm.is_finite() { fm } else { 0.0 };
        self.rm1.process();
        self.rm2.process();
        self.am.process();
        let avg = if self.setup.vintage { (self.oldout1 + self.oldout2) / 2.0 } else { self.oldout1 };
        let fb_amt = if self.fb_val < 0.0 { avg * avg * self.feedback.v } else { avg * self.feedback.v };
        let mut out = (self.phase
            + self.rel1.v * f64::from(self.rm1.r)
            + self.rel2.v * f64::from(self.rm2.r)
            + self.abs_depth.v * f64::from(self.am.r)
            + fb_amt) as f32;
        out = (f64::from(out) + self.fm_depth.v * f64::from(fm)) as f32;
        self.oldout2 = self.oldout1;
        self.oldout1 = f64::from(libm::sinf(out));
        self.phase += self.omega_curr;
        self.omega_curr += self.omega_step;
        if self.phase > 2.0 * PI {
            self.phase -= 2.0 * PI;
        }
        self.rel1.process();
        self.rel2.process();
        self.abs_depth.process();
        self.fm_depth.process();
        self.feedback.process();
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
        let mut osc = Fm3::new(setup, RATE, 1);
        osc.init();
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

    /// A modulator at a ratio of 2 makes sidebands at the carrier plus and minus twice it:
    /// J1(b) - J2(b) at the third harmonic (the sidebands n = 1 and n = -2 folded onto it), from
    /// 200 Hz at 600 Hz, and nothing at the second.
    #[test]
    fn a_ratio_of_two_makes_odd_sidebands() {
        let amount = 0.3f32;
        let beta = depth(amount);
        let controls = Controls { m1_amount: amount, m1: 2.0, ..Controls::default() };
        let made = run(Setup { retrigger: true, ..Setup::default() }, controls, note_of(200.0), 96_000);
        let made = &made[48_000..];
        let third = level(made, 600.0, 2.0 * RATE);
        assert!((third - (libm::jn(1, beta) - libm::jn(2, beta)).abs()).abs() < 0.01, "{third}");
        assert!(level(made, 400.0, 2.0 * RATE) < 1e-3);
    }

    /// Modulator 3 at a fixed 1 kHz puts sidebands at 1 kHz either side of whatever the note.
    #[test]
    fn modulator_three_is_fixed() {
        let controls = Controls { m3_amount: 0.2, m3_note: note_of(1000.0), ..Controls::default() };
        let made = run(Setup { retrigger: true, ..Setup::default() }, controls, note_of(300.0), 96_000);
        let made = &made[48_000..];
        assert!(level(made, 1300.0, 2.0 * RATE) > 0.05);
        assert!(level(made, 600.0, 2.0 * RATE) < 1e-3);
    }

    /// A ratio pushed below 0 is one over its size.
    #[test]
    fn a_negative_ratio_is_its_inverse() {
        let a = run(Setup::default(), Controls { m1_amount: 0.3, m1: -2.0, ..Controls::default() }, 60.0, 4096);
        let b = run(Setup::default(), Controls { m1_amount: 0.3, m1: 0.5, ..Controls::default() }, 60.0, 4096);
        assert_eq!(a, b);
    }

    #[test]
    fn extremes_stay_bounded() {
        let controls = Controls {
            m1_amount: 1.0,
            m2_amount: 1.0,
            m3_amount: 1.0,
            m1: 32.0,
            m2: 140.0,
            m3_note: 130.0,
            feedback: 4.0,
            drift: 1.0,
            fm_depth: 2.0,
        };
        let mut osc =
            Fm3::new(Setup { m1_absolute: false, m2_absolute: true, vintage: true, retrigger: false }, RATE, 2);
        osc.init();
        for k in 0..8192 {
            if osc.at_block_start() {
                osc.begin_block(100.0, controls);
            }
            let y = osc.next((k as f32 * 0.1).sin());
            assert!(y.is_finite() && y.abs() <= 1.0);
        }
    }
}

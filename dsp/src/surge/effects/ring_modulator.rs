//! Surge XT's Ring Modulator, ported from Surge's RingModulatorEffect.cpp (GPL-3.0-or-later;
//! CREDITS.md, section 1): the sound multiplied by a carrier through a model of a diode ring,
//! after Parker's "A Simple Digital Model of the Diode-Based Ring-Modulator" (DAFx 2011).
//!
//! The carrier is one of the SXT sine oscillator's 32 shapes (calmsynth_dsp::surge::sine), up to
//! 16 unison copies spread across the detune and panned from right to left, or a sound put in.
//! At twice the rate (the sound raised by Surge's halfband, order 6, steep, which halves it), for
//! each copy and each side:
//!
//! ```text
//! A = x / 2 + c,   B = c - x / 2
//! r = d(A) + d(-A) - d(B) - d(-B)
//! d(v) = 0                                            v < bias
//!        (v - bias)^2 / (2 (lin - bias))              v < lin    (lin at least bias + 0.02)
//!        v - lin + (lin - bias)^2 / (2 (lin - bias))  otherwise
//! out  = g (sum of r over copies and both sides, panned),   g = 0.4 + 0.6 / sqrt(copies)
//! out  = 1.5 out - 0.5 out^3
//! ```
//!
//! then lowered by a second halfband, through a high cut (LP2B) and a low cut, each a biquad at a
//! Q of 0.707 that can be switched off, and mixed with the dry sound by Surge's smoothed line.
//!
//! Surge sums both sides' products into both outputs, so its output is mono unless unison pans
//! the copies; that is kept. With "absolute" detune Surge's carrier frequency loses its factor of
//! 8.18 Hz (its note_to_pitch is not multiplied by the frequency of note 0, as the relative case's
//! is), so the carrier sounds about three octaves and a half lower than shown, and the detune
//! stays in semitones; that is kept too, as `absolute`, so that its patches sound as they do.
//!
//! Where it differs from Surge: the carrier frequency is in hertz, the detune in cents; the pitch
//! is in equal temperament, where Surge's follows its tuning. Surge reads its shapes through a
//! scalar function rather than the SIMD one sine.rs ports; they are the same formulas.
//!
//! Tested below: a sine carrier against a sine makes the sum and difference and not the carrier
//! alone; unison spreads the copies left and right; the cuts and mix.

use super::super::blocks::{SurgeBiquad, fastcos, fastsin};
use super::super::fx::{BLOCK, BlockLine, HalfRate, omega_of};
use super::super::sine;
use super::super::{NOTE_ZERO_HERTZ, note_of, note_to_pitch};

/// The most unison copies.
pub const MOST_UNISON: usize = 16;
/// The carrier shapes: the sine oscillator's 32, then the sound put in.
pub const SHAPES: usize = sine::SHAPES + 1;
/// Where Surge's audible frequencies end, -60 and 70 semitones from 440 Hz.
pub const LOWEST: f32 = 13.75;
pub const HIGHEST: f32 = 25_087.707;

/// What sets the structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    /// The carrier's shape, 0 to 31 the sine oscillator's, 32 the sound put in.
    pub shape: usize,
    pub voices: usize,
    /// Surge's absolute detune, as Surge's ring modulator has it (see the header).
    pub absolute: bool,
    pub low_cut: bool,
    pub high_cut: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Self { shape: 0, voices: 1, absolute: false, low_cut: true, high_cut: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// The carrier, in hertz.
    pub frequency: f32,
    /// The unison detune, in cents.
    pub detune: f32,
    /// The diode's forward bias and the top of its region of square law, 0 to 1.
    pub bias: f32,
    pub linear: f32,
    pub low_cut: f32,
    pub high_cut: f32,
    pub mix: f32,
}

impl Default for Controls {
    /// Surge's defaults: the carrier at middle C (note 60), 20 cents of detune, a bias of 0.3 and
    /// linear region of 0.7, the cuts wide open, all wet.
    fn default() -> Self {
        Self {
            frequency: 261.625_58,
            detune: 20.0,
            bias: 0.3,
            linear: 0.7,
            low_cut: LOWEST,
            high_cut: HIGHEST,
            mix: 1.0,
        }
    }
}

fn finite(x: f32, otherwise: f32) -> f32 {
    if x.is_finite() { x } else { otherwise }
}

/// The ring modulator.
#[derive(Clone, Debug)]
pub struct RingModulator {
    setup: Setup,
    up: HalfRate,
    carrier_up: HalfRate,
    down: HalfRate,
    lp: SurgeBiquad,
    hp: SurgeBiquad,
    mix: BlockLine,
    phase: [f32; MOST_UNISON],
    dphase: [f32; MOST_UNISON],
    detune_offset: [f32; MOST_UNISON],
    pan: [[f32; 2]; MOST_UNISON],
    last_unison: usize,
    bias: f32,
    linear: f32,
    rate: f64,
    count: usize,
}

impl RingModulator {
    pub fn new(setup: Setup, rate: f64, first: &Controls) -> Self {
        let mut ring = Self {
            setup,
            up: HalfRate::new(6, true),
            carrier_up: HalfRate::new(6, true),
            down: HalfRate::new(6, true),
            lp: SurgeBiquad::default(),
            hp: SurgeBiquad::default(),
            mix: BlockLine::default(),
            phase: [0.0; MOST_UNISON],
            dphase: [0.0; MOST_UNISON],
            detune_offset: [0.0; MOST_UNISON],
            pan: [[1.0; 2]; MOST_UNISON],
            last_unison: 0,
            bias: 0.3,
            linear: 0.7,
            rate,
            count: 0,
        };
        ring.init(first);
        ring
    }

    fn cut_omega(&self, hertz: f32, otherwise: f32) -> f64 {
        omega_of(f64::from(finite(hertz, otherwise).clamp(LOWEST, HIGHEST)), self.rate)
    }

    fn init(&mut self, first: &Controls) {
        self.last_unison = 0;
        self.up.reset();
        self.carrier_up.reset();
        self.down.reset();
        self.lp = SurgeBiquad::default();
        self.hp = SurgeBiquad::default();
        self.hp.high_pass(self.cut_omega(first.low_cut, LOWEST), 0.707);
        self.hp.instantize();
        self.lp.low_pass_2b(self.cut_omega(first.high_cut, HIGHEST), 0.707);
        self.lp.instantize();
        self.mix.instantize();
        self.count = 0;
    }

    /// Back to the start, as Surge's suspend.
    pub fn reset(&mut self, first: &Controls) {
        self.init(first);
    }

    fn audio_in(&self) -> bool {
        self.setup.shape >= sine::SHAPES
    }

    fn start_block(&mut self, c: &Controls) {
        let d = Controls::default();
        self.mix.set_target_smoothed(finite(c.mix, d.mix).clamp(0.0, 1.0));
        let uni = if self.audio_in() { 1 } else { self.setup.voices.clamp(1, MOST_UNISON) };
        if uni != self.last_unison {
            self.last_unison = uni;
            if uni == 1 {
                self.detune_offset[0] = 0.0;
                self.pan[0] = [1.0, 1.0];
                self.phase[0] = 0.0;
            } else {
                let bias = 2.0 / (uni as f32 - 1.0);
                for u in 0..uni {
                    self.phase[u] = u as f32 * 1.0 / uni as f32;
                    self.detune_offset[u] = -1.0 + bias * u as f32;
                    self.pan[u] = [u as f32 / (uni as f32 - 1.0), (uni as f32 - 1.0 - u as f32) / (uni as f32 - 1.0)];
                }
            }
        }
        if !self.audio_in() {
            // Surge's carrier is a note, 0 at 8.18 Hz and 69 at 440; its detune in semitones.
            let carrier = note_of(finite(c.frequency, d.frequency).clamp(1.0, 24_000.0));
            let detune = finite(c.detune, d.detune).clamp(0.0, 1_200.0) / 100.0;
            let sri = 1.0 / (2.0 * self.rate);
            for u in 0..uni {
                let ratio = f64::from(note_to_pitch(carrier + detune * self.detune_offset[u]));
                self.dphase[u] = if self.setup.absolute { ratio * sri } else { ratio * NOTE_ZERO_HERTZ * sri } as f32;
            }
        }
        self.bias = finite(c.bias, d.bias);
        self.linear = finite(c.linear, d.linear);
        self.hp.high_pass(self.cut_omega(c.low_cut, d.low_cut), 0.707);
        self.lp.low_pass_2b(self.cut_omega(c.high_cut, d.high_cut), 0.707);
    }

    #[inline]
    fn diode(&self, v: f32) -> f32 {
        let vb = self.bias;
        let vl = self.linear.max(vb + 0.02);
        if v < vb {
            return 0.0;
        }
        if v < vl {
            let vvb = v - vb;
            return vvb * vvb / (2.0 * vl - 2.0 * vb);
        }
        let vlvb = vl - vb;
        v - vl + vlvb * vlvb / (2.0 * vl - 2.0 * vb)
    }

    /// One sample of the sound and of the carrier put in (heard only with the audio shape), its
    /// controls taken at each block's start.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], carrier: [f32; 2], c: &Controls) -> [f32; 2] {
        if self.count == 0 {
            self.start_block(c);
        }
        let k = self.count;
        let audio_in = self.audio_in();
        let uni = self.last_unison;
        let gscale = 0.4 + 0.6 * (1.0 / (uni as f32).sqrt());
        let (xl, xr) = self.up.up(x[0], x[1]);
        let (cl, cr) = self.carrier_up.up(carrier[0], carrier[1]);
        let mut wet = ([0.0f32; 2], [0.0f32; 2]);
        for i in 0..2 {
            let (mut res_l, mut res_r) = (0.0f32, 0.0f32);
            for u in 0..uni {
                let vc = if audio_in {
                    [cl[i] * 2.0, cr[i] * 2.0]
                } else {
                    let angle = (2.0 * std::f64::consts::PI * (f64::from(self.phase[u]) - 0.5)) as f32;
                    let v = sine::shape(self.setup.shape, fastsin(angle), fastcos(angle));
                    self.phase[u] += self.dphase[u];
                    if self.phase[u] > 1.0 {
                        self.phase[u] -= (self.phase[u] as i32) as f32;
                    }
                    [v, v]
                };
                for side in 0..2 {
                    let vin = if side == 0 { xl[i] } else { xr[i] };
                    let a = 0.5 * vin + vc[side];
                    let b = vc[side] - 0.5 * vin;
                    let res = self.diode(a) + self.diode(-a) - self.diode(b) - self.diode(-b);
                    res_l += res * self.pan[u][0];
                    res_r += res * self.pan[u][1];
                }
            }
            let (ol, or) = (gscale * res_l, gscale * res_r);
            wet.0[i] = 1.5 * ol - 0.5 * ol * ol * ol;
            wet.1[i] = 1.5 * or - 0.5 * or * or * or;
        }
        let (mut l, mut r) = self.down.down(wet.0, wet.1);
        if self.setup.high_cut {
            self.lp.step();
            l = self.lp.run(0, l);
            r = self.lp.run(1, r);
        }
        if self.setup.low_cut {
            self.hp.step();
            l = self.hp.run(0, l);
            r = self.hp.run(1, r);
        }
        let out = [self.mix.fade(k, x[0], l), self.mix.fade(k, x[1], r)];
        self.count += 1;
        if self.count == BLOCK {
            self.count = 0;
            if self.setup.high_cut {
                self.lp.flush();
            }
            if self.setup.low_cut {
                self.hp.flush();
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn level(y: &[f32], f: f64) -> f64 {
        let (mut s, mut c) = (0.0, 0.0);
        for (n, &v) in y.iter().enumerate() {
            let p = 2.0 * std::f64::consts::PI * f * n as f64 / RATE;
            s += f64::from(v) * p.sin();
            c += f64::from(v) * p.cos();
        }
        2.0 * (s * s + c * c).sqrt() / y.len() as f64
    }

    fn run(setup: Setup, c: &Controls, f: f64) -> (Vec<f32>, Vec<f32>) {
        let mut ring = RingModulator::new(setup, RATE, c);
        let (mut l, mut r) = (Vec::new(), Vec::new());
        for n in 0..48_000 {
            let x = (2.0 * std::f64::consts::PI * f * n as f64 / RATE).sin() as f32 * 0.5;
            let y = ring.next([x, x], [0.0; 2], c);
            if n >= 24_000 {
                l.push(y[0]);
                r.push(y[1]);
            }
        }
        (l, r)
    }

    /// A sine at 1 kHz against a carrier at 300 Hz: the sum and difference, 1.3 kHz and 700 Hz,
    /// well over the carrier and the sound themselves.
    #[test]
    fn it_makes_the_sum_and_difference() {
        let c = Controls { frequency: 300.0, bias: 0.0, linear: 0.02, ..Controls::default() };
        let (l, _) = run(Setup::default(), &c, 1_000.0);
        let (sum, difference) = (level(&l, 1_300.0), level(&l, 700.0));
        assert!(sum > 0.05 && difference > 0.05, "{sum} {difference}");
        assert!(level(&l, 300.0) < 0.1 * sum, "{}", level(&l, 300.0));
        assert!(level(&l, 1_000.0) < 0.1 * sum, "{}", level(&l, 1_000.0));
    }

    /// Two copies: the first wholly right, the second wholly left, so the sides differ.
    #[test]
    fn unison_spreads_the_copies() {
        let c = Controls { frequency: 300.0, detune: 50.0, ..Controls::default() };
        let (l, r) = run(Setup { voices: 2, ..Setup::default() }, &c, 1_000.0);
        let differ: f64 = l.iter().zip(&r).map(|(a, b)| f64::from((a - b).abs())).sum();
        assert!(differ > 1.0, "{differ}");
    }

    /// No mix gives back the dry sound.
    #[test]
    fn no_mix_is_dry() {
        let c = Controls { mix: 0.0, ..Controls::default() };
        let mut ring = RingModulator::new(Setup::default(), RATE, &c);
        for n in 0..4_800 {
            let x = (n as f32 * 0.01).sin();
            let y = ring.next([x, x], [0.0; 2], &c);
            assert_eq!(y, [x, x]);
        }
    }
}

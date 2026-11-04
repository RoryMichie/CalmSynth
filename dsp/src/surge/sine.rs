//! Surge XT's Sine oscillator, ported from Surge's SineOscillator.cpp (GPL-3.0-or-later;
//! CREDITS.md, section 1).
//!
//! A sine, each unison copy its own phase, read through one of 32 shapes made from the sine and
//! cosine of that phase: halves and quarters of the sine kept, folded, or doubled by the quadrant
//! the phase is in, the TX81Z's eight waves among them. The phase may be bent by the copy's own
//! last output (feedback) and by an FM input, then a low cut and a high cut, then the character
//! filter:
//!
//! ```text
//! lv    = last output (Surge's feedback) or the mean of the last two (vintage FM)
//! x     = phase + |fb| * (fb < 0 ? lv^2 : lv) + 32 pi depth^3 * fm     wrapped to -pi..pi
//! out   = shape(fastsin x, fastcos x)
//! phase += omega, omega moved in a line across the block toward the block's pitch
//! ```
//!
//! Surge runs it at twice the host's rate, its controls taken once every 64 of those samples.
//! Surge's "Behavior" chooses between this, "same as FM2/3", and the oscillator as it was before
//! Surge 1.6.2 ("legacy"), which has no feedback, scales the FM input by its depth as it is
//! rather than cubed, steps omega at each block, fades each copy but the first in over 50 samples
//! at 44.1 kHz, and without FM turns a quadrature oscillator, whose cosine is upside down, rather
//! than a phase. Both are here. Where it differs from Surge:
//!
//! * The drift's random walk, and a random start's phase, are drawn from a stream of the
//!   oscillator's own, not the C library's `rand()`.
//! * Surge's legacy path is chosen by whether FM is routed to the oscillator; here, by whether
//!   the FM depth is other than 0 at the block's start. The two legacy paths keep separate
//!   phases, as Surge's do, so moving the depth to or from 0 jumps.
//! * Surge's tuning tables (scales other than equal temperament) are not here.

use super::blocks::{Cuts, LagF64, QuadrOsc, clamp_to_pi, clamp_to_pi_sse, fastcos, fastsin, pitch_to_omega};
use super::common::{Character, DriftLfo, Random, Unison};
use super::{BLOCK_OS, MOST_UNISON, note_to_pitch_inv};

use std::f64::consts::PI;

/// How many shapes there are.
pub const SHAPES: usize = 32;

/// The controls, as Surge takes them once a block: all in Surge's own units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// From -1 to 1, or -4 to 4 extended: Surge's Feedback as get_extended gives it.
    pub feedback: f32,
    /// The low and high cuts, in hertz.
    pub low_cut: f32,
    pub high_cut: f32,
    /// The unison's spread, in semitones, or in sixteenths of a hertz where it is absolute.
    pub detune: f32,
    /// The drift, from 0 to 1.
    pub drift: f32,
    /// Surge's FM depth as a gain.
    pub fm_depth: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self { feedback: 0.0, low_cut: 13.75, high_cut: 25_087.707, detune: 0.1, drift: 0.0, fm_depth: 0.0 }
    }
}

impl Controls {
    fn finite(self) -> Self {
        let d = Self::default();
        let pick = |x: f32, rest: f32| if x.is_finite() { x } else { rest };
        Self {
            feedback: pick(self.feedback, d.feedback).clamp(-1e3, 1e3),
            low_cut: pick(self.low_cut, d.low_cut),
            high_cut: pick(self.high_cut, d.high_cut),
            detune: pick(self.detune, d.detune).clamp(-1e3, 1e3),
            drift: pick(self.drift, d.drift),
            fm_depth: pick(self.fm_depth, d.fm_depth).clamp(-1e3, 1e3),
        }
    }
}

/// What is set when the oscillator is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    pub voices: usize,
    pub absolute: bool,
    pub stereo: bool,
    pub character: Character,
    pub retrigger: bool,
    /// Which of the 32 shapes, from 0: Surge's Shape.
    pub shape: usize,
    /// Surge's Behavior: the oscillator as it was before 1.6.2.
    pub legacy: bool,
    /// Surge's feedback type: the mean of the last two outputs fed back (vintage FM) rather than
    /// the last.
    pub vintage: bool,
    pub low_cut: bool,
    pub high_cut: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            voices: 1,
            absolute: false,
            stereo: false,
            character: Character::Neutral,
            retrigger: false,
            shape: 0,
            legacy: false,
            vintage: false,
            low_cut: false,
            high_cut: false,
        }
    }
}

/// Surge's quadrant, from 1 to 4, of a sine and cosine, counting a 0 as below.
#[inline]
fn quadrant(s: f32, c: f32) -> f32 {
    let slt = if s <= 0.0 { 1.0f32 } else { 0.0 };
    let clt = if c <= 0.0 { 1.0f32 } else { 0.0 };
    (3.0 * slt + clt) + (1.0 - 2.0 * (slt * clt))
}

/// Shape `mode` of a sine `s` and cosine `c`, as Surge's valueFromSinAndCosForMode makes it.
pub fn shape(mode: usize, s: f32, c: f32) -> f32 {
    let h1 = s >= 0.0;
    let sw = if h1 { 1.0f32 } else { -1.0 };
    let s2x = || 2.0 * (s * c);
    let c2x = || 1.0 - 2.0 * (s * s);
    match mode {
        0 => s,
        1 => {
            let c2 = c2x();
            if h1 { 0.5 * (1.0 - c2) } else { 0.5 * (c2 - 1.0) }
        }
        2 => {
            if h1 {
                s
            } else {
                0.0
            }
        }
        3 => {
            if h1 {
                0.5 * (1.0 - c2x())
            } else {
                0.0
            }
        }
        4 => {
            if h1 {
                s2x()
            } else {
                0.0
            }
        }
        5 => {
            if h1 {
                shape(1, s2x(), c2x())
            } else {
                0.0
            }
        }
        6 => {
            if h1 {
                s2x().abs()
            } else {
                0.0
            }
        }
        7 => shape(5, s, c).abs(),
        8 => 2.0 * (if h1 { s } else { 0.0 }) - 1.0,
        9 => {
            if s * c <= 0.0 {
                s
            } else {
                0.0
            }
        }
        10 => {
            if s * c >= 0.0 {
                s
            } else {
                0.0
            }
        }
        11 => 2.0 * shape(3, s, c) - 1.0,
        12 => s2x() * if c >= 0.0 { 1.0 } else { -1.0 },
        13 => {
            let s2 = s2x();
            let flip = 1.0 - if s <= 0.0 { 2.0 } else { 0.0 };
            if s2 >= 0.0 { flip * s2 } else { 0.0 }
        }
        14 => {
            if h1 {
                c2x().abs()
            } else {
                0.0
            }
        }
        15 => {
            let sig = if h1 { 1.0 - s } else { -1.0 - s };
            if c >= 0.0 { sig } else { 0.0 }
        }
        16 => {
            let sig = if h1 { 1.0 - s } else { c - 1.0 };
            if c >= 0.0 { sig } else { 0.0 }
        }
        17 => sw - s,
        18 => {
            if c <= 0.0 {
                c
            } else {
                sw * s2x()
            }
        }
        19 => {
            let (s2, c2) = (s2x(), c2x());
            let s4 = 2.0 * (s2 * c2);
            let fh = if c >= 0.0 { s2 } else { -s4 };
            if h1 { fh } else { s }
        }
        20 => {
            if s * c >= 0.0 {
                s
            } else {
                sw
            }
        }
        21 => {
            if s * c >= 0.0 {
                sw
            } else {
                s
            }
        }
        22 => {
            if c >= 0.0 {
                s
            } else {
                0.0
            }
        }
        23 => {
            if c <= 0.0 {
                s
            } else {
                0.0
            }
        }
        24 => {
            if h1 {
                1.0 - s
            } else {
                s
            }
        }
        25 => {
            if h1 {
                s2x() / quadrant(s, c)
            } else {
                0.0
            }
        }
        26 => {
            if s <= 0.0 && c <= 0.0 {
                0.0
            } else {
                s
            }
        }
        27 => s2x() / quadrant(s, c),
        28 => {
            let pm = if s * c < 0.0 { 1.0 } else { -1.0 };
            sw + pm * c
        }
        29 => {
            let q2 = h1 && c <= 0.0;
            let fh = if h1 { 1.0f32 } else { 0.0 };
            fh + fh * (c * (-1.0 + 2.0 * if q2 { 1.0 } else { 0.0 }))
        }
        30 => {
            if h1 {
                shape(28, s2x(), c2x())
            } else {
                0.0
            }
        }
        31 => shape(30, s, c).abs(),
        _ => 0.0,
    }
}

/// Which way the block is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Path {
    /// "Same as FM2/3".
    Modern,
    /// Legacy, with FM: a phase, read through the fast sine.
    LegacyFm,
    /// Legacy, without: a quadrature oscillator.
    LegacyQuadrature,
}

/// One Sine oscillator: one voice of Surge's, with its unison copies.
#[derive(Clone, Debug)]
pub struct Sine {
    setup: Setup,
    rate: f64,
    rate_os: f64,
    unison: Unison,
    out_attenuation: f32,
    pan_l: [f32; MOST_UNISON],
    pan_r: [f32; MOST_UNISON],
    detune_bias: f32,
    detune_offset: f32,

    phase: [f64; MOST_UNISON],
    omega_prior: [f64; MOST_UNISON],
    omega_prior_valid: bool,
    omega_curr: [f64; MOST_UNISON],
    omega_step: [f64; MOST_UNISON],
    omega: [f64; MOST_UNISON],
    quadrature: [QuadrOsc; MOST_UNISON],
    drift_lfo: [DriftLfo; MOST_UNISON],
    last_value: [[f32; MOST_UNISON]; 2],
    playing_ramp: [f32; MOST_UNISON],
    d_playing: f32,
    ramp: [f32; MOST_UNISON],
    d_ramp: [f32; MOST_UNISON],
    first_block: bool,
    fb_weights: (f32, f32),

    fm_depth: LagF64,
    fb: LagF64,
    cuts: Cuts,
    character: (f32, f32, f32),
    character_on: bool,
    /// The character filter's last input and output, each side, and whether it has begun.
    char_x: [f32; 2],
    char_y: [f32; 2],
    char_started: bool,

    path: Path,
    /// Where in the block the next sample is.
    at: usize,
    random: Random,
}

impl Sine {
    /// An oscillator at `rate`, the host's, drawing what is random from `seed`.
    pub fn new(setup: Setup, rate: f64, seed: u64) -> Self {
        let voices = setup.voices.clamp(1, MOST_UNISON);
        let setup = Setup { voices, shape: setup.shape.min(SHAPES - 1), ..setup };
        let unison = Unison::new(voices);
        let mut pan_l = [1.0; MOST_UNISON];
        let mut pan_r = [1.0; MOST_UNISON];
        for v in 0..voices {
            (pan_l[v], pan_r[v]) = unison.pan(v);
        }
        Self {
            setup,
            rate,
            rate_os: 2.0 * rate,
            unison,
            out_attenuation: 1.0 / unison.attenuation_inv(),
            pan_l,
            pan_r,
            detune_bias: unison.detune_bias(),
            detune_offset: unison.detune_offset(),
            phase: [0.0; MOST_UNISON],
            omega_prior: [0.0; MOST_UNISON],
            omega_prior_valid: false,
            omega_curr: [0.0; MOST_UNISON],
            omega_step: [0.0; MOST_UNISON],
            omega: [0.0; MOST_UNISON],
            quadrature: [QuadrOsc::default(); MOST_UNISON],
            drift_lfo: [DriftLfo::default(); MOST_UNISON],
            last_value: [[0.0; MOST_UNISON]; 2],
            playing_ramp: [1.0; MOST_UNISON],
            d_playing: (1.0 / 50.0 * 44_100.0 / rate) as f32,
            ramp: [1.0; MOST_UNISON],
            d_ramp: [0.0; MOST_UNISON],
            first_block: true,
            fb_weights: (0.0, 1.0),
            fm_depth: LagF64::default(),
            fb: LagF64::default(),
            cuts: Cuts::new(setup.low_cut, setup.high_cut, rate),
            character: setup.character.coefficients(rate),
            character_on: setup.character != Character::Neutral,
            char_x: [0.0; 2],
            char_y: [0.0; 2],
            char_started: false,
            path: Path::Modern,
            at: 0,
            random: Random::new(seed),
        }
    }

    #[inline]
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    /// The voice begun with `controls`: Surge's `init`, on an oscillator made afresh for the
    /// voice. The next sample begins a block.
    pub fn init(&mut self, controls: Controls) {
        let controls = controls.finite();
        let voices = self.setup.voices;
        self.playing_ramp = [0.0; MOST_UNISON];
        self.playing_ramp[0] = 1.0;
        for i in 0..voices {
            self.phase[i] = if self.setup.retrigger { 0.0 } else { 2.0 * PI * f64::from(self.random.unit()) - PI };
            self.last_value[0][i] = 0.0;
            self.last_value[1][i] = 0.0;
            self.drift_lfo[i].init(false, &mut self.random);
            self.quadrature[i] = QuadrOsc::default();
            self.quadrature[i].set_phase(self.phase[i] as f32);
        }
        self.first_block = self.setup.retrigger;
        self.omega_prior_valid = false;
        self.fm_depth = LagF64::default();
        self.fb = LagF64::default();
        self.cuts.init(controls.low_cut, controls.high_cut);
        self.char_started = false;
        self.char_x = [0.0; 2];
        self.char_y = [0.0; 2];
        self.at = 0;
    }

    /// The detune of copy `l` from its drift and spread, in semitones.
    fn detune(&mut self, l: usize, pitch: f32, controls: &Controls, absolute: bool) -> f64 {
        let mut detune = f64::from(controls.drift * self.drift_lfo[l].next(&mut self.random));
        if self.setup.voices > 1 {
            let place = self.detune_bias * l as f32 + self.detune_offset;
            if absolute {
                detune += f64::from(controls.detune) * f64::from(note_to_pitch_inv(pitch.min(148.0))) * 16.0 / 0.9443
                    * f64::from(place);
            } else {
                detune += f64::from(controls.detune * place);
            }
        }
        detune
    }

    /// The block begins, at `pitch`, a note as Surge numbers them, with `controls`.
    pub fn begin_block(&mut self, pitch: f32, controls: Controls) {
        let controls = controls.finite();
        let pitch = if pitch.is_finite() { pitch } else { 60.0 };
        let voices = self.setup.voices;
        let absolute = self.setup.absolute;
        if self.setup.legacy {
            self.omega_prior_valid = false;
            if controls.fm_depth != 0.0 {
                self.path = Path::LegacyFm;
                for l in 0..voices {
                    let detune = self.detune(l, pitch, &controls, absolute);
                    self.omega[l] = PI.min(pitch_to_omega((f64::from(pitch) + detune) as f32, self.rate_os));
                }
                self.fm_depth.set(f64::from(controls.fm_depth));
            } else {
                self.path = Path::LegacyQuadrature;
                for l in 0..voices {
                    // Surge's legacy path without FM takes even an absolute spread as semitones.
                    let detune = self.detune(l, pitch, &controls, false);
                    self.omega[l] = PI.min(pitch_to_omega((f64::from(pitch) + detune) as f32, self.rate_os));
                    self.quadrature[l].set_rate(self.omega[l] as f32);
                }
            }
        } else {
            self.path = Path::Modern;
            for l in 0..voices {
                let detune = self.detune(l, pitch, &controls, absolute);
                self.omega[l] = PI.min(pitch_to_omega((f64::from(pitch) + detune) as f32, self.rate_os));
            }
            if !self.omega_prior_valid {
                self.omega_prior[..voices].copy_from_slice(&self.omega[..voices]);
                self.omega_prior_valid = true;
            }
            const INV: f64 = 1.0 / BLOCK_OS as f64;
            for l in 0..voices {
                self.omega_step[l] = (self.omega[l] - self.omega_prior[l]) * INV;
                self.omega_curr[l] = self.omega[l] - self.omega_step[l] * 0.5 * (BLOCK_OS - 1) as f64;
                self.omega_prior[l] = self.omega[l];
            }
            let d = controls.fm_depth;
            let fv = (32.0 * std::f32::consts::PI * d * d * d).clamp(-1.0e6, 1.0e6);
            self.fm_depth.set(f64::from(fv));
            self.fb.set(f64::from(controls.feedback));
            if self.first_block {
                // Each copy but the first fades in across the first block.
                self.ramp = [0.0; MOST_UNISON];
                self.d_ramp = [1.0 / BLOCK_OS as f32; MOST_UNISON];
                self.ramp[0] = 1.0;
                self.d_ramp[0] = 0.0;
            } else {
                self.ramp = [1.0; MOST_UNISON];
                self.d_ramp = [0.0; MOST_UNISON];
            }
            self.first_block = false;
            self.fb_weights = if self.setup.vintage { (0.5, 0.5) } else { (0.0, 1.0) };
        }
        self.cuts.set(controls.low_cut, controls.high_cut);
    }

    /// The next sample at twice the host's rate, left and right, with `fm`, the modulating
    /// sound's sample.
    #[inline]
    pub fn next(&mut self, fm: f32) -> [f32; 2] {
        let fm = if fm.is_finite() { fm } else { 0.0 };
        let voices = self.setup.voices;
        let mode = self.setup.shape;
        let attenuation = self.out_attenuation;
        let (mut out_l, mut out_r) = (0.0f32, 0.0f32);
        match self.path {
            Path::Modern => {
                let fmpd = (self.fm_depth.v * f64::from(fm)) as f32;
                let fbv = self.fb.v.abs() as f32;
                let negative = self.fb.v < 0.0;
                let (w0, w1) = self.fb_weights;
                for u in 0..voices {
                    let lv1 = self.last_value[1][u];
                    let lv = self.last_value[0][u] * w0 + lv1 * w1;
                    let fba = (if negative { lv * lv } else { lv }) * fbv;
                    let x = clamp_to_pi_sse(self.phase[u] as f32 + fba + fmpd);
                    let local = shape(mode, fastsin(x), fastcos(x));
                    let olpr = local * self.ramp[u];
                    self.ramp[u] += self.d_ramp[u];
                    out_l += self.pan_l[u] * olpr * attenuation;
                    out_r += self.pan_r[u] * olpr * attenuation;
                    self.last_value[0][u] = lv1;
                    self.last_value[1][u] = local;
                }
                for u in 0..voices {
                    self.phase[u] += self.omega_curr[u];
                    if self.phase[u] > PI {
                        self.phase[u] -= 2.0 * PI;
                    }
                    self.omega_curr[u] += self.omega_step[u];
                }
                self.fm_depth.process();
                self.fb.process();
            }
            Path::LegacyFm => {
                for u in 0..voices {
                    let x = self.phase[u] as f32;
                    let local = shape(mode, fastsin(x), fastcos(x));
                    out_l += self.pan_l[u] * local * attenuation * self.playing_ramp[u];
                    out_r += self.pan_r[u] * local * attenuation * self.playing_ramp[u];
                    self.step_playing_ramp(u);
                    self.phase[u] += self.omega[u] + f64::from(fm) * self.fm_depth.v;
                    self.phase[u] = f64::from(clamp_to_pi(self.phase[u] as f32));
                }
                self.fm_depth.process();
            }
            Path::LegacyQuadrature => {
                for u in 0..voices {
                    self.quadrature[u].process();
                    let (s, c) = (self.quadrature[u].r, self.quadrature[u].i);
                    let local = shape(mode, s, c);
                    out_l += self.pan_l[u] * local * attenuation * self.playing_ramp[u];
                    out_r += self.pan_r[u] * local * attenuation * self.playing_ramp[u];
                    self.step_playing_ramp(u);
                }
            }
        }
        let (l, r) = if self.setup.stereo { (out_l, out_r) } else { ((out_l + out_r) / 2.0, 0.0) };
        let (mut l, mut r) = self.cuts.process(l, r);
        if self.character_on {
            let (b0, b1, a1) = self.character;
            if !self.char_started {
                self.char_x = [l, r];
                self.char_y = [l, r];
                self.char_started = true;
            }
            let yl = a1 * self.char_y[0] + b0 * l + b1 * self.char_x[0];
            self.char_y[0] = yl;
            self.char_x[0] = l;
            l = yl;
            if self.setup.stereo {
                let yr = a1 * self.char_y[1] + b0 * r + b1 * self.char_x[1];
                self.char_y[1] = yr;
                self.char_x[1] = r;
                r = yr;
            }
        }
        self.at += 1;
        if self.at == BLOCK_OS {
            self.at = 0;
        }
        if self.setup.stereo { [l, r] } else { [l, l] }
    }

    #[inline]
    fn step_playing_ramp(&mut self, u: usize) {
        if self.playing_ramp[u] < 1.0 {
            self.playing_ramp[u] += self.d_playing;
        }
        if self.playing_ramp[u] > 1.0 {
            self.playing_ramp[u] = 1.0;
        }
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// The unison it was made with.
    pub fn unison(&self) -> &Unison {
        &self.unison
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surge::note_of;

    const RATE: f64 = 48_000.0;

    fn run(setup: Setup, controls: Controls, note: f32, n: usize) -> Vec<[f32; 2]> {
        let mut osc = Sine::new(setup, RATE, 1);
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

    fn left(made: &[[f32; 2]], skip: usize) -> Vec<f32> {
        made.iter().skip(skip).map(|s| s[0]).collect()
    }

    /// The default is a sine at the note's pitch, at full level, with nothing else in it.
    #[test]
    fn the_default_is_a_pure_sine() {
        let note = note_of(440.0);
        let made = left(&run(Setup { retrigger: true, ..Setup::default() }, Controls::default(), note, 96_000), 48_000);
        let rate = 2.0 * RATE;
        let first = level(&made, 440.0, rate);
        assert!((first - 1.0).abs() < 0.01, "fundamental {first}");
        for n in 2..6 {
            assert!(level(&made, 440.0 * n as f64, rate) < 1e-3, "harmonic {n}");
        }
    }

    /// Each shape at points round the cycle against the formulae Surge's comments give.
    #[test]
    fn the_shapes_are_surges() {
        let at = |q: f64| {
            let x = q * std::f64::consts::FRAC_PI_2;
            (x.sin() as f32, x.cos() as f32)
        };
        // Quadrant 1, sine 0.5.
        let (s, c) = at(1.0 / 3.0);
        assert!((shape(2, s, c) - s).abs() < 1e-6);
        assert!((shape(4, s, c) - 2.0 * s * c).abs() < 1e-6);
        assert!((shape(15, s, c) - (1.0 - s)).abs() < 1e-6);
        assert!((shape(28, s, c) - (1.0 - c)).abs() < 1e-6);
        assert!((shape(25, s, c) - 2.0 * s * c).abs() < 1e-6);
        // Quadrant 3: half sines are silent, the full ones are not.
        let (s, c) = at(2.5);
        assert_eq!(shape(2, s, c), 0.0);
        assert_eq!(shape(26, s, c), 0.0);
        assert!((shape(27, s, c) - 2.0 * s * c / 3.0).abs() < 1e-6);
        assert!((shape(28, s, c) - (-1.0 - c)).abs() < 1e-6);
        assert!((shape(17, s, c) - (-1.0 - s)).abs() < 1e-6);
        // Quadrant 4.
        let (s, c) = at(3.5);
        assert!((shape(15, s, c) - (-1.0 - s)).abs() < 1e-6);
        assert!((shape(16, s, c) - (c - 1.0)).abs() < 1e-6);
        assert!((shape(18, s, c) - (-2.0 * s * c)).abs() < 1e-6);
        assert!((shape(28, s, c) - (-1.0 + c)).abs() < 1e-6);
    }

    /// Shape 2, the first half of the sine, is a half-wave rectified sine: its second harmonic
    /// is 2 / (3 pi) against the first's 1 / 2.
    #[test]
    fn a_half_sine_has_the_half_waves_harmonics() {
        let note = note_of(440.0);
        let setup = Setup { retrigger: true, shape: 2, ..Setup::default() };
        let made = left(&run(setup, Controls::default(), note, 96_000), 48_000);
        let rate = 2.0 * RATE;
        let first = level(&made, 440.0, rate);
        assert!((first - 0.5).abs() < 0.01, "{first}");
        let second = level(&made, 880.0, rate);
        assert!((second - 2.0 / (3.0 * std::f64::consts::PI)).abs() < 0.01, "{second}");
        assert!(level(&made, 1320.0, rate) < 2e-3);
    }

    /// Feedback adds harmonics; negative feedback bends the phase by the square of the output, a
    /// modulator at twice the pitch, so that what it adds are odd.
    #[test]
    fn feedback_brightens() {
        let note = note_of(440.0);
        let rate = 2.0 * RATE;
        let setup = Setup { retrigger: true, ..Setup::default() };
        let plus = left(&run(setup, Controls { feedback: 0.5, ..Controls::default() }, note, 96_000), 48_000);
        assert!(level(&plus, 880.0, rate) > 0.05);
        let minus = left(&run(setup, Controls { feedback: -1.0, ..Controls::default() }, note, 96_000), 48_000);
        assert!(level(&minus, 1320.0, rate) > 0.05);
        assert!(level(&minus, 880.0, rate) < 0.01);
        assert!(plus.iter().chain(&minus).all(|x| x.is_finite() && x.abs() <= 1.5));
    }

    /// The high cut at 1 kHz takes a 5 kHz sine down; the low cut at 1 kHz a 200 Hz one.
    #[test]
    fn the_cuts_are_heard() {
        let rate = 2.0 * RATE;
        let high = Setup { retrigger: true, high_cut: true, ..Setup::default() };
        let made =
            left(&run(high, Controls { high_cut: 1000.0, ..Controls::default() }, note_of(5000.0), 96_000), 48_000);
        assert!(level(&made, 5000.0, rate) < 0.06);
        let low = Setup { retrigger: true, low_cut: true, ..Setup::default() };
        let made = left(&run(low, Controls { low_cut: 1000.0, ..Controls::default() }, note_of(200.0), 96_000), 48_000);
        assert!(level(&made, 200.0, rate) < 0.06);
    }

    /// The legacy behaviour, with and without FM, is a sine at the pitch too.
    #[test]
    fn the_legacy_paths_are_sines() {
        let note = note_of(440.0);
        let rate = 2.0 * RATE;
        let setup = Setup { retrigger: true, legacy: true, ..Setup::default() };
        let made = left(&run(setup, Controls::default(), note, 96_000), 48_000);
        assert!((level(&made, 440.0, rate) - 1.0).abs() < 0.01);
        let mut osc = Sine::new(setup, RATE, 1);
        let controls = Controls { fm_depth: 0.1, ..Controls::default() };
        osc.init(controls);
        let made: Vec<f32> = (0..96_000)
            .map(|_| {
                if osc.at_block_start() {
                    osc.begin_block(note, controls);
                }
                osc.next(0.0)[0]
            })
            .skip(48_000)
            .collect();
        assert!((level(&made, 440.0, rate) - 1.0).abs() < 0.01);
    }

    /// Every shape, wide unison, feedback, and FM together stay numbers and bounded.
    #[test]
    fn every_shape_stays_bounded() {
        for shape_ in 0..SHAPES {
            for legacy in [false, true] {
                let setup = Setup { voices: 3, stereo: true, shape: shape_, legacy, ..Setup::default() };
                let controls = Controls { feedback: 0.7, detune: 0.2, fm_depth: 0.3, ..Controls::default() };
                let mut osc = Sine::new(setup, RATE, 3);
                osc.init(controls);
                for k in 0..4096 {
                    if osc.at_block_start() {
                        osc.begin_block(60.0, controls);
                    }
                    let [l, r] = osc.next((k as f32 * 0.05).sin());
                    assert!(l.is_finite() && r.is_finite() && l.abs() < 4.0 && r.abs() < 4.0, "shape {shape_}");
                }
            }
        }
    }
}

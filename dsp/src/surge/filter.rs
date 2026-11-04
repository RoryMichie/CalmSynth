//! What Surge XT's filters share, and its standard filters, ported from sst-filters'
//! FilterCoefficientMaker_Impl.h and QuadFilterUnit_Impl.h (GPL-3.0-or-later; CREDITS.md,
//! section 1).
//!
//! Surge runs a filter as two parts. Once a block (32 samples at the host's rate, 64 at the twice
//! rate its scene's filters run at) the coefficient maker turns the cutoff, in semitones from
//! 440 Hz, and the resonance, 0 to 1, into eight coefficients; then the filter unit runs every
//! sample with them, moving each a step along a line to where the maker aims it. The aim is not the
//! new coefficients themselves but a fifth of the way from the old aim to them, so that a jump in
//! the cutoff is eased over several blocks:
//!
//! ```text
//! aim   = 0.8 aim + 0.2 new            (the first block: c = aim = new, no step)
//! step  = (aim - c) / 64
//! c    += step                         (each sample, inside the unit)
//! ```
//!
//! and `c` at the end of a block is where the next begins. Each channel here is a [`Channel`]: its
//! maker, its unit's coefficients and sixteen registers (Surge's), and for the comb a delay line.
//! A design ([`Design`]) says how the coefficients are made and how a sample is run.
//!
//! The standard filters ([`Standard`]): low pass, high pass, and band pass at 12 or 24 dB an
//! octave, notch at 12 or 24, and the allpass. Each pass has three subtypes, and band pass 12 two
//! more:
//!
//! * standard: a Chamberlin state variable filter run twice a sample, its states multiplied each
//!   sample by a gain that falls as the band pass grows, `max(0.1, 1 - 0.1 reso f b^2)`, which
//!   keeps the resonance from running away; two in a row for 24 dB. Its output is scaled by
//!   `1 - 0.65 sqrt(reso)`, so that resonance does not make it louder.
//! * driven: the textbook biquad (Bristow-Johnson's cookbook) in coupled form, a rotation of two
//!   states, the states multiplied by `max(0.1, 1 - g y^2)` with g growing with the cutoff, so
//!   that it clips earlier and harder up high; two in a row for 24 dB, the clip taken from the
//!   second's output.
//! * clean: the same biquad as a normalised lattice, clipping only far beyond full scale
//!   (g = 1 / 1024).
//! * band pass 12's driven (legacy) and clean (legacy): Surge once fell through from band pass 12
//!   into band pass 24's coefficients, and kept it as these: band pass 24's coefficients, after
//!   band pass 12's have been made and eased toward first, run at 12 dB.
//!
//! Notch and allpass are the cookbook's, as lattices clipping at g = 0.005. Resonance maps to the
//! biquad's 1 / (2 Q) by Surge's curves (`map_2_pole_resonance`, `map_4_pole_resonance`), and the
//! driven and clean passes are scaled down as it grows (`resoscale`).
//!
//! Where it differs from Surge: nothing in the arithmetic but rounding; Surge's tables of
//! 2^(n / 12) are computed exactly, and its table of sines and cosines at every semitone, which it
//! reads between linearly, is computed as it is needed, the same way. Surge's tuning (scales other
//! than equal temperament) is not here.
//!
//! Tested below: each pass's gain at DC, at its cutoff, and an octave past it, against the
//! cookbook's biquad (or for the standard subtype the Chamberlin filter's own response) worked out
//! independently; the resonance's peak at the cutoff as Surge's maps say; the notch's depth and
//! the allpass's flatness; the coefficients' easing across blocks.

use super::{BLOCK_OS, note_to_pitch};

/// Coefficients, Surge's n_cm_coeffs.
pub const COEFFICIENTS: usize = 8;
/// Registers, Surge's n_filter_registers.
pub const REGISTERS: usize = 16;
/// How far a block's aim moves toward the new coefficients, Surge's `smooth`.
const SMOOTH: f32 = 0.2;

/// The cutoff as Surge's filters take it, in semitones from 440 Hz, of a frequency in hertz.
#[inline]
pub fn semitones_of(hertz: f32) -> f32 {
    12.0 * libm::log2f(hertz.max(1e-3) / 440.0)
}

/// Surge's coefficient maker: the coefficients at the start of the block, their aim, and the step
/// each sample takes toward it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Maker {
    pub c: [f32; COEFFICIENTS],
    pub dc: [f32; COEFFICIENTS],
    pub tc: [f32; COEFFICIENTS],
    first: bool,
}

impl Default for Maker {
    fn default() -> Self {
        Self { c: [0.0; COEFFICIENTS], dc: [0.0; COEFFICIENTS], tc: [0.0; COEFFICIENTS], first: true }
    }
}

impl Maker {
    /// Surge's FromDirect: the block's new coefficients, `n`, eased into the aim, and the step
    /// toward it; the first block's taken as they are.
    pub fn from_direct(&mut self, n: [f32; COEFFICIENTS]) {
        if self.first {
            self.dc = [0.0; COEFFICIENTS];
            self.c = n;
            self.tc = n;
            self.first = false;
        } else {
            let inv = 1.0 / BLOCK_OS as f32;
            for i in 0..COEFFICIENTS {
                self.tc[i] = (1.0 - SMOOTH) * self.tc[i] + SMOOTH * n[i];
                self.dc[i] = (self.tc[i] - self.c[i]) * inv;
            }
        }
    }

    /// Surge's ToNormalizedLattice: the biquad b / a as a normalised lattice, with the clip gain
    /// `g`.
    pub fn to_normalized_lattice(&mut self, a0inv: f64, a1: f64, a2: f64, b0: f64, b1: f64, b2: f64, g: f64) {
        let (b0, b1, b2, a1, a2) = (b0 * a0inv, b1 * a0inv, b2 * a0inv, a1 * a0inv, a2 * a0inv);
        let k1 = a1 / (1.0 + a2);
        let k2 = a2;
        let q1 = (1.0 - k1 * k1).abs().sqrt();
        let q2 = (1.0 - k2 * k2).abs().sqrt();
        let v3 = b2;
        let v2 = (b1 - a1 * v3) / q2;
        let v1 = (b0 - k1 * v2 * q2 - k2 * v3) / (q1 * q2);
        self.from_direct([k1 as f32, k2 as f32, q1 as f32, q2 as f32, v1 as f32, v2 as f32, v3 as f32, g as f32]);
    }

    /// Surge's ToCoupledForm: the biquad b / a as a rotation of two states, with the clip gain
    /// `g`.
    pub fn to_coupled_form(&mut self, a0inv: f64, a1: f64, a2: f64, b0: f64, b1: f64, b2: f64, g: f64) {
        let (b0, b1, b2, a1, a2) = (b0 * a0inv, b1 * a0inv, b2 * a0inv, a1 * a0inv, a2 * a0inv);
        let sq = (a1 * a1 - 4.0 * a2).min(0.0);
        let ar = 0.5 * -a1;
        let ai = (0.5 * (-sq).sqrt()).max(8.0 * f64::from(f32::EPSILON));
        let bb1 = b1 - a1 * b0;
        let bb2 = b2 - a2 * b0;
        let d = b0;
        let c1 = bb1;
        let c2 = (bb1 * ar + bb2) / ai;
        self.from_direct([ar as f32, ai as f32, 1.0, 0.0, c1 as f32, c2 as f32, d as f32, g as f32]);
    }
}

/// One channel of a filter unit as it runs: its coefficients, their steps, its registers, and the
/// comb's write position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lane {
    pub c: [f32; COEFFICIENTS],
    pub dc: [f32; COEFFICIENTS],
    pub r: [f32; REGISTERS],
    pub wp: usize,
}

impl Default for Lane {
    fn default() -> Self {
        Self { c: [0.0; COEFFICIENTS], dc: [0.0; COEFFICIENTS], r: [0.0; REGISTERS], wp: 0 }
    }
}

impl Lane {
    /// Every coefficient a step along, as most of Surge's units begin a sample.
    #[inline]
    pub fn step(&mut self, which: &[usize]) {
        for &i in which {
            self.c[i] += self.dc[i];
        }
    }
}

/// A filter as Surge makes and runs it.
pub trait Design: Copy {
    /// Samples of delay line each channel needs: none but the comb's.
    const DELAY: usize = 0;

    /// The block's coefficients into `maker`, from the cutoff in semitones from 440 Hz and the
    /// resonance, at `rate`, the twice rate the filter runs at.
    fn make(&self, maker: &mut Maker, cutoff: f32, resonance: f32, rate: f32);

    /// One sample.
    fn process(&self, lane: &mut Lane, delay: &mut [f32], x: f32, rate: f32) -> f32;
}

/// One channel of a Surge filter, at the twice rate: its maker and its unit, its block counted from
/// when it began.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel<D: Design> {
    pub design: D,
    maker: Maker,
    lane: Lane,
    delay: Box<[f32]>,
    at: usize,
    rate: f32,
}

impl<D: Design> Channel<D> {
    /// A channel at `rate`, the twice rate it runs at. Allocates the comb's delay line.
    pub fn new(design: D, rate: f32) -> Self {
        Self {
            design,
            maker: Maker::default(),
            lane: Lane::default(),
            delay: vec![0.0; D::DELAY].into_boxed_slice(),
            at: 0,
            rate,
        }
    }

    /// Bytes [`Channel::new`] allocates.
    pub const fn memory() -> usize {
        D::DELAY * std::mem::size_of::<f32>()
    }

    /// As it was new, without allocating.
    pub fn reset(&mut self) {
        self.maker = Maker::default();
        self.lane = Lane::default();
        self.delay.fill(0.0);
        self.at = 0;
    }

    /// Whether the next sample begins a block, when its controls are taken.
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    /// One sample at the twice rate; `cutoff` in hertz and `resonance` are taken only where a
    /// block begins. A cutoff or resonance that is not a number is taken as 440 Hz and 0.
    #[inline]
    pub fn next(&mut self, x: f32, cutoff: f32, resonance: f32) -> f32 {
        if self.at == 0 {
            let cutoff = if cutoff.is_finite() { semitones_of(cutoff) } else { 0.0 };
            let resonance = if resonance.is_finite() { resonance.clamp(-1e3, 1e3) } else { 0.0 };
            // Surge reads the coefficients back from the unit at the end of a block.
            self.maker.c = self.lane.c;
            self.design.make(&mut self.maker, cutoff, resonance, self.rate);
            self.lane.c = self.maker.c;
            self.lane.dc = self.maker.dc;
        }
        self.at = (self.at + 1) % BLOCK_OS;
        self.design.process(&mut self.lane, &mut self.delay, x, self.rate)
    }
}

/// Surge's note_to_omega_ignoring_tuning: the sine and cosine of the angle a sample of the
/// frequency `freq` semitones from 440 Hz turns, from its table at every semitone read between
/// linearly, each entry held at half the rate.
pub fn note_to_omega(freq: f32, rate: f32) -> (f32, f32) {
    let x = (freq + 256.0).clamp(0.0, 512.0 - 1e-4);
    let e = x as usize;
    let a = x - e as f32;
    let entry = |i: usize| {
        let pitch = libm::powf(2.0, (i as f32 - 256.0) * (1.0 / 12.0));
        let w = 2.0 * std::f64::consts::PI * (440.0 * f64::from(pitch) / f64::from(rate)).min(0.5);
        (w.sin() as f32, w.cos() as f32)
    };
    let (s0, c0) = entry(e);
    let (s1, c1) = entry((e + 1) & 0x1ff);
    ((1.0 - a) * s0 + a * s1, (1.0 - a) * c0 + a * c1)
}

/// Surge's db_to_linear as sst-filters has it.
fn db_to_linear(x: f32) -> f32 {
    libm::powf(10.0, 0.05 * x)
}

/// Surge's subtypes of its passes.
pub const STANDARD: usize = 0;
pub const DRIVEN: usize = 1;
pub const CLEAN: usize = 2;
pub const MEDIUM: usize = 3;
pub const BP12_LEGACY_DRIVEN: usize = 3;
pub const BP12_LEGACY_CLEAN: usize = 4;
pub const NOTCH_MILD: usize = 1;

fn clipscale(freq: f32, subtype: usize) -> f32 {
    match subtype {
        DRIVEN => (1.0 / 64.0) * db_to_linear(freq * 0.55),
        CLEAN => 1.0 / 1024.0,
        _ => 0.0,
    }
}

fn bound_freq(freq: f32) -> f32 {
    freq.clamp(-55.0, 75.0)
}

/// Surge's Map2PoleResonance: a 12 dB pass's resonance, 0 to 1, as the biquad's 1 / (2 Q).
pub fn map_2_pole_resonance(reso: f64, freq: f64, subtype: usize) -> f64 {
    let curve = |r: f64, least: f64| (1.0 - (1.0 - r) * (1.0 - r)).clamp(least, 1.0);
    match subtype {
        MEDIUM => {
            let reso = reso * (1.0 - ((freq - 58.0) * 0.05).max(0.0)).max(0.0);
            0.99 - 1.0 * curve(reso, 0.0)
        }
        DRIVEN => {
            let reso = reso * (1.0 - ((freq - 58.0) * 0.05).max(0.0)).max(0.0);
            1.0 - 1.05 * curve(reso, 0.001)
        }
        _ => 2.5 - 2.45 * curve(reso, 0.0),
    }
}

/// Surge's Map4PoleResonance: a 24 dB pass's resonance as each biquad's 1 / (2 Q).
pub fn map_4_pole_resonance(reso: f64, freq: f64, subtype: usize) -> f64 {
    match subtype {
        MEDIUM => {
            let reso = reso * (1.0 - ((freq - 58.0) * 0.05).max(0.0)).max(0.0);
            0.99 - 0.9949 * reso.clamp(0.0, 1.0)
        }
        DRIVEN => {
            let reso = reso * (1.0 - ((freq - 58.0) * 0.05).max(0.0)).max(0.0);
            1.0 - 1.05 * reso.clamp(0.001, 1.0)
        }
        _ => 2.5 - 2.3 * reso.clamp(0.0, 1.0),
    }
}

/// Surge's resoscale: what the driven and clean passes are scaled by, falling as the resonance
/// grows.
pub fn resoscale(reso: f32, subtype: usize) -> f32 {
    match subtype {
        MEDIUM => 1.0 - 0.75 * reso * reso,
        DRIVEN => 1.0 - 0.5 * reso * reso,
        CLEAN => 1.0 - 0.25 * reso * reso,
        _ => 1.0,
    }
}

/// The notch's and allpass's resonance as 1 / (2 Q).
pub fn notch_resonance(reso: f32, mild: bool) -> f64 {
    let curve = (1.0 - (1.0 - f64::from(reso)) * (1.0 - f64::from(reso))).clamp(0.0, 1.0);
    if mild { 1.0 - 0.99 * curve } else { 2.5 - 2.49 * curve }
}

/// Which of a biquad's passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pass {
    Low,
    High,
    Band,
}

/// Surge's standard filter types, in the order its menus have them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standard {
    Lp12,
    Lp24,
    Hp12,
    Hp24,
    Bp12,
    Bp24,
    Notch12,
    Notch24,
    Allpass,
}

impl Standard {
    pub const ALL: [Standard; 9] = [
        Self::Lp12,
        Self::Lp24,
        Self::Hp12,
        Self::Hp24,
        Self::Bp12,
        Self::Bp24,
        Self::Notch12,
        Self::Notch24,
        Self::Allpass,
    ];

    /// How many subtypes it has, Surge's fut_subcount (the allpass's none counted as one).
    pub fn subtypes(self) -> usize {
        match self {
            Self::Bp12 => 5,
            Self::Notch12 | Self::Notch24 => 2,
            Self::Allpass => 1,
            _ => 3,
        }
    }
}

/// A standard filter and its subtype, as Surge's numbers have it (STANDARD, DRIVEN, CLEAN, ...).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StandardFilter {
    pub kind: Standard,
    pub subtype: usize,
    eval: Eval,
}

/// Which of Surge's units runs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Eval {
    SvfLp12,
    SvfLp24,
    SvfHp12,
    SvfHp24,
    SvfBp12,
    SvfBp24,
    Iir12Cfc,
    Iir24Cfc,
    Iir12B,
    Iir24B,
}

impl StandardFilter {
    /// The filter, its subtype held to those it has.
    pub fn new(kind: Standard, subtype: usize) -> Self {
        let subtype = subtype.min(kind.subtypes() - 1);
        use Standard::*;
        let eval = match (kind, subtype) {
            (Notch12 | Allpass, _) => Eval::Iir12B,
            (Notch24, _) => Eval::Iir24B,
            (Lp12, STANDARD) => Eval::SvfLp12,
            (Lp24, STANDARD) => Eval::SvfLp24,
            (Hp12, STANDARD) => Eval::SvfHp12,
            (Hp24, STANDARD) => Eval::SvfHp24,
            (Bp12, STANDARD) => Eval::SvfBp12,
            (Bp24, STANDARD) => Eval::SvfBp24,
            (Lp12 | Hp12, DRIVEN) | (Bp12, DRIVEN | BP12_LEGACY_DRIVEN) => Eval::Iir12Cfc,
            (Lp24 | Hp24 | Bp24, DRIVEN) => Eval::Iir24Cfc,
            (Lp12 | Hp12 | Bp12, _) => Eval::Iir12B,
            (Lp24 | Hp24 | Bp24, _) => Eval::Iir24B,
        };
        Self { kind, subtype, eval }
    }
}

/// Surge's Coeff_SVF.
fn coeff_svf(maker: &mut Maker, freq: f32, reso: f32, four_pole: bool, rate: f32) {
    let f = 440.0 * f64::from(note_to_pitch(freq));
    let f1 = 2.0 * (std::f64::consts::PI * (f * (0.5 * f64::from(1.0 / rate))).min(0.11)).sin();
    let reso = f64::from(reso.clamp(0.0, 1.0).sqrt());
    let overshoot = if four_pole { 0.1 } else { 0.15 };
    let q1 = 2.0 - reso * (2.0 + overshoot) + f1 * f1 * overshoot * 0.9;
    let q1 = q1.min(2.0f64.min(2.0 - 1.52 * f1));
    let clip_damp = 0.1 * reso * f1;
    let gain = 1.0 - 0.65 * reso;
    maker.from_direct([f1 as f32, q1 as f32, clip_damp as f32, gain as f32, 0.0, 0.0, 0.0, 0.0]);
}

/// Surge's Coeff_LP12, LP24, HP12, HP24, BP12, and BP24, which differ only in their pass, their
/// resonance's map, and which subtypes hold alpha below the sine.
fn coeff_biquad(maker: &mut Maker, freq: f32, reso: f32, subtype: usize, pass: Pass, four_pole: bool, rate: f32) {
    let mut gain = resoscale(reso, subtype);
    if pass == Pass::Band && subtype == DRIVEN {
        gain *= 2.0;
    }
    let freq = bound_freq(freq);
    let (sinu, cosi) = note_to_omega(freq, rate);
    let (sinu, cosi) = (f64::from(sinu), f64::from(cosi));
    let q2inv = if four_pole {
        map_4_pole_resonance(f64::from(reso), f64::from(freq), subtype)
    } else {
        map_2_pole_resonance(f64::from(reso), f64::from(freq), subtype)
    };
    let mut alpha = sinu * q2inv;
    let holds = if pass == Pass::Low { subtype != CLEAN } else { subtype != STANDARD };
    if holds {
        alpha = alpha.min((1.0 - cosi * cosi).sqrt() - 0.0001);
    }
    let a0 = 1.0 + alpha;
    let (a0inv, a1, a2) = (1.0 / a0, -2.0 * cosi, 1.0 - alpha);
    let (b0, b1, b2) = match pass {
        Pass::Low => ((1.0 - cosi) * 0.5, 1.0 - cosi, (1.0 - cosi) * 0.5),
        Pass::High => ((1.0 + cosi) * 0.5, -(1.0 + cosi), (1.0 + cosi) * 0.5),
        Pass::Band => {
            let q = 0.5 / q2inv;
            (q * alpha, 0.0, -q * alpha)
        }
    };
    let g = f64::from(gain);
    let clip = f64::from(clipscale(freq, subtype));
    if subtype == CLEAN {
        maker.to_normalized_lattice(a0inv, a1, a2, b0 * g, b1 * g, b2 * g, clip);
    } else {
        maker.to_coupled_form(a0inv, a1, a2, b0 * g, b1 * g, b2 * g, clip);
    }
}

/// Surge's Coeff_Notch.
fn coeff_notch(maker: &mut Maker, freq: f32, reso: f32, subtype: usize, rate: f32) {
    let freq = bound_freq(freq);
    let (sinu, cosi) = note_to_omega(freq, rate);
    let (sinu, cosi) = (f64::from(sinu), f64::from(cosi));
    let alpha = sinu * notch_resonance(reso, subtype == NOTCH_MILD);
    let (a0inv, a1, a2) = (1.0 / (1.0 + alpha), -2.0 * cosi, 1.0 - alpha);
    maker.to_normalized_lattice(a0inv, a1, a2, 1.0, -2.0 * cosi, 1.0, 0.005);
}

/// Surge's Coeff_APF.
fn coeff_apf(maker: &mut Maker, freq: f32, reso: f32, rate: f32) {
    let freq = bound_freq(freq);
    let (sinu, cosi) = note_to_omega(freq, rate);
    let (sinu, cosi) = (f64::from(sinu), f64::from(cosi));
    let alpha = sinu * notch_resonance(reso, false);
    let (a0inv, a1, a2) = (1.0 / (1.0 + alpha), -2.0 * cosi, 1.0 - alpha);
    maker.to_normalized_lattice(a0inv, a1, a2, 1.0 - alpha, -2.0 * cosi, 1.0 + alpha, 0.005);
}

/// The state variable filter's clip gain, Surge's `max(0.1, 1 - damp b^2)`.
#[inline]
fn svf_clip(lane: &mut Lane, b: f32) {
    lane.c[2] += lane.dc[2];
    lane.r[2] = 0.1f32.max(1.0 - lane.c[2] * (b * b));
}

/// One Chamberlin stage run twice on `x` from the states at `r[s]` (band) and `r[s + 1]` (low):
/// its low, high, and band after the second run.
#[inline]
fn svf_twice(lane: &Lane, s: usize, x: f32) -> (f32, f32, f32) {
    let (f, q) = (lane.c[0], lane.c[1]);
    let l = lane.r[s + 1] + f * lane.r[s];
    let h = x - l - q * lane.r[s];
    let b = lane.r[s] + f * h;
    let l2 = l + f * b;
    let h2 = x - l2 - q * b;
    let b2 = b + f * h2;
    (l2, h2, b2)
}

/// Surge's SVFLP12Aquad, SVFHP12Aquad, SVFBP12Aquad: `pick` chooses the output.
#[inline]
fn svf12(lane: &mut Lane, x: f32, pick: Pass) -> f32 {
    lane.step(&[0, 1]);
    let (f, q) = (lane.c[0], lane.c[1]);
    // The first run's band pass sets the clip, so it is kept.
    let l = lane.r[1] + f * lane.r[0];
    let h = x - l - q * lane.r[0];
    let b = lane.r[0] + f * h;
    let l2 = l + f * b;
    let h2 = x - l2 - q * b;
    let b2 = b + f * h2;
    lane.r[0] = b2 * lane.r[2];
    lane.r[1] = l2 * lane.r[2];
    svf_clip(lane, b);
    lane.c[3] += lane.dc[3];
    let y = match pick {
        Pass::Low => l2,
        Pass::High => h2,
        Pass::Band => b2,
    };
    y * lane.c[3]
}

/// Surge's SVFLP24Aquad, SVFHP24Aquad, SVFBP24Aquad: two stages, the second fed the first's
/// chosen output.
#[inline]
fn svf24(lane: &mut Lane, x: f32, pick: Pass) -> f32 {
    lane.step(&[0, 1]);
    let (l, h, b) = svf_twice(lane, 0, x);
    lane.r[0] = b * lane.r[2];
    lane.r[1] = l * lane.r[2];
    let x = match pick {
        Pass::Low => l,
        Pass::High => h,
        Pass::Band => b,
    };
    let (l, h, b) = svf_twice(lane, 3, x);
    lane.r[3] = b * lane.r[2];
    lane.r[4] = l * lane.r[2];
    svf_clip(lane, b);
    lane.c[3] += lane.dc[3];
    let y = match pick {
        Pass::Low => l,
        Pass::High => h,
        Pass::Band => b,
    };
    y * lane.c[3]
}

/// Surge's IIR12Bquad: the normalised lattice with clip gain.
#[inline]
fn iir12b(lane: &mut Lane, x: f32) -> f32 {
    let c = &mut lane.c;
    let r = &mut lane.r;
    let f2 = c[3] * x - c[1] * r[1];
    c[1] += lane.dc[1];
    c[3] += lane.dc[3];
    let g2 = c[1] * x + c[3] * r[1];
    let f1 = c[2] * f2 - c[0] * r[0];
    c[0] += lane.dc[0];
    c[2] += lane.dc[2];
    let g1 = c[0] * f2 + c[2] * r[0];
    c[4] += lane.dc[4];
    c[5] += lane.dc[5];
    c[6] += lane.dc[6];
    let y = c[6] * g2 + c[5] * g1 + c[4] * f1;
    r[0] = f1 * r[2];
    r[1] = g1 * r[2];
    c[7] += lane.dc[7];
    r[2] = 0.1f32.max(1.0 - c[7] * (y * y));
    y
}

/// Surge's IIR24Bquad: two lattices in a row, the clip from the second's output.
#[inline]
fn iir24b(lane: &mut Lane, x: f32) -> f32 {
    lane.step(&[1, 3, 0, 2, 4, 5, 6]);
    let c = &lane.c;
    let r = &mut lane.r;
    let f2 = c[3] * x - c[1] * r[1];
    let g2 = c[1] * x + c[3] * r[1];
    let f1 = c[2] * f2 - c[0] * r[0];
    let g1 = c[0] * f2 + c[2] * r[0];
    r[0] = f1 * r[4];
    r[1] = g1 * r[4];
    let y1 = c[6] * g2 + c[5] * g1 + c[4] * f1;

    let f2 = c[3] * y1 - c[1] * r[3];
    let g2 = c[1] * y1 + c[3] * r[3];
    let f1 = c[2] * f2 - c[0] * r[2];
    let g1 = c[0] * f2 + c[2] * r[2];
    r[2] = f1 * r[4];
    r[3] = g1 * r[4];
    let y2 = c[6] * g2 + c[5] * g1 + c[4] * f1;

    lane.c[7] += lane.dc[7];
    lane.r[4] = 0.1f32.max(1.0 - lane.c[7] * (y2 * y2));
    y2
}

/// Surge's IIR12CFCquad: the coupled form with clip gain inside its states.
#[inline]
fn iir12cfc(lane: &mut Lane, x: f32) -> f32 {
    lane.step(&[0, 1, 2, 4, 5, 6]);
    let c = &lane.c;
    let r = &mut lane.r;
    let y = c[4] * r[0] + c[6] * x + c[5] * r[1];
    let s1 = x * c[2] + (c[0] * r[0] - c[1] * r[1]);
    let s2 = c[1] * r[0] + c[0] * r[1];
    r[0] = s1 * r[2];
    r[1] = s2 * r[2];
    lane.c[7] += lane.dc[7];
    lane.r[2] = 0.1f32.max(1.0 - lane.c[7] * (y * y));
    y
}

/// Surge's IIR24CFCquad: two coupled forms in a row, the clip from the second's output.
#[inline]
fn iir24cfc(lane: &mut Lane, x: f32) -> f32 {
    lane.step(&[0, 1, 2, 4, 5, 6]);
    let c = &lane.c;
    let r = &mut lane.r;
    let y = c[4] * r[0] + c[6] * x + c[5] * r[1];
    let s1 = x * c[2] + (c[0] * r[0] - c[1] * r[1]);
    let s2 = c[1] * r[0] + c[0] * r[1];
    r[0] = s1 * r[2];
    r[1] = s2 * r[2];
    let y2 = c[4] * r[3] + c[6] * y + c[5] * r[4];
    let s3 = y * c[2] + (c[0] * r[3] - c[1] * r[4]);
    let s4 = c[1] * r[3] + c[0] * r[4];
    r[3] = s3 * r[2];
    r[4] = s4 * r[2];
    lane.c[7] += lane.dc[7];
    lane.r[2] = 0.1f32.max(1.0 - lane.c[7] * (y2 * y2));
    y2
}

impl Design for StandardFilter {
    fn make(&self, maker: &mut Maker, freq: f32, reso: f32, rate: f32) {
        use Standard::*;
        let s = self.subtype;
        match self.kind {
            Lp12 | Hp12 | Bp12 if s == STANDARD => coeff_svf(maker, freq, reso, false, rate),
            // Surge's band pass 24 standard makes the 12 dB's coefficients too: "an eternal typo
            // or a smart choice".
            Bp24 if s == STANDARD => coeff_svf(maker, freq, reso, false, rate),
            Lp24 | Hp24 if s == STANDARD => coeff_svf(maker, freq, reso, true, rate),
            Lp12 => coeff_biquad(maker, freq, reso, s, Pass::Low, false, rate),
            Lp24 => coeff_biquad(maker, freq, reso, s, Pass::Low, true, rate),
            Hp12 => coeff_biquad(maker, freq, reso, s, Pass::High, false, rate),
            Hp24 => coeff_biquad(maker, freq, reso, s, Pass::High, true, rate),
            Bp12 if s == BP12_LEGACY_DRIVEN || s == BP12_LEGACY_CLEAN => {
                let s = if s == BP12_LEGACY_DRIVEN { DRIVEN } else { CLEAN };
                coeff_biquad(maker, freq, reso, s, Pass::Band, false, rate);
                coeff_biquad(maker, freq, reso, s, Pass::Band, true, rate);
            }
            Bp12 => coeff_biquad(maker, freq, reso, s, Pass::Band, false, rate),
            Bp24 => coeff_biquad(maker, freq, reso, s, Pass::Band, true, rate),
            Notch12 | Notch24 => coeff_notch(maker, freq, reso, s, rate),
            Allpass => coeff_apf(maker, freq, reso, rate),
        }
    }

    #[inline]
    fn process(&self, lane: &mut Lane, _: &mut [f32], x: f32, _: f32) -> f32 {
        match self.eval {
            Eval::SvfLp12 => svf12(lane, x, Pass::Low),
            Eval::SvfHp12 => svf12(lane, x, Pass::High),
            Eval::SvfBp12 => svf12(lane, x, Pass::Band),
            Eval::SvfLp24 => svf24(lane, x, Pass::Low),
            Eval::SvfHp24 => svf24(lane, x, Pass::High),
            Eval::SvfBp24 => svf24(lane, x, Pass::Band),
            Eval::Iir12Cfc => iir12cfc(lane, x),
            Eval::Iir24Cfc => iir24cfc(lane, x),
            Eval::Iir12B => iir12b(lane, x),
            Eval::Iir24B => iir24b(lane, x),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The twice rate of a host at 48 kHz.
    pub const RATE: f32 = 96_000.0;

    /// The gain of `design` at `hertz`, a quiet sine run through it at a fixed cutoff, measured
    /// by correlation over the second half.
    pub fn gain<D: Design>(design: D, cutoff: f32, reso: f32, hertz: f64) -> f64 {
        let mut channel = Channel::new(design, RATE);
        let n = 96_000;
        let amplitude = 0.01;
        let (mut s, mut c) = (0.0, 0.0);
        for k in 0..n {
            let w = std::f64::consts::TAU * hertz * k as f64 / f64::from(RATE);
            let y = channel.next((amplitude * w.sin()) as f32, cutoff, reso);
            if k >= n / 2 {
                s += f64::from(y) * w.sin();
                c += f64::from(y) * w.cos();
            }
        }
        2.0 * (s * s + c * c).sqrt() / (n / 2) as f64 / amplitude
    }

    pub fn db(x: f64) -> f64 {
        20.0 * x.log10()
    }

    /// |H| of the biquad b / a at `hertz`.
    fn biquad_gain(b: [f64; 3], a: [f64; 3], hertz: f64) -> f64 {
        let w = std::f64::consts::TAU * hertz / f64::from(RATE);
        let response = |k: [f64; 3]| {
            let re = k[0] + k[1] * w.cos() + k[2] * (2.0 * w).cos();
            let im = -k[1] * w.sin() - k[2] * (2.0 * w).sin();
            (re * re + im * im).sqrt()
        };
        response(b) / response(a)
    }

    /// The cookbook's biquad for a pass at `cutoff` with 1 / (2 Q) `q2inv`, scaled by `gain`,
    /// written out afresh from Bristow-Johnson rather than from the code under test.
    fn cookbook(pass: Pass, cutoff: f64, q2inv: f64, gain: f64) -> ([f64; 3], [f64; 3]) {
        let w0 = std::f64::consts::TAU * cutoff / f64::from(RATE);
        let (s, c) = w0.sin_cos();
        let alpha = s * q2inv;
        let b = match pass {
            Pass::Low => [(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0],
            Pass::High => [(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0],
            Pass::Band => [s / 2.0, 0.0, -s / 2.0],
        };
        (b.map(|x| x * gain), [1.0 + alpha, -2.0 * c, 1.0 - alpha])
    }

    /// Each driven and clean pass, 12 and 24 dB, matches the cookbook's biquad (squared for 24)
    /// at DC, at its cutoff, and an octave past it, to within 0.3 dB.
    #[test]
    fn the_biquad_passes_are_the_cookbooks() {
        // A cutoff on a semitone, so Surge's sines read between none of its table's entries.
        let cutoff = 1_000.0f32;
        let note = semitones_of(cutoff);
        let cutoff = 440.0 * libm::exp2(f64::from(note.round()) / 12.0);
        let reso = 0.4f32;
        for (kind, pass, four) in [
            (Standard::Lp12, Pass::Low, false),
            (Standard::Lp24, Pass::Low, true),
            (Standard::Hp12, Pass::High, false),
            (Standard::Hp24, Pass::High, true),
            (Standard::Bp12, Pass::Band, false),
            (Standard::Bp24, Pass::Band, true),
        ] {
            for subtype in [DRIVEN, CLEAN] {
                let q2inv = if four {
                    map_4_pole_resonance(f64::from(reso), f64::from(note.round()), subtype)
                } else {
                    map_2_pole_resonance(f64::from(reso), f64::from(note.round()), subtype)
                };
                // Surge holds alpha below the sine but for the clean low pass: Q no less than 1/2.
                let raw = q2inv;
                let q2inv = if pass == Pass::Low && subtype == CLEAN {
                    q2inv
                } else {
                    let w0 = std::f64::consts::TAU * cutoff / f64::from(RATE);
                    q2inv.min(1.0 - 0.0001 / w0.sin())
                };
                let mut scale = f64::from(resoscale(reso, subtype));
                if pass == Pass::Band {
                    // The cookbook's band pass with peak gain Q, b0 = Q alpha = sin / 2, but
                    // Surge's Q is of the resonance before alpha was held.
                    scale *= q2inv / raw;
                    if subtype == DRIVEN {
                        scale *= 2.0;
                    }
                }
                let (b, a) = cookbook(pass, cutoff, q2inv, scale);
                let probes = match pass {
                    Pass::Low => [1.0, cutoff, 2.0 * cutoff],
                    Pass::High => [20_000.0, cutoff, 0.5 * cutoff],
                    Pass::Band => [0.5 * cutoff, cutoff, 2.0 * cutoff],
                };
                for hertz in probes {
                    let mut expected = biquad_gain(b, a, hertz);
                    if four {
                        expected *= biquad_gain(b, a, hertz);
                    }
                    let made = gain(StandardFilter::new(kind, subtype), cutoff as f32, reso, hertz);
                    assert!(
                        (db(made) - db(expected)).abs() < 0.3,
                        "{kind:?} subtype {subtype} at {hertz} Hz: {} dB, the design {} dB",
                        db(made),
                        db(expected)
                    );
                }
            }
        }
    }

    /// A complex number, enough of one for a response.
    #[derive(Clone, Copy)]
    struct C {
        re: f64,
        im: f64,
    }

    impl C {
        fn from(re: f64) -> Self {
            Self { re, im: 0.0 }
        }
        fn from_polar(r: f64, theta: f64) -> Self {
            Self { re: r * theta.cos(), im: r * theta.sin() }
        }
        fn norm(self) -> f64 {
            self.re.hypot(self.im)
        }
    }

    impl std::ops::Add for C {
        type Output = C;
        fn add(self, o: C) -> C {
            C { re: self.re + o.re, im: self.im + o.im }
        }
    }

    impl std::ops::Sub for C {
        type Output = C;
        fn sub(self, o: C) -> C {
            C { re: self.re - o.re, im: self.im - o.im }
        }
    }

    impl std::ops::Sub<f64> for C {
        type Output = C;
        fn sub(self, o: f64) -> C {
            C { re: self.re - o, im: self.im }
        }
    }

    impl std::ops::Mul for C {
        type Output = C;
        fn mul(self, o: C) -> C {
            C { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re }
        }
    }

    impl std::ops::Mul<f64> for C {
        type Output = C;
        fn mul(self, o: f64) -> C {
            C { re: self.re * o, im: self.im * o }
        }
    }

    impl std::ops::Div for C {
        type Output = C;
        fn div(self, o: C) -> C {
            let d = o.re * o.re + o.im * o.im;
            C { re: (self.re * o.re + self.im * o.im) / d, im: (self.im * o.re - self.re * o.im) / d }
        }
    }

    /// The response of the Chamberlin filter Surge runs twice a sample, at `hertz`, worked out by
    /// solving its state equations at z rather than by running it: (low, high, band).
    fn chamberlin(f: f64, q: f64, hertz: f64) -> [f64; 3] {
        // One run: l' = l + f b; h = x - l' - q b; b' = b + f h. As s' = M s + N x, s = (b, l).
        let m = [[1.0 - f * f - f * q, -f], [f, 1.0]];
        let n = [f, 0.0];
        // Two runs with the same x: s'' = M^2 s + (M N + N) x.
        let mul = |a: [[f64; 2]; 2], b: [[f64; 2]; 2]| {
            [
                [a[0][0] * b[0][0] + a[0][1] * b[1][0], a[0][0] * b[0][1] + a[0][1] * b[1][1]],
                [a[1][0] * b[0][0] + a[1][1] * b[1][0], a[1][0] * b[0][1] + a[1][1] * b[1][1]],
            ]
        };
        let m2 = mul(m, m);
        let n2 = [m[0][0] * n[0] + m[0][1] * n[1] + n[0], m[1][0] * n[0] + m[1][1] * n[1] + n[1]];
        let z = C::from_polar(1.0, std::f64::consts::TAU * hertz / f64::from(RATE));
        // s = (z - M^2)^-1 N2 x, the state before the sample.
        let (a, b, c, d) = (z - m2[0][0], C::from(-m2[0][1]), C::from(-m2[1][0]), z - m2[1][1]);
        let det = a * d - b * c;
        let s = [(d * n2[0] - b * n2[1]) / det, (a * n2[1] - c * n2[0]) / det];
        // The second run's outputs from the state the sample begins with.
        let (b0, l0) = (s[0], s[1]);
        let l1 = l0 + b0 * f;
        let h1 = C::from(1.0) - l1 - b0 * q;
        let b1 = b0 + h1 * f;
        let l2 = l1 + b1 * f;
        let h2 = C::from(1.0) - l2 - b1 * q;
        let b2 = b1 + h2 * f;
        [l2.norm(), h2.norm(), b2.norm()]
    }

    /// The standard subtype's passes are the Chamberlin filter's response, scaled by its gain, at
    /// DC, the cutoff, and an octave past; 24 dB is the response squared.
    #[test]
    fn the_standard_passes_are_the_state_variable_filters() {
        let (cutoff, reso) = (1_000.0f32, 0.3f32);
        for four in [false, true] {
            let mut maker = Maker::default();
            coeff_svf(&mut maker, semitones_of(cutoff), reso, four, RATE);
            let (f, q, g) = (f64::from(maker.c[0]), f64::from(maker.c[1]), f64::from(maker.c[3]));
            let c = f64::from(cutoff);
            for (k, kind, probes) in [
                (0, if four { Standard::Lp24 } else { Standard::Lp12 }, [1.0, c, 2.0 * c]),
                (1, if four { Standard::Hp24 } else { Standard::Hp12 }, [20_000.0, c, 0.5 * c]),
                (2, if four { Standard::Bp24 } else { Standard::Bp12 }, [0.5 * c, c, 2.0 * c]),
            ] {
                for hertz in probes {
                    let one = chamberlin(f, q, hertz)[k];
                    // Band pass 24's coefficients are 12 dB's, as Surge's are.
                    let one = if kind == Standard::Bp24 {
                        let mut maker = Maker::default();
                        coeff_svf(&mut maker, semitones_of(cutoff), reso, false, RATE);
                        chamberlin(f64::from(maker.c[0]), f64::from(maker.c[1]), hertz)[k]
                    } else {
                        one
                    };
                    let expected = g * if four { one * one } else { one };
                    let made = gain(StandardFilter::new(kind, STANDARD), cutoff, reso, hertz);
                    assert!(
                        (db(made) - db(expected)).abs() < 0.3,
                        "{kind:?} at {hertz} Hz: {} dB, the design {} dB",
                        db(made),
                        db(expected)
                    );
                }
            }
        }
    }

    /// The low passes fall as their slopes say: an octave past a cutoff well below the top, about
    /// 12 dB down for 12 dB and 24 for 24, a decade past 40 and 80, with no resonance.
    #[test]
    fn the_low_passes_fall_at_their_slopes() {
        for subtype in [STANDARD, DRIVEN, CLEAN] {
            for (kind, decade) in [(Standard::Lp12, 40.0), (Standard::Lp24, 80.0)] {
                let filter = StandardFilter::new(kind, subtype);
                let past = db(gain(filter, 500.0, 0.0, 5_000.0)) - db(gain(filter, 500.0, 0.0, 20.0));
                assert!((past + decade).abs() < 4.0, "{kind:?} {subtype}: {past} dB a decade past");
            }
        }
    }

    /// Resonance peaks at the cutoff as Surge's maps say: the cookbook's low pass is Q = 1 / (2
    /// q2inv) at its cutoff, times the resoscale.
    #[test]
    fn resonance_peaks_as_surges_map_says() {
        let cutoff = 440.0 * libm::exp2f(5.0 / 12.0);
        let note = semitones_of(cutoff).round();
        // Past 0.7 the driven map's 1 / (2 Q) goes below 0, and it rings of itself, held by its clip.
        for reso in [0.0f32, 0.5, 0.7] {
            for subtype in [DRIVEN, CLEAN] {
                let q2inv = map_2_pole_resonance(f64::from(reso), f64::from(note), subtype);
                // Surge holds alpha below the sine for driven; at this cutoff that is far off.
                let expected = f64::from(resoscale(reso, subtype)) / (2.0 * q2inv);
                let made = gain(StandardFilter::new(Standard::Lp12, subtype), cutoff, reso, f64::from(cutoff));
                // The cookbook's peak at w0 is exactly Q only as w0 / pi grows small.
                assert!((db(made) - db(expected)).abs() < 0.5, "{subtype} at {reso}: {} vs {}", db(made), db(expected));
            }
        }
        // The standard subtype's resonance at 0.9 rings far above its level at 0.
        let ring = |reso| gain(StandardFilter::new(Standard::Lp12, STANDARD), 1_000.0, reso, 1_000.0);
        assert!(db(ring(0.9)) - db(ring(0.0)) > 12.0, "{} {}", db(ring(0.9)), db(ring(0.0)));
    }

    /// The notch is deep at its cutoff and passes far from it; the allpass is flat everywhere.
    #[test]
    fn the_notch_cuts_and_the_allpass_passes() {
        let cutoff = 440.0 * libm::exp2f(7.0 / 12.0);
        for kind in [Standard::Notch12, Standard::Notch24] {
            for subtype in [STANDARD, NOTCH_MILD] {
                let filter = StandardFilter::new(kind, subtype);
                assert!(db(gain(filter, cutoff, 0.5, f64::from(cutoff))) < -30.0, "{kind:?} {subtype}");
                assert!(db(gain(filter, cutoff, 0.5, 20.0)).abs() < 0.5);
                assert!(db(gain(filter, cutoff, 0.5, 20_000.0)).abs() < 1.0);
            }
        }
        for hertz in [20.0, 300.0, f64::from(cutoff), 5_000.0, 20_000.0] {
            let made = gain(StandardFilter::new(Standard::Allpass, 0), cutoff, 0.5, hertz);
            assert!(db(made).abs() < 0.1, "{hertz}: {}", db(made));
        }
    }

    /// The coefficients ease toward a new cutoff a fifth of the way each block, each block a line.
    #[test]
    fn the_coefficients_ease_across_blocks() {
        let mut maker = Maker::default();
        maker.from_direct([1.0; COEFFICIENTS]);
        assert_eq!(maker.dc, [0.0; COEFFICIENTS]);
        maker.from_direct([2.0; COEFFICIENTS]);
        assert!((maker.tc[0] - 1.2).abs() < 1e-6);
        assert!((maker.dc[0] - 0.2 / 64.0).abs() < 1e-7);
    }

    /// Driven hard, every pass stays bounded, and none is poisoned by a cutoff that is not a
    /// number.
    #[test]
    fn every_pass_stays_bounded_when_driven() {
        for kind in Standard::ALL {
            for subtype in 0..kind.subtypes() {
                let mut channel = Channel::new(StandardFilter::new(kind, subtype), RATE);
                let mut most = 0.0f32;
                for k in 0..20_000 {
                    let x = if (k / 50) % 2 == 0 { 4.0 } else { -4.0 };
                    let cutoff = if k == 5_000 { f32::NAN } else { 200.0 + (k % 3_000) as f32 * 3.0 };
                    let y = channel.next(x, cutoff, 1.0);
                    assert!(y.is_finite(), "{kind:?} {subtype}");
                    most = most.max(y.abs());
                }
                assert!(most < 1e3, "{kind:?} {subtype}: {most}");
            }
        }
    }
}

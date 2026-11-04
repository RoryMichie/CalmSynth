//! Surge XT's Modern oscillator, ported from Surge's ModernOscillator.cpp (GPL-3.0-or-later;
//! CREDITS.md, section 1).
//!
//! Differentiated polynomial waveforms (Välimäki's DPW): each wave is drawn as its second
//! antiderivative, a polynomial of the phase p from -1 to 1 that is continuous round the cycle, and
//! the wave is that polynomial's second difference over the last three samples' phases, which
//! smooths each corner over a sample or two and so keeps most of the aliasing out:
//!
//! ```text
//! saw      g = (p^3 - p) / 6
//! pulse    saw at p, less saw at p + 2 (1 - width)
//! square   g = p (Q p + 1) / 2              Q = 1 below the middle, -1 above
//! triangle g = (2 + t^2 (3 - 2 Q t)) / 6    t = p + 1/2 wrapped, Q its sign
//! sine     g = -(M p^4 + 2 p^3 - p) / 3     M = 1 below the middle, -1 above (a parabola pair)
//! wave     = (g(p) + g(p - dp) - 2 g(p - 2 dp)) / (4 dp^2)
//! ```
//!
//! Away from a corner the second difference of a cubic is exactly the wave at the middle of the
//! three, so Surge takes it straight; near one, and always for the sine and under sync, it takes the
//! difference. The saw, pulse, and third wave (triangle, square, or sine) are mixed after
//! differencing, each smoothed every sample. Hard sync runs a second phase at the synced rate,
//! restarting it each second turn of the first, and blends half the sample after each restart
//! towards a step from the one before. The third wave can instead be a sub, an octave down (or
//! two), not detuned by unison and, with sub skips sync, not synced. FM moves the phase: by the
//! modulator times 16 times the depth cubed.
//!
//! Each sample is made by itself, the block's targets set at its start. Where it differs from Surge:
//!
//! * The random start of each copy and the drift are drawn from a stream of its own, not the C
//!   library's `rand()`.
//! * Surge's tuning tables are not here.
//!
//! Tested below (a saw's harmonics fall as 1 / n, the pulse at half width loses its even harmonics,
//! the triangle's fall as 1 / n^2, the sub is an octave down, sync and extremes stay bounded).

use super::common::{Character, DriftLfo, Random, Unison};
use super::{BLOCK_OS, MOST_UNISON, NOTE_ZERO_HERTZ, note_to_pitch};

/// The third wave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Multitype {
    Triangle,
    Square,
    Sine,
}

/// The controls, in Surge's own units, taken once a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// Each wave's level, from -1 to 1 (Surge lets modulation reach 2 either way).
    pub saw: f32,
    pub pulse: f32,
    pub third: f32,
    /// The pulse's width, from 0 to 1.
    pub width: f32,
    /// Semitones.
    pub sync: f32,
    /// Semitones, or sixteenths of a hertz where absolute.
    pub detune: f32,
    pub drift: f32,
    pub fm_depth: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self { saw: 0.5, pulse: 0.0, third: 0.0, width: 0.5, sync: 0.0, detune: 0.2, drift: 0.0, fm_depth: 0.0 }
    }
}

impl Controls {
    fn finite(self) -> Self {
        let d = Self::default();
        let pick = |x: f32, rest: f32| if x.is_finite() { x } else { rest };
        Self {
            saw: pick(self.saw, d.saw),
            pulse: pick(self.pulse, d.pulse),
            third: pick(self.third, d.third),
            width: pick(self.width, d.width),
            sync: pick(self.sync, d.sync).clamp(0.0, 1e3),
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
    pub retrigger: bool,
    pub character: Character,
    pub multitype: Multitype,
    /// The third wave as a sub, Surge's `mo_subone`; two octaves down, `mo_subdowntwo`; not synced,
    /// `mo_subskipsync`.
    pub sub: bool,
    pub sub_two_down: bool,
    pub sub_skips_sync: bool,
    /// Whether each wave is on, Surge's not deactivated.
    pub saw_on: bool,
    pub pulse_on: bool,
    pub third_on: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            voices: 1,
            absolute: false,
            stereo: false,
            retrigger: false,
            character: Character::Neutral,
            multitype: Multitype::Triangle,
            sub: false,
            sub_two_down: false,
            sub_skips_sync: false,
            saw_on: true,
            pulse_on: true,
            third_on: true,
        }
    }
}

const ONE_OVER_SIX: f64 = 1.0 / 6.0;

#[inline]
fn saw_gen(p01: f64) -> f64 {
    let p = (p01 - 0.5) * 2.0;
    (p * p * p - p) * ONE_OVER_SIX
}

/// The saw at phase `p` with step `dp`, Surge's `dpwSawComp`.
#[inline]
fn saw_comp(p: f64, dp: f64, numeric: bool) -> f64 {
    if !numeric && p >= 3.0 * dp {
        let pc = p - dp;
        return (pc - 0.5) * 2.0;
    }
    let mut p1 = p - dp;
    p1 += f64::from(u8::from(p1 < 0.0));
    let mut p2 = p - 2.0 * dp;
    p2 += f64::from(u8::from(p2 < 0.0));
    (saw_gen(p) + saw_gen(p2) - 2.0 * saw_gen(p1)) * (0.25 / (dp * dp))
}

/// The third wave's generator at phase `p` from -1 to 1.
#[inline]
fn multi_gen(multitype: Multitype, p: f64) -> f64 {
    let p3 = p * p * p;
    match multitype {
        Multitype::Square => {
            let q = if p < 0.0 { 1.0 } else { -1.0 };
            p * (q * p + 1.0) * 0.5
        }
        Multitype::Sine => {
            let modpos = if p < 0.0 { 1.0 } else { -1.0 };
            -(modpos * p3 * p + 2.0 * p3 - p) * (1.0 / 3.0)
        }
        Multitype::Triangle => {
            let mut tp = p + 0.5;
            if tp > 1.0 {
                tp -= 2.0;
            }
            let q = if tp < 0.0 { -1.0 } else { 1.0 };
            (2.0 + tp * tp * (3.0 - 2.0 * q * tp)) * ONE_OVER_SIX
        }
    }
}

/// The third wave at phase `p` with step `dp`, Surge's `dpwMultiComp`.
#[inline]
fn multi_comp(multitype: Multitype, p: f64, dp: f64, force: bool) -> f64 {
    let mut numeric = force || multitype == Multitype::Sine;
    if !numeric {
        numeric = match multitype {
            Multitype::Square => p < 3.0 * dp || (p - 0.5).abs() < 3.0 * dp,
            Multitype::Triangle => (p - 0.25).abs() < 3.0 * dp || (p - 0.75).abs() < 3.0 * dp,
            Multitype::Sine => true,
        };
    }
    if !numeric {
        let mut pc = p - dp;
        pc += f64::from(u8::from(pc < 0.0));
        let x = (pc - 0.5) * 2.0;
        return match multitype {
            Multitype::Square => {
                if x < 0.0 {
                    1.0
                } else {
                    -1.0
                }
            }
            _ => {
                let mut tp = x + 0.5;
                if tp > 1.0 {
                    tp -= 2.0;
                }
                let q = if tp < 0.0 { -1.0 } else { 1.0 };
                1.0 - 2.0 * q * tp
            }
        };
    }
    let mut ph1 = p - dp;
    ph1 += f64::from(u8::from(ph1 < 0.0));
    let mut ph2 = p - 2.0 * dp;
    ph2 += f64::from(u8::from(ph2 < 0.0));
    let g = [p, ph1, ph2].map(|ph| multi_gen(multitype, (ph - 0.5) * 2.0));
    (g[0] + g[2] - 2.0 * g[1]) * (0.25 / (dp * dp))
}

/// Surge's lag in doubles, `lag<double, true>`: its first target taken at once.
#[derive(Clone, Copy, Debug)]
struct Lag64 {
    v: f64,
    target: f64,
    rate: f64,
    first: bool,
}

impl Lag64 {
    fn new(rate: f64) -> Self {
        Self { v: 0.0, target: 0.0, rate, first: true }
    }

    fn set(&mut self, target: f64) {
        self.target = target;
        if self.first {
            self.v = target;
            self.first = false;
        }
    }

    fn process(&mut self) {
        self.v = self.v * (1.0 - self.rate) + self.target * self.rate;
    }
}

/// Surge's line across a block in doubles, `lipol_os<double, true>`: from the last target to the
/// new one, moved after each sample.
#[derive(Clone, Copy, Debug, Default)]
struct Line64 {
    v: f64,
    new_v: f64,
    dv: f64,
    started: bool,
}

impl Line64 {
    fn set(&mut self, f: f64) {
        self.v = self.new_v;
        self.new_v = f;
        if !self.started {
            self.v = f;
            self.started = true;
        }
        self.dv = (self.new_v - self.v) * (1.0 / BLOCK_OS as f64);
    }

    fn process(&mut self) {
        self.v += self.dv;
    }
}

/// One Modern oscillator: one of Surge's voices, with its unison copies.
#[derive(Clone, Debug)]
pub struct Modern {
    setup: Setup,
    rate_os_inv: f64,
    character: (f64, f64, f64),
    filtered: bool,
    at: usize,

    sawmix: Lag64,
    trimix: Lag64,
    sqrmix: Lag64,
    pwidth: Lag64,
    sync: Lag64,
    fmdepth: Lag64,
    dpbase: [Line64; MOST_UNISON],
    dspbase: [Line64; MOST_UNISON],
    subdpbase: Line64,
    subdspbase: Line64,

    phase: [f64; MOST_UNISON],
    sphase: [f64; MOST_UNISON],
    sprior: [f64; MOST_UNISON],
    sturn_frac: [f64; MOST_UNISON],
    sturn_val: [f64; MOST_UNISON],
    sreset: [bool; MOST_UNISON],
    subphase: f64,
    subsphase: f64,
    unison_offsets: [f64; MOST_UNISON],
    mix_l: [f64; MOST_UNISON],
    mix_r: [f64; MOST_UNISON],
    drift_lfo: [DriftLfo; MOST_UNISON],
    /// The character filter's last input and output, each side.
    prior_x: [f32; 2],
    prior_y: [f64; 2],

    /// How many copies this block runs, and whether sync is on.
    block_voices: usize,
    sync_active: bool,
    random: Random,
}

impl Modern {
    pub fn new(setup: Setup, rate: f64, seed: u64) -> Self {
        let voices = setup.voices.clamp(1, MOST_UNISON);
        let filt = {
            let f = 1.0 - 2.0 * 5000.0 / rate;
            f * f
        };
        let (character, filtered) = match setup.character {
            Character::Warm => ((1.0 - filt, 0.0, filt), true),
            Character::Neutral => ((1.0, 0.0, 0.0), false),
            Character::Bright => {
                let a0 = 1.0 / (1.0 - filt);
                ((a0, -filt * a0, 0.0), true)
            }
        };
        Self {
            setup: Setup { voices, ..setup },
            rate_os_inv: 1.0 / (2.0 * rate),
            character,
            filtered,
            at: 0,
            sawmix: Lag64::new(0.004),
            trimix: Lag64::new(0.004),
            sqrmix: Lag64::new(0.004),
            pwidth: Lag64::new(0.001),
            sync: Lag64::new(0.001 * BLOCK_OS as f64),
            fmdepth: Lag64::new(0.004),
            dpbase: [Line64::default(); MOST_UNISON],
            dspbase: [Line64::default(); MOST_UNISON],
            subdpbase: Line64::default(),
            subdspbase: Line64::default(),
            phase: [0.0; MOST_UNISON],
            sphase: [0.0; MOST_UNISON],
            sprior: [0.0; MOST_UNISON],
            sturn_frac: [0.0; MOST_UNISON],
            sturn_val: [0.0; MOST_UNISON],
            sreset: [false; MOST_UNISON],
            subphase: 0.0,
            subsphase: 0.0,
            unison_offsets: [0.0; MOST_UNISON],
            mix_l: [1.0; MOST_UNISON],
            mix_r: [1.0; MOST_UNISON],
            drift_lfo: [DriftLfo::default(); MOST_UNISON],
            prior_x: [0.0; 2],
            prior_y: [0.0; 2],
            block_voices: voices,
            sync_active: false,
            random: Random::new(seed),
        }
    }

    #[inline]
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    fn dphase(&self, note: f32) -> f64 {
        NOTE_ZERO_HERTZ * note_to_pitch(note) as f64 * self.rate_os_inv
    }

    fn dphase_offset(&self, note: f32, offset: f32) -> f64 {
        (NOTE_ZERO_HERTZ * note_to_pitch(note) as f64 + offset as f64).max(1.0) * self.rate_os_inv
    }

    /// The voice begun at `pitch`: Surge's `init`.
    pub fn init(&mut self, pitch: f32) {
        let pitch = if pitch.is_finite() { pitch } else { 60.0 };
        let fresh = Self::new(self.setup, 0.5 / self.rate_os_inv, 0);
        let random = self.random;
        *self = Self { random, ..fresh };
        let voices = self.setup.voices;
        let unison = Unison::new(voices);
        let attenuation = 1.0 / (voices as f64).sqrt();
        for u in 0..voices {
            self.unison_offsets[u] = unison.detune_bias() as f64 * u as f64 + unison.detune_offset() as f64;
            let (l, r) = unison.pan(u);
            self.mix_l[u] = l as f64 * attenuation;
            self.mix_r[u] = r as f64 * attenuation;
            self.phase[u] = if self.setup.retrigger { self.dphase(pitch) } else { self.random.unit() as f64 };
            self.sphase[u] = self.phase[u];
            self.drift_lfo[u].init(false, &mut self.random);
        }
    }

    /// The block begins at `pitch` with `controls`.
    pub fn begin_block(&mut self, pitch: f32, controls: Controls) {
        let c = controls.finite();
        let s = self.setup;
        let pitch = if pitch.is_finite() { pitch } else { 60.0 };
        let need_saw = s.saw_on || s.pulse_on;
        let submul = if s.sub { if s.sub_two_down { 0.25 } else { 0.5 } } else { 1.0 };
        self.block_voices = if s.sub && !need_saw { 1 } else { s.voices };

        self.sync.set(c.sync.max(0.0) as f64);
        let (mut ud, mut abs_off) = (c.detune, 0.0f32);
        if s.absolute {
            abs_off = ud * 16.0;
            ud = 0.0;
        }
        for u in 0..self.block_voices {
            let lfodetune = c.drift * self.drift_lfo[u].next(&mut self.random);
            let offset = self.unison_offsets[u] as f32;
            let note = pitch + lfodetune + ud * offset;
            let dp = self.dphase_offset(note, abs_off * offset).min(0.5);
            let dsp = self.dphase_offset(note + self.sync.v as f32, abs_off * offset).min(0.5);
            self.dpbase[u].set(dp);
            self.dspbase[u].set(dsp);
        }
        let subdt = c.drift * self.drift_lfo[0].val();
        let sub_dp = (self.dphase(pitch + subdt) * submul).min(0.5);
        let sub_dsp = (self.dphase(pitch + subdt + self.sync.v as f32) * submul).min(0.5);
        self.subdpbase.set(sub_dp);
        self.subdspbase.set(sub_dsp);
        self.sync.process();

        let on = |b: bool| f64::from(u8::from(b));
        self.sawmix.set(on(s.saw_on) * 0.5 * c.saw.clamp(-2.0, 2.0) as f64);
        self.sqrmix.set(on(s.pulse_on) * 0.5 * c.pulse.clamp(-2.0, 2.0) as f64);
        self.trimix.set(on(s.third_on) * 0.5 * c.third.clamp(-2.0, 2.0) as f64);
        self.pwidth.set(2.0 * (1.0 - c.width).clamp(0.01, 0.99) as f64);
        let fd = c.fm_depth as f64;
        self.fmdepth.set(16.0 * fd * fd * fd);
        self.sync_active = self.sync.v > 1e-4;
    }

    /// The next sample at twice the host's rate, left and right, with `fm` the modulator's sample.
    #[inline]
    pub fn next(&mut self, fm: f32) -> [f32; 2] {
        let s = self.setup;
        let fm = if fm.is_finite() { fm } else { 0.0 };
        let (mut v_l, mut v_r) = (0.0f64, 0.0f64);
        let fm_shift = self.fmdepth.v * fm as f64;
        let pw_half = self.pwidth.v * 0.5;
        let sub_here = s.sub;
        let third = !sub_here && s.third_on;

        for u in 0..self.block_voices {
            let dp = self.dpbase[u].v;
            let dsp = self.dspbase[u].v;
            let mut pfm = self.sphase[u] + fm_shift;
            if pfm > 1.0 {
                pfm -= pfm.floor();
            } else if pfm < 0.0 {
                pfm += -pfm.ceil() + 1.0;
            }

            let mut res = if self.sync_active {
                let denom = 0.25 / (dsp * dsp);
                let phs = [
                    pfm,
                    pfm - dsp + f64::from(u8::from(pfm < dsp)),
                    pfm - 2.0 * dsp + f64::from(u8::from(pfm < 2.0 * dsp)),
                ];
                let (mut sb, mut ob, mut tb) = ([0.0f64; 3], [0.0f64; 3], [0.0f64; 3]);
                for k in 0..3 {
                    let p = (phs[k] - 0.5) * 2.0;
                    sb[k] = (p * p * p - p) * ONE_OVER_SIX;
                    let mut pwp = p + self.pwidth.v;
                    if pwp > 1.0 {
                        pwp -= 2.0;
                    }
                    ob[k] = (pwp * pwp * pwp - pwp) * ONE_OVER_SIX;
                    tb[k] = if third { multi_gen(s.multitype, p) } else { 0.0 };
                }
                let saw = sb[0] + sb[2] - 2.0 * sb[1];
                let sawoff = ob[0] + ob[2] - 2.0 * ob[1];
                let tri = tb[0] + tb[2] - 2.0 * tb[1];
                let sqr = sawoff - saw;
                (self.sawmix.v * saw + self.trimix.v * tri + self.sqrmix.v * sqr) * denom
            } else {
                let sawv = saw_comp(pfm, dsp, false);
                let mut poff = pfm + pw_half;
                if poff >= 1.0 {
                    poff -= 1.0;
                }
                let sqrv = saw_comp(poff, dsp, false) - sawv;
                let triv = if third { multi_comp(s.multitype, pfm, dsp, false) } else { 0.0 };
                self.sawmix.v * sawv + self.trimix.v * triv + self.sqrmix.v * sqrv
            };

            res = res * (1.0 - self.sturn_frac[u]) + self.sturn_frac[u] * self.sturn_val[u];
            v_l += res * self.mix_l[u];
            v_r += res * self.mix_r[u];

            self.phase[u] += dp;
            self.sphase[u] += dsp;
            self.sturn_frac[u] = 0.0;
            if self.phase[u] > 1.0 {
                self.phase[u] -= 1.0;
                if self.sreset[u] {
                    self.sphase[u] = self.phase[u] * dsp / dp;
                    self.sphase[u] -= self.sphase[u].floor();
                    if self.sync.v > 1e-4 {
                        self.sturn_frac[u] = 0.5;
                    }
                    self.sturn_val[u] = res + (self.sprior[u] - res) * dsp;
                }
                self.sreset[u] = !self.sreset[u];
            }
            self.sprior[u] = res;
            if self.sphase[u] > 1.0 {
                self.sphase[u] -= 1.0;
            }
            self.dpbase[u].process();
            self.dspbase[u].process();
        }

        if sub_here && s.third_on {
            let dp = self.subdpbase.v;
            let dsp = if s.sub_skips_sync { dp } else { self.subdspbase.v };
            let mut sub_p = self.subsphase + fm_shift;
            sub_p -= sub_p.floor();
            let sub = multi_comp(s.multitype, sub_p, dsp, self.sync_active);
            v_l += self.trimix.v * sub;
            v_r += self.trimix.v * sub;
            self.subphase += dp;
            self.subsphase += dsp;
            if self.subphase > 1.0 {
                self.subphase -= self.subphase.floor();
                self.subsphase = self.subphase * dsp / dp;
            }
            if self.subsphase > 1.0 {
                self.subsphase -= self.subsphase.floor();
            }
        }

        let mut out = [v_l as f32, v_r as f32];
        if !s.stereo {
            out[0] = 0.5 * (out[0] + out[1]);
        }
        if self.filtered {
            let (b0, b1, a1) = self.character;
            let sides = if s.stereo { 2 } else { 1 };
            for side in 0..sides {
                let y = a1 * self.prior_y[side] + b0 * out[side] as f64 + b1 * self.prior_x[side] as f64;
                self.prior_y[side] = y;
                self.prior_x[side] = out[side];
                out[side] = y as f32;
            }
        }

        for lag in [&mut self.sawmix, &mut self.trimix, &mut self.sqrmix, &mut self.pwidth, &mut self.fmdepth] {
            lag.process();
        }
        self.subdpbase.process();
        self.subdspbase.process();
        self.at += 1;
        if self.at == BLOCK_OS {
            self.at = 0;
        }
        if s.stereo { out } else { [out[0], out[0]] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surge::note_of;

    const RATE: f64 = 48_000.0;

    fn run(setup: Setup, controls: Controls, note: f32, n: usize) -> Vec<f32> {
        let mut osc = Modern::new(setup, RATE, 1);
        osc.init(note);
        (0..n)
            .map(|_| {
                if osc.at_block_start() {
                    osc.begin_block(note, controls);
                }
                osc.next(0.0)[0]
            })
            .skip(n / 2)
            .collect()
    }

    fn level(x: &[f32], hertz: f64) -> f64 {
        let (mut s, mut c) = (0.0, 0.0);
        for (k, &v) in x.iter().enumerate() {
            let w = std::f64::consts::TAU * hertz * k as f64 / (2.0 * RATE);
            s += v as f64 * w.sin();
            c += v as f64 * w.cos();
        }
        2.0 * (s * s + c * c).sqrt() / x.len() as f64
    }

    #[test]
    fn the_default_is_a_saw() {
        let made = run(Setup { retrigger: true, ..Setup::default() }, Controls::default(), note_of(440.0), 96_000);
        let first = level(&made, 440.0);
        assert!((first - 0.25 * 2.0 / std::f64::consts::PI).abs() < 0.01, "{first}");
        for n in 2..6 {
            let ratio = level(&made, 440.0 * n as f64) / first;
            assert!((ratio - 1.0 / n as f64).abs() < 0.03, "harmonic {n}: {ratio}");
        }
    }

    #[test]
    fn a_pulse_at_half_width_is_a_square() {
        let controls = Controls { saw: 0.0, pulse: 1.0, ..Controls::default() };
        let made = run(Setup { retrigger: true, ..Setup::default() }, controls, note_of(440.0), 96_000);
        let first = level(&made, 440.0);
        assert!(first > 0.3, "{first}");
        assert!(level(&made, 880.0) < 0.01 * first);
        assert!((level(&made, 1320.0) / first - 1.0 / 3.0).abs() < 0.03);
    }

    #[test]
    fn the_triangle_falls_as_one_over_n_squared() {
        let controls = Controls { saw: 0.0, third: 1.0, ..Controls::default() };
        let made = run(Setup { retrigger: true, ..Setup::default() }, controls, note_of(440.0), 96_000);
        let first = level(&made, 440.0);
        assert!(first > 0.3, "{first}");
        assert!(level(&made, 880.0) < 0.01 * first);
        assert!((level(&made, 1320.0) / first - 1.0 / 9.0).abs() < 0.02);
    }

    #[test]
    fn the_sub_is_an_octave_down() {
        let controls = Controls { saw: 0.0, third: 1.0, ..Controls::default() };
        let setup = Setup { retrigger: true, sub: true, multitype: Multitype::Sine, ..Setup::default() };
        let made = run(setup, controls, note_of(440.0), 96_000);
        assert!(level(&made, 220.0) > 0.3);
        assert!(level(&made, 440.0) < 0.05);
    }

    #[test]
    fn sync_unison_and_extremes_stay_bounded() {
        for multitype in [Multitype::Triangle, Multitype::Square, Multitype::Sine] {
            for (note, sync) in [(0.0, 60.0), (100.0, 30.0), (148.0, 0.0), (-20.0, 12.0)] {
                let setup = Setup { voices: 4, stereo: true, multitype, ..Setup::default() };
                let controls = Controls { sync, pulse: 0.5, third: 0.5, width: 0.1, ..Controls::default() };
                let made = run(setup, controls, note, 20_000);
                assert!(made.iter().all(|s| s.is_finite() && s.abs() < 8.0), "note {note} sync {sync}");
            }
        }
    }
}

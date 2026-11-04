//! Surge XT's String oscillator, ported from Surge's StringOscillator.cpp (GPL-3.0-or-later;
//! CREDITS.md, section 1), with sst-basic-blocks' SSESincDelayLine and the order-6 steep
//! halfband of sst-filters' HalfRateFilter.
//!
//! Two Karplus-Strong strings: two delay lines, each as long as a period of its string, filled
//! at the note's start by an exciter and then fed back on themselves through a tone filter. The
//! second string is detuned from the first, and the output is a mix of the two read heads,
//! softly clipped:
//!
//! ```text
//! per string t:  val = line_t.read(period_t * fm_bend)            (sinc, linear, or ZOH)
//!                val = val * level          (burst exciters: the burst is all in the prefill)
//!                val = val + level * exciter (constant exciters: excited all the time)
//!                fb  = clamp(val (+ level * audio in, for Audio In), -1, 1)
//!                line_t.write(tone_filter(fb) * feedback_t)
//! out = val_1 + balance01 (val_2 - val_1);   out = out (1.5 - 0.5 out^2)
//! ```
//!
//! The tone filter is a low pass where the stiffness is below 0 and a high pass above, Surge's
//! biquads at a Q of 0.707, their cutoffs fixed or following the note. Each decay sets its
//! string's feedback, 0.85 to 0.95 over the first fifth and 0.95 to 1 over the rest, its sign
//! following the decay's below 0 (Surge's extended range). The FM input bends both strings'
//! periods by exp(3 depth fm), as Surge's fastexp has it.
//!
//! Surge runs it at twice the host's rate, its controls taken once every 64 of those samples,
//! and, with 2x oversampling on, at four times the host's rate inside, brought down to twice it
//! by an order-6 steep halfband before Surge's own. Here each sample is made by itself, the
//! block's controls latched at its start, so nothing is late.
//!
//! Where it differs from Surge:
//!
//! * Its noise, random start phases, and drift are drawn from a stream of the oscillator's own,
//!   not `std::minstd_rand` through `uniform_real_distribution` and the C library's `rand()`, so
//!   the noise is a different noise of the same kind.
//! * Surge's Scene A exciter (scene B's oscillator excited by scene A's sound) is not here; its
//!   Audio In is, from the module's own audio input.
//! * With 2x oversampling Surge reads its FM source at the inner sample's index, running past
//!   the end of the 64-sample block into whatever memory follows; here each pair of inner
//!   samples reads the FM sample they fall in, as the Audio In already is in Surge.
//! * Surge's tuning tables are not here.
//!
//! Kept as Surge has them, though they look like slips: the tone filters' cutoffs are worked out
//! at the host's rate and then multiplied by 2 (and by 2 again with 2x oversampling), so they
//! sit two (or four) times higher than the formula says; the prefill takes the high pass where
//! the stiffness is exactly 0 while the strings after take the low pass; string 2 never drifts,
//! though its drift is drawn; and a period longer than the delay line (a very low note with 2x
//! oversampling) wraps around it.
//!
//! Tested below: the string sounds at its note, the decay sets how long it rings, the delay
//! line's sinc read delays by the asked delay, the halfband's rejection, and every exciter,
//! interpolation, and oversampling bounded at extreme controls; and in testing/tests/surge.rs.

use super::BLOCK_OS;
use super::NOTE_ZERO_HERTZ;
use super::blocks::SurgeBiquad;
use super::common::{Character, DriftLfo, Lag, Random};
use super::tables::{FIR_M, FIR_N, sinc};
use super::{note_to_pitch, note_to_pitch_inv};

use std::f64::consts::PI;

/// Samples in each delay line, Surge's 16384.
pub const COMB: usize = 16384;

/// Surge's exciters, in its menu's order (its Scene A, last in Surge's menu, is not here).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exciter {
    BurstNoise,
    BurstPinkNoise,
    BurstSine,
    BurstTriangle,
    BurstRamp,
    BurstSquare,
    BurstSweep,
    ConstantNoise,
    ConstantPinkNoise,
    ConstantSine,
    ConstantTriangle,
    ConstantRamp,
    ConstantSquare,
    ConstantSweep,
    AudioIn,
}

/// Every exciter, in Surge's order.
pub const EXCITERS: [Exciter; 15] = [
    Exciter::BurstNoise,
    Exciter::BurstPinkNoise,
    Exciter::BurstSine,
    Exciter::BurstTriangle,
    Exciter::BurstRamp,
    Exciter::BurstSquare,
    Exciter::BurstSweep,
    Exciter::ConstantNoise,
    Exciter::ConstantPinkNoise,
    Exciter::ConstantSine,
    Exciter::ConstantTriangle,
    Exciter::ConstantRamp,
    Exciter::ConstantSquare,
    Exciter::ConstantSweep,
    Exciter::AudioIn,
];

impl Exciter {
    /// Excited all the time, rather than once before the note.
    pub fn constant(self) -> bool {
        self as usize >= Exciter::ConstantNoise as usize
    }
}

/// How the delay lines are read between samples: Surge's interpolation deform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interpolation {
    Sinc,
    Linear,
    Zoh,
}

/// The controls, as Surge takes them once a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// From 0 to 1: Surge's Exciter Level.
    pub exciter_level: f32,
    /// From -1 to 1: Surge's String 1 Decay and String 2 Decay, as the extended range has them
    /// (where not extended, Surge's 0 to 1 is the same).
    pub decay1: f32,
    pub decay2: f32,
    /// String 2's detune: semitones, or hertz where absolute.
    pub detune: f32,
    /// From -1 to 1: Surge's String Balance.
    pub balance: f32,
    /// From -1 to 1: Surge's Stiffness.
    pub stiffness: f32,
    pub drift: f32,
    /// Surge's FM depth as a gain, 0 to 16.
    pub fm_depth: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            exciter_level: 1.0,
            decay1: 0.95,
            decay2: 0.95,
            detune: 0.1,
            balance: 0.0,
            stiffness: 0.0,
            drift: 0.0,
            fm_depth: 0.0,
        }
    }
}

impl Controls {
    fn finite(self) -> Self {
        let pick = |x: f32, limit: f32| if x.is_finite() { x.clamp(-limit, limit) } else { 0.0 };
        Self {
            exciter_level: pick(self.exciter_level, 1.0),
            decay1: pick(self.decay1, 1.0),
            decay2: pick(self.decay2, 1.0),
            detune: pick(self.detune, 1e4),
            balance: pick(self.balance, 1.0),
            stiffness: pick(self.stiffness, 1.0),
            drift: pick(self.drift, 1e3),
            fm_depth: pick(self.fm_depth, 1e3),
        }
    }
}

/// What is set when the oscillator is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    pub exciter: Exciter,
    /// Surge's 2x oversampling deform: the strings run at four times the host's rate.
    pub two_x: bool,
    pub interpolation: Interpolation,
    /// The tone filter's cutoff follows the note (Surge's "key track") rather than being fixed.
    pub key_track: bool,
    /// The pitch corrected for the tone filter's pull (Surge's "compensate").
    pub compensate: bool,
    /// String 2's detune in hertz rather than semitones.
    pub absolute: bool,
    pub character: Character,
    pub retrigger: bool,
}

impl Default for Setup {
    /// Surge's defaults: burst noise, 1x, sinc, a fixed filter, uncompensated.
    fn default() -> Self {
        Self {
            exciter: Exciter::BurstNoise,
            two_x: false,
            interpolation: Interpolation::Sinc,
            key_track: false,
            compensate: false,
            absolute: false,
            character: Character::Neutral,
            retrigger: false,
        }
    }
}

/// sst-basic-blocks' fastexp, a Padé approximant good from -6 to 4.
#[inline]
fn fastexp(x: f32) -> f32 {
    let numerator = 1680.0 + x * (840.0 + x * (180.0 + x * (20.0 + x)));
    let denominator = 1680.0 + x * (-840.0 + x * (180.0 + x * (-20.0 + x)));
    numerator / denominator
}

/// sst-basic-blocks' SSESincDelayLine: a power-of-two ring with its first 12 samples copied past
/// its end so that the 12-tap sinc never wraps.
#[derive(Clone, Debug)]
struct SincDelay {
    buffer: Box<[f32]>,
    wp: usize,
}

impl SincDelay {
    fn new() -> Self {
        Self { buffer: vec![0.0; COMB + FIR_N].into_boxed_slice(), wp: 0 }
    }

    fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.wp = 0;
    }

    #[inline]
    fn write(&mut self, f: f32) {
        self.buffer[self.wp] = f;
        if self.wp < FIR_N {
            self.buffer[self.wp + COMB] = f;
        }
        self.wp = (self.wp + 1) & (COMB - 1);
    }

    /// Read `delay` samples back through Surge's windowed sinc, summed as its four lanes are.
    #[inline]
    fn read(&self, delay: f32) -> f32 {
        let i_delay = delay as i32;
        let frac = delay - i_delay as f32;
        let offset = ((1.0 - frac) * FIR_M as f32) as usize * FIR_N * 2;
        let rp = ((self.wp as i32 - i_delay - (FIR_N as i32 >> 1)) & (COMB as i32 - 1)) as usize;
        let table = &sinc().table;
        let b = &self.buffer[rp..rp + FIR_N];
        let t = &table[offset..offset + FIR_N];
        let mut o = [0.0f32; 4];
        for (j, lane) in o.iter_mut().enumerate() {
            *lane = b[j] * t[j];
            *lane += b[j + 4] * t[j + 4];
            *lane += b[j + 8] * t[j + 8];
        }
        (o[0] + o[2]) + (o[1] + o[3])
    }

    #[inline]
    fn read_linear(&self, delay: f32) -> f32 {
        let i_delay = delay as i32;
        let frac = delay - i_delay as f32;
        let rp = ((self.wp as i32 - i_delay) & (COMB as i32 - 1)) as usize;
        let rpp = if rp == 0 { COMB - 1 } else { rp - 1 };
        self.buffer[rp] * (1.0 - frac) + self.buffer[rpp] * frac
    }

    #[inline]
    fn read_zoh(&self, delay: f32) -> f32 {
        let i_delay = delay as i32;
        let rp = ((self.wp as i32 - i_delay) & (COMB as i32 - 1)) as usize;
        let rpp = if rp == 0 { COMB - 1 } else { rp - 1 };
        self.buffer[rpp]
    }
}

/// sst-filters' steep coefficients of order 6 (51 dB of rejection, a transition band of 0.01),
/// interleaved: even ones path 0, odd ones path 1.
const HALFBAND_6: [f32; 6] = [0.127_141_41, 0.400_567_9, 0.652_824_6, 0.820_416_4, 0.917_694_3, 0.976_311_45];

/// sst-filters' HalfRateFilter(6, steep) going down, one channel: the same polyphase allpasses as
/// calmsynth_dsp::oversample's halfband, with fewer of them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Halfband6 {
    x: [f32; 6],
    y: [f32; 6],
}

impl Halfband6 {
    #[inline]
    fn down(&mut self, earlier: f32, later: f32) -> f32 {
        let (mut path0, mut path1) = (later, earlier);
        for (i, &c) in HALFBAND_6.iter().enumerate() {
            let s = if i % 2 == 0 { &mut path0 } else { &mut path1 };
            let y = (*s - self.y[i]) * c + self.x[i];
            self.x[i] = *s;
            self.y[i] = y;
            *s = y;
        }
        0.5 * (path0 + path1)
    }
}

/// A decay, -1 to 1, as its string's feedback.
#[inline]
fn feedback_of(decay: f32) -> f32 {
    let decay = decay.clamp(-1.0, 1.0);
    let (abs, sign) = (decay.abs(), if decay < 0.0 { -1.0 } else { 1.0 });
    if abs < 0.2 { sign * (0.85 + 0.5 * abs) } else { sign * (0.9375 + 0.0625 * abs) }
}

/// One String oscillator, one voice of Surge's.
#[derive(Clone, Debug)]
pub struct SxtString {
    setup: Setup,
    rate: f64,
    rate_os: f64,
    os: usize,
    lines: [SincDelay; 2],
    phase: [f32; 2],
    dp: [f64; 2],
    examp: Lag,
    tap: [Lag; 2],
    t2level: Lag,
    feedback: [Lag; 2],
    tone: Lag,
    fmdepth: Lag,
    drift: [DriftLfo; 2],
    lp: SurgeBiquad,
    hp: SurgeBiquad,
    noise_lp: SurgeBiquad,
    halfband: Halfband6,
    dust: [[f32; 2 * BLOCK_OS]; 2],
    character: (f32, f32, f32),
    character_on: bool,
    char_x: f32,
    char_y: f32,
    char_started: bool,
    at: usize,
    random: Random,
}

impl SxtString {
    /// Bytes it allocates: its two delay lines.
    pub const MEMORY: usize = 2 * (COMB + FIR_N) * size_of::<f32>();

    /// An oscillator at `rate`, the host's, drawing what is random from `seed`.
    pub fn new(setup: Setup, rate: f64, seed: u64) -> Self {
        sinc();
        Self {
            setup,
            rate,
            rate_os: 2.0 * rate,
            os: if setup.two_x { 2 } else { 1 },
            lines: [SincDelay::new(), SincDelay::new()],
            phase: [0.0; 2],
            dp: [0.0; 2],
            examp: Lag::new(0.004),
            tap: [Lag::new(0.004); 2],
            t2level: Lag::new(0.004),
            feedback: [Lag::new(0.004); 2],
            tone: Lag::new(0.004),
            fmdepth: Lag::new(0.004),
            drift: [DriftLfo::default(); 2],
            lp: SurgeBiquad::default(),
            hp: SurgeBiquad::default(),
            noise_lp: SurgeBiquad::default(),
            halfband: Halfband6::default(),
            dust: [[0.0; 2 * BLOCK_OS]; 2],
            character: setup.character.coefficients(rate),
            character_on: setup.character != Character::Neutral,
            char_x: 0.0,
            char_y: 0.0,
            char_started: false,
            at: 0,
            random: Random::new(seed),
        }
    }

    #[inline]
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    /// The biquad's calc_omega: a note's frequency, 440 * 2^scfreq, in radians a sample at the
    /// host's rate.
    fn calc_omega(&self, scfreq: f64) -> f64 {
        2.0 * PI * 440.0 * f64::from(note_to_pitch((12.0 * scfreq) as f32)) / self.rate
    }

    /// A period in samples at twice the host's rate of `note`, at least `least`, held inside the
    /// delay line.
    fn period(&self, note: f32, least: f64) -> f64 {
        (self.rate_os / NOTE_ZERO_HERTZ * f64::from(note_to_pitch_inv(note))).max(least).min((COMB - 100) as f64)
    }

    /// String 2's period and phase step for `pitch` plus `adjust`, detuned by `detune`.
    fn second(&self, pitch: f32, adjust: f32, detune: f32) -> (f64, f64) {
        if self.setup.absolute {
            let pitch2 = (pitch + adjust).min(148.0);
            let frequency = (NOTE_ZERO_HERTZ * f64::from(note_to_pitch(pitch2)) + f64::from(detune)).max(10.0);
            ((self.rate_os / frequency).max(1.0).min((COMB - 100) as f64), frequency / self.rate_os)
        } else {
            let pitch2 = (pitch + detune + adjust).min(148.0);
            (self.period(pitch2, 1.0), NOTE_ZERO_HERTZ * f64::from(note_to_pitch(pitch2)) / self.rate_os)
        }
    }

    /// Surge's pitchAdjustmentForStiffness: the tuning that undoes the tone filter's pull, as
    /// Surge measured it with a tuner, where compensated.
    fn pitch_adjustment(&self, stiffness: f32) -> f32 {
        if !self.setup.compensate {
            return 0.0;
        }
        let tv = stiffness.clamp(-1.0, 1.0);
        const DOWN: [f32; 5] = [-0.059_120_2, -0.122_405, -0.225_738, -0.406_056, -0.759_024_3];
        const UP: [f32; 5] = [0.027_520_47, 0.090_260_62, 0.31, 0.615, 0.87];
        let (table, fidx) =
            if tv < 0.0 { (&DOWN, (-4.0 * tv).clamp(0.0, 4.0)) } else { (&UP, (4.0 * tv).clamp(0.0, 4.0)) };
        let idx = (fidx as i32).clamp(0, 3) as usize;
        let frac = fidx - idx as f32;
        -(table[idx] * (1.0 - frac) + table[idx + 1] * frac)
    }

    /// Surge's configureLpAndHpFromTone.
    fn configure(&mut self, pitch: f32, stiffness: f32) {
        self.tone.set(stiffness.clamp(-1.0, 1.0));
        let tv = self.tone.v;
        let (clo, cmidhi, cmid, chi) = (10.0f32, 60.0f32, 100.0f32, -70.0f32);
        let mut hp_cutoff = chi;
        let mut lp_cutoff = cmid;
        if !self.setup.key_track {
            if tv > 0.0 {
                hp_cutoff = tv * (cmidhi - chi) + chi;
            } else {
                lp_cutoff = -tv * (clo - cmid) + cmid;
            }
        } else if tv > 0.0 {
            let (cmidhi, chi) = (10.0f32, -70.0f32);
            hp_cutoff = tv * (cmidhi - chi) + chi + pitch - 60.0;
        } else {
            lp_cutoff = pitch - 40.0 * -tv;
        }
        let scale = 2.0 * self.os as f64;
        let lp = self.calc_omega(f64::from(lp_cutoff) / 12.0 - 2.0) * scale;
        let hp = self.calc_omega(f64::from(hp_cutoff) / 12.0 - 2.0) * scale;
        self.lp.low_pass(lp, 0.707);
        self.hp.high_pass(hp, 0.707);
    }

    /// Surge's fillDustBuffer: a block of noise through a low pass, "pink" noise.
    fn fill_dust(&mut self) {
        for i in 0..BLOCK_OS * self.os {
            let v0 = self.random.unit() * 2.0 - 1.0;
            let v1 = self.random.unit() * 2.0 - 1.0;
            let v0 = self.noise_lp.run(0, v0);
            let v1 = self.noise_lp.run(1, v1);
            self.dust[0][i] = v0 * 1.7;
            self.dust[1][i] = v1 * 1.7;
        }
    }

    /// The voice begun at `pitch`, a note as Surge numbers them: Surge's `init`, on an
    /// oscillator made afresh for the voice, the strings filled by the exciter.
    pub fn init(&mut self, pitch: f32, controls: Controls) {
        let c = controls.finite();
        let pitch = if pitch.is_finite() { pitch.clamp(-1000.0, 1000.0) } else { 60.0 };
        for lag in [&mut self.examp, &mut self.t2level, &mut self.tone, &mut self.fmdepth] {
            *lag = Lag::new(0.004);
        }
        self.tap = [Lag::new(0.004); 2];
        self.feedback = [Lag::new(0.004); 2];
        self.lp = SurgeBiquad::default();
        self.hp = SurgeBiquad::default();
        self.noise_lp = SurgeBiquad::default();
        self.halfband = Halfband6::default();
        self.char_started = false;
        self.dust = [[0.0; 2 * BLOCK_OS]; 2];

        let pm1 = self.period(pitch.min(148.0), 1.0);
        let (pm2, _) = self.second(pitch, 0.0, c.detune);

        let omega = self.calc_omega(0.0) * 2.0;
        self.noise_lp.low_pass_2b(omega, 0.9);
        for _ in 0..3 {
            self.fill_dust();
        }

        self.tap[0].set(pm1 as f32);
        self.tap[1].set(pm2 as f32);
        self.t2level.set(0.5 * c.balance.clamp(-1.0, 1.0) + 0.5);

        let os = self.os;
        let prefill = (10.0 * pm1.max(pm2) * os as f64).floor() as usize;
        for t in 0..2 {
            self.lines[t].clear();
            self.drift[t].init(false, &mut self.random);
        }
        self.phase = [0.0; 2];
        if !self.setup.retrigger {
            self.phase[0] = self.random.unit();
            self.phase[1] = self.random.unit();
        }
        let r = [1.0 / (pm1 * os as f64), 1.0 / (pm2 * os as f64)];
        let level = c.exciter_level.clamp(0.0, 1.0);
        let d0 = if self.setup.exciter.constant() { level * level * level * level } else { 1.0 };
        let mut dustrp = BLOCK_OS;
        self.configure(pitch, c.stiffness);

        for _ in 0..prefill {
            let mut dlv = [0.0f32; 2];
            match self.setup.exciter {
                Exciter::BurstSine | Exciter::ConstantSine => {
                    for t in 0..2 {
                        dlv[t] = (0.707 * f64::from(d0) * (2.0 * PI * f64::from(self.phase[t])).sin()) as f32;
                        self.phase[t] = (f64::from(self.phase[t]) + r[t]) as f32;
                    }
                }
                Exciter::BurstTriangle
                | Exciter::ConstantTriangle
                | Exciter::BurstSquare
                | Exciter::ConstantSquare
                | Exciter::BurstRamp
                | Exciter::ConstantRamp
                | Exciter::BurstSweep
                | Exciter::ConstantSweep => {
                    for t in 0..2 {
                        let p = self.phase[t];
                        let shape = match self.setup.exciter {
                            Exciter::BurstTriangle | Exciter::ConstantTriangle => {
                                if p < 0.5 {
                                    p * 4.0 - 1.0
                                } else {
                                    (1.0 - p) * 4.0 - 1.0
                                }
                            }
                            Exciter::BurstSquare | Exciter::ConstantSquare => {
                                if p > 0.5 {
                                    1.0
                                } else {
                                    -1.0
                                }
                            }
                            Exciter::BurstRamp | Exciter::ConstantRamp => p * 2.0 - 1.0,
                            _ => {
                                if p == 0.0 {
                                    1.0
                                } else {
                                    (2.0 * PI / f64::from(p)).sin() as f32
                                }
                            }
                        };
                        dlv[t] = (0.707 * f64::from(d0) * f64::from(shape)) as f32;
                        self.phase[t] = (f64::from(self.phase[t]) + r[t]) as f32;
                        if self.phase[t] > 1.0 {
                            self.phase[t] -= 1.0;
                        }
                    }
                }
                Exciter::AudioIn => {}
                Exciter::BurstPinkNoise | Exciter::ConstantPinkNoise => {
                    if dustrp >= BLOCK_OS {
                        dustrp = 0;
                        self.fill_dust();
                    }
                    dlv = [d0 * self.dust[0][dustrp], d0 * self.dust[1][dustrp]];
                    dustrp += 1;
                }
                Exciter::BurstNoise | Exciter::ConstantNoise => {
                    dlv[0] = d0 * (self.random.unit() * 2.0 - 1.0);
                    dlv[1] = d0 * (self.random.unit() * 2.0 - 1.0);
                }
            }
            self.lp.step();
            self.hp.step();
            let lpt = [self.lp.run(0, dlv[0]), self.lp.run(1, dlv[1])];
            let hpt = [self.hp.run(0, dlv[0]), self.hp.run(1, dlv[1])];
            for t in 0..2 {
                self.lines[t].write(if self.tone.v < 0.0 { lpt[t] } else { hpt[t] });
            }
        }
        self.at = 0;
    }

    /// The block begins at `pitch`, a note as Surge numbers them.
    pub fn begin_block(&mut self, pitch: f32, controls: Controls) {
        let c = controls.finite();
        let pitch = if pitch.is_finite() { pitch.clamp(-1000.0, 1000.0) } else { 60.0 };
        let lfodetune = c.drift * self.drift[0].next(&mut self.random);
        let adjust = self.pitch_adjustment(c.stiffness);
        let pitch_t = (pitch + lfodetune + adjust).min(148.0);
        let pm1 = self.period(pitch_t, (FIR_N >> 1) as f64 + 1.0);
        let d0 = c.exciter_level.clamp(0.0, 1.0);
        self.examp.set(if self.setup.exciter.constant() {
            d0 * d0 * d0 * d0
        } else if d0 < 0.1 {
            d0 * 5.6234
        } else {
            libm::powf(d0, 0.25)
        });
        let dp1 = NOTE_ZERO_HERTZ * f64::from(note_to_pitch(pitch_t)) / self.rate_os;
        // Drawn, as Surge draws it, and never used.
        let _ = self.drift[1].next(&mut self.random);
        let (pm2, dp2) = self.second(pitch, adjust, c.detune);
        let os = self.os as f64;
        self.dp = [dp1 / os, dp2 / os];
        self.tap[0].set(pm1 as f32);
        self.tap[1].set(pm2 as f32);
        self.t2level.set(0.5 * c.balance.clamp(-1.0, 1.0) + 0.5);
        self.feedback[0].set(feedback_of(c.decay1));
        self.feedback[1].set(feedback_of(c.decay2));
        self.fmdepth.set(c.fm_depth / 16.0);
        self.configure(pitch, c.stiffness);
        if self.setup.exciter == Exciter::ConstantPinkNoise {
            self.fill_dust();
        }
    }

    /// One sample at the strings' own rate, the `i`th of its block.
    #[inline]
    fn inner(&mut self, fm: f32, audio: [f32; 2], i: usize) -> f32 {
        let mut val = [0.0f32; 2];
        let mut fbv = [0.0f32; 2];
        let bend = fastexp((self.fmdepth.v * fm * 3.0).clamp(-6.0, 4.0));
        for t in 0..2 {
            let v = self.tap[t].v * bend * self.os as f32;
            val[t] = match self.setup.interpolation {
                Interpolation::Sinc => self.lines[t].read(v),
                Interpolation::Linear => self.lines[t].read_linear(v),
                Interpolation::Zoh => self.lines[t].read_zoh(v),
            };
            let mut fb_no_out = 0.0f32;
            let examp = self.examp.v;
            let dp = self.dp[t];
            let step = |phase: &mut f32| {
                *phase = (f64::from(*phase) + dp) as f32;
                if *phase > 1.0 {
                    *phase -= 1.0;
                }
            };
            match self.setup.exciter {
                Exciter::ConstantNoise => val[t] += examp * (self.random.unit() * 2.0 - 1.0),
                Exciter::ConstantPinkNoise => val[t] += examp * self.dust[t][i],
                Exciter::ConstantRamp => {
                    let p = self.phase[t];
                    val[t] = (f64::from(val[t]) + f64::from(examp) * 0.707 * f64::from(p * 2.0 - 1.0)) as f32;
                    step(&mut self.phase[t]);
                }
                Exciter::ConstantTriangle => {
                    let p = self.phase[t];
                    let tri = if p < 0.5 { p * 4.0 - 1.0 } else { (1.0 - p) * 4.0 - 1.0 };
                    val[t] = (f64::from(val[t]) + f64::from(examp) * 0.707 * f64::from(tri)) as f32;
                    step(&mut self.phase[t]);
                }
                Exciter::ConstantSweep => {
                    let p = self.phase[t];
                    let sv = if p != 0.0 { (2.0 * PI / f64::from(p)).sin() as f32 } else { 1.0 };
                    val[t] = (f64::from(val[t]) + f64::from(examp) * 0.707 * f64::from(sv)) as f32;
                    step(&mut self.phase[t]);
                }
                Exciter::ConstantSine => {
                    let sv = (2.0 * PI * f64::from(self.phase[t])).sin() as f32;
                    val[t] = (f64::from(val[t]) + f64::from(examp) * 0.707 * f64::from(sv)) as f32;
                    step(&mut self.phase[t]);
                }
                Exciter::ConstantSquare => {
                    let sq = if self.phase[t] > 0.5 { 1.0 } else { -1.0 };
                    val[t] = (f64::from(val[t]) + f64::from(examp) * 0.707 * sq) as f32;
                    step(&mut self.phase[t]);
                }
                Exciter::AudioIn => fb_no_out = examp * audio[t],
                _ => val[t] *= examp,
            }
            fbv[t] = (val[t] + fb_no_out).clamp(-1.0, 1.0);
        }
        self.lp.step();
        self.hp.step();
        let lpv = [self.lp.run(0, fbv[0]), self.lp.run(1, fbv[1])];
        let hpv = [self.hp.run(0, fbv[0]), self.hp.run(1, fbv[1])];
        for t in 0..2 {
            let mut filtv = if self.tone.v > 0.0 { hpv[t] } else { lpv[t] };
            if filtv.abs() < 1e-16 || !filtv.is_finite() {
                filtv = 0.0;
            }
            self.lines[t].write(filtv * self.feedback[t].v);
        }
        let mut out = val[0] + self.t2level.v * (val[1] - val[0]);
        out *= 1.5 - 0.5 * out * out;
        let [tap0, tap1] = &mut self.tap;
        let [fb0, fb1] = &mut self.feedback;
        for lag in [tap0, tap1, &mut self.t2level, fb0, fb1, &mut self.tone, &mut self.examp, &mut self.fmdepth] {
            lag.process();
        }
        out
    }

    /// The next sample at twice the host's rate, the same on both sides, with `fm`, the
    /// modulating sound's sample, and `audio`, the audio input's, both at twice the host's rate.
    #[inline]
    pub fn next(&mut self, fm: f32, audio: [f32; 2]) -> f32 {
        let fm = if fm.is_finite() { fm } else { 0.0 };
        let audio = audio.map(|a| if a.is_finite() { a.clamp(-1e3, 1e3) } else { 0.0 });
        let mut out = if self.os == 1 {
            self.inner(fm, audio, self.at)
        } else {
            let a = self.inner(fm, audio, 2 * self.at);
            let b = self.inner(fm, audio, 2 * self.at + 1);
            self.halfband.down(a, b)
        };
        if self.character_on {
            let (b0, b1, a1) = self.character;
            if !self.char_started {
                self.char_x = out;
                self.char_y = out;
                self.char_started = true;
            }
            let y = a1 * self.char_y + b0 * out + b1 * self.char_x;
            self.char_y = y;
            self.char_x = out;
            out = y;
        }
        self.at += 1;
        if self.at == BLOCK_OS {
            self.at = 0;
        }
        out
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn render(setup: Setup, note: f32, controls: Controls, samples: usize) -> Vec<f32> {
        let mut osc = SxtString::new(setup, RATE, 3);
        osc.init(note, controls);
        (0..samples)
            .map(|_| {
                if osc.at_block_start() {
                    osc.begin_block(note, controls);
                }
                osc.next(0.0, [0.0; 2])
            })
            .collect()
    }

    /// The period by autocorrelation, refined by a parabola through the peak.
    fn period(x: &[f32], least: usize, most: usize) -> f64 {
        let r = |lag: usize| -> f64 { x[..x.len() - most].iter().zip(&x[lag..]).map(|(a, b)| f64::from(a * b)).sum() };
        let best = (least..=most).max_by(|&a, &b| r(a).partial_cmp(&r(b)).unwrap()).unwrap();
        let (a, b, c) = (r(best - 1), r(best), r(best + 1));
        best as f64 + 0.5 * (a - c) / (a - 2.0 * b + c)
    }

    fn rms(x: &[f32]) -> f64 {
        (x.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / x.len() as f64).sqrt()
    }

    #[test]
    fn the_string_sounds_at_its_note() {
        for (interpolation, two_x) in
            [(Interpolation::Sinc, false), (Interpolation::Linear, false), (Interpolation::Sinc, true)]
        {
            let setup = Setup { interpolation, two_x, ..Setup::default() };
            let controls = Controls { detune: 0.0, ..Controls::default() };
            let x = render(setup, 69.0, controls, 9600);
            let expected = 2.0 * RATE / 440.0;
            let found = period(&x[2000..], 150, 300);
            assert!((found / expected - 1.0).abs() < 0.01, "{interpolation:?} {two_x}: {found} for {expected}");
        }
    }

    #[test]
    fn a_longer_decay_rings_longer() {
        let tail = |decay: f32| {
            let controls = Controls { decay1: decay, decay2: decay, ..Controls::default() };
            let x = render(Setup::default(), 57.0, controls, 96_000);
            rms(&x[80_000..]) / rms(&x[..4000])
        };
        let (short, long) = (tail(0.3), tail(0.9));
        assert!(long > 10.0 * short, "{short} {long}");
        assert!(long < 1.0);
    }

    #[test]
    fn the_feedback_is_surges() {
        assert_eq!(feedback_of(0.0), 0.85);
        assert!((feedback_of(0.1) - 0.9).abs() < 1e-7);
        assert_eq!(feedback_of(1.0), 1.0);
        assert_eq!(feedback_of(-1.0), -1.0);
        assert!((feedback_of(0.95) - (0.9375 + 0.0625 * 0.95)).abs() < 1e-7);
    }

    #[test]
    fn the_sinc_read_delays_by_the_asked_delay() {
        let mut line = SincDelay::new();
        let w = 2.0 * std::f64::consts::PI * 0.01;
        for n in 0..2000 {
            line.write((w * n as f64).sin() as f32);
        }
        // The newest sample, n = 1999, is a delay of 1 back.
        for delay in [10.0f32, 20.25, 33.5, 100.75] {
            let expected = (w * (2000.0 - f64::from(delay))).sin() as f32;
            let read = line.read(delay);
            assert!((read - expected).abs() < 2e-3, "{delay}: {read} for {expected}");
            let linear = line.read_linear(delay);
            assert!((linear - expected).abs() < 2e-3, "linear {delay}: {linear} for {expected}");
        }
    }

    #[test]
    fn the_halfband_keeps_what_would_fold_back_out() {
        let level = |frequency: f64| {
            let mut hb = Halfband6::default();
            let high: Vec<f32> = (0..96_000)
                .map(|k| (2.0 * std::f64::consts::PI * frequency * k as f64 / 96_000.0).sin() as f32)
                .collect();
            let low: Vec<f32> = high.chunks(2).map(|p| hb.down(p[0], p[1])).collect();
            rms(&low[24_000..]) * 2f64.sqrt()
        };
        assert!((level(5000.0) - 1.0).abs() < 0.01);
        assert!(20.0 * level(30_000.0).log10() < -48.0);
    }

    #[test]
    fn every_exciter_is_bounded_at_extremes() {
        let extremes = [
            Controls::default(),
            Controls {
                exciter_level: 1.0,
                decay1: -1.0,
                decay2: 1.0,
                detune: 12.0,
                balance: 1.0,
                stiffness: 1.0,
                drift: 1.0,
                fm_depth: 16.0,
            },
            Controls { stiffness: -1.0, decay1: f32::NAN, fm_depth: f32::INFINITY, ..Controls::default() },
        ];
        for &exciter in &EXCITERS {
            for interpolation in [Interpolation::Sinc, Interpolation::Linear, Interpolation::Zoh] {
                for two_x in [false, true] {
                    for &controls in &extremes {
                        for note in [-30.0f32, 20.0, 69.0, 140.0] {
                            let setup = Setup {
                                exciter,
                                interpolation,
                                two_x,
                                key_track: note > 60.0,
                                compensate: true,
                                absolute: note < 0.0,
                                character: Character::Bright,
                                retrigger: false,
                            };
                            let mut osc = SxtString::new(setup, RATE, 5);
                            osc.init(note, controls);
                            for k in 0..1024 {
                                if osc.at_block_start() {
                                    osc.begin_block(note, controls);
                                }
                                let fm = if k % 7 == 0 { 1.0 } else { -0.5 };
                                let y = osc.next(fm, [0.3, -0.3]);
                                assert!(
                                    y.is_finite() && y.abs() < 10.0,
                                    "{exciter:?} {interpolation:?} {two_x} {note}: {y}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

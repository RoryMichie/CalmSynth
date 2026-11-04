//! Surge XT's Combulator, ported from Surge's CombulatorEffect.cpp, with Surge's extended comb
//! filter from sst-filters' FilterCoefficientMaker_Impl.h (Coeff_COMB) and QuadFilterUnit_Impl.h
//! (COMBquad_SSE2), and its correlated noise from sst-basic-blocks' CorrelatedNoise.h
//! (GPL-3.0-or-later; CREDITS.md, section 1).
//!
//! Three combs side by side, each a delay line a period of its frequency long fed back into
//! itself, ringing at its frequency and every harmonic of it; the first in the middle, the second
//! and third panned. It runs at twice the host's rate, raised and lowered by Surge's half-rate
//! filter of order 12, steep (fx.rs). Each sample there:
//!
//! ```text
//! env  = follow(x)                          a one-pole of 5 ms, up and down, of the signed input
//! in   = x + noise_mix * 3 * env * white    the noise exciter: white noise as loud as the input
//! y_i  = comb_i(in)                         Surge's comb, all wet, feedback sign(fb) sqrt(|fb|)
//! out  = soft(sum_i y_i * gain_i * pan_i / 0.59)       each side; comb 1's pan is 0.59 both sides
//! ```
//!
//! Each comb is Surge's comb filter with its extended line (2048 * 64 samples, so it reaches down
//! to below 1 Hz at the twice rate), read by Surge's 12-tap windowed sinc at 256ths of a sample,
//! its feedback held to -2 to 2, through Surge's soft clip (comb.rs). Its coefficients are made
//! once a block of 32 and slid across it as Surge's filters are. The pans read a table of 4,096
//! entries of the constant-power law
//!
//! ```text
//! left  = sqrt((pi/2 - a) / (pi/2) * cos a)     right = sqrt(a sin a / (pi/2))     a = 0 to pi/2
//! ```
//!
//! After lowering, the tone: a low pass and a high pass (Surge's biquads, Q 0.707, at the host's
//! rate), the low pass falling from 5.3 kHz towards 110 Hz as the tone goes from 0 to -1, the high
//! pass rising from 16 Hz to 5.3 kHz as it goes from 0 to 1:
//!
//! ```text
//! tone > 0:  hp = (tone (67 - -33) - 33),  lp = 67       semitones, each heard at 440 * 2^(s / 12 - 2)
//! tone < 0:  lp = (-tone (-12 - 67) + 67), hp = -33
//! ```
//!
//! Then the mix, in Surge's line with its smoothed targets. The frequencies (in semitones), the
//! gains, the feedback, the pans, the tone, and the noise each pass through Surge's lag (a one-pole
//! of 0.004), stepped every other sample at the twice rate, so 32 times a block.
//!
//! Where it differs from Surge: Surge's noise draws from its synth's shared random numbers; here
//! each Combulator has its own stream, the same every time. Surge's `rsqrt_ss` in the noise's
//! scaling (an approximation of 1 / sqrt(1), so 0.99976 or so) is exact here. Surge's tuning is not
//! consulted (Surge consults it only when the first frequency's extended range is on).
//!
//! Tested below: a comb rings at its frequency's harmonics; the noise is heard only while there
//! is sound; the tone darkens and brightens; the pan law's ends.

use std::f64::consts::PI;
use std::sync::OnceLock;

use super::super::blocks::SurgeBiquad;
use super::super::comb::softclip;
use super::super::common::{Lag, Random};
use super::super::filter::{Lane, Maker};
use super::super::fx::{BLOCK, BlockLine, HalfRate, calc_omega, soft_lookup};
use super::super::note_to_pitch_inv;
use super::super::tables::{FIR_M, FIR_N, FIR_OFFSET, sinc};

/// Each comb's line, Surge's MAX_FB_COMB_EXTENDED.
pub const COMB_LENGTH: usize = 2048 * 64;
/// Each line with the sinc's overhang.
const LINE: usize = COMB_LENGTH + FIR_N;
/// Entries in the pan law, Surge's PANLAW_SIZE.
const PANLAW_SIZE: usize = 4096;

/// The pan law's left and right gains, made once.
fn pan_law() -> &'static [[f32; PANLAW_SIZE]; 2] {
    static LAW: OnceLock<Box<[[f32; PANLAW_SIZE]; 2]>> = OnceLock::new();
    LAW.get_or_init(|| {
        let mut law = Box::new([[0.0f32; PANLAW_SIZE]; 2]);
        let piby2 = PI / 2.0;
        for i in 0..PANLAW_SIZE {
            let angle = i as f64 / (PANLAW_SIZE - 1) as f64 * piby2;
            law[0][i] = ((piby2 - angle) / piby2 * angle.cos()).sqrt() as f32;
            law[1][i] = (angle * angle.sin() / piby2).sqrt() as f32;
        }
        law
    })
}

/// The Combulator's controls at a block's start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// How much noise excites the combs, 0 to 1.
    pub noise: f32,
    /// Each comb's frequency in semitones from 440 Hz (the second and third already offset from
    /// the first, or not, as the module has them).
    pub frequency: [f32; 3],
    /// The feedback, -1 to 1: negative rings at the odd half harmonics.
    pub feedback: f32,
    /// The tone, -1 (dark) to 1 (bright).
    pub tone: f32,
    /// Each comb's gain as a multiplier, Surge's amplitude (held to 0 to 2) cubed.
    pub gain: [f32; 3],
    /// The second and third combs' pans, -1 to 1.
    pub pan2: f32,
    pub pan3: f32,
    pub mix: f32,
}

impl Settings {
    fn finite(self) -> Self {
        let f = |x: f32, rest: f32| if x.is_finite() { x } else { rest };
        Self {
            noise: f(self.noise, 0.0).clamp(0.0, 1.0),
            frequency: self.frequency.map(|x| f(x, 0.0).clamp(-200.0, 200.0)),
            feedback: f(self.feedback, 0.0).clamp(-4.0, 4.0),
            tone: f(self.tone, 0.0).clamp(-1.0, 1.0),
            gain: self.gain.map(|x| f(x, 0.0).clamp(0.0, 8.0)),
            pan2: f(self.pan2, 0.0).clamp(-1.0, 1.0),
            pan3: f(self.pan3, 0.0).clamp(-1.0, 1.0),
            mix: f(self.mix, 1.0).clamp(0.0, 1.0),
        }
    }
}

/// Surge XT's Combulator, both sides.
#[derive(Clone, Debug)]
pub struct Combulator {
    rate: f64,
    rate_os: f32,
    tone_on: bool,
    seed: u64,
    half_in: HalfRate,
    half_out: HalfRate,
    makers: [[Maker; 2]; 3],
    lanes: [[Lane; 2]; 3],
    /// The six lines, comb by comb and side by side.
    lines: Box<[f32]>,
    freq: [Lag; 3],
    gain: [Lag; 3],
    feedback: Lag,
    pan2: Lag,
    pan3: Lag,
    tone: Lag,
    noise_mix: Lag,
    lp: SurgeBiquad,
    hp: SurgeBiquad,
    mix: BlockLine,
    env: [f32; 2],
    env_coefficient: f32,
    noise_gen: [[f32; 2]; 2],
    random: Random,
    at: usize,
}

impl Combulator {
    /// Bytes [`Combulator::new`] allocates.
    pub const fn memory() -> usize {
        6 * LINE * std::mem::size_of::<f32>()
    }

    /// A Combulator at the host's `rate`, its tone filters on or off (Surge's tone deactivated),
    /// its noise drawn from `seed`. Allocates the lines.
    pub fn new(rate: f64, tone_on: bool, seed: u64) -> Self {
        pan_law();
        let mut made = Self::new_without_lines(rate, tone_on, seed);
        made.lines = vec![0.0; 6 * LINE].into_boxed_slice();
        made
    }

    /// As new, without allocating.
    pub fn clear(&mut self) {
        let mut lines = std::mem::take(&mut self.lines);
        lines.fill(0.0);
        *self = Self::new_without_lines(self.rate, self.tone_on, self.seed);
        self.lines = lines;
    }

    fn new_without_lines(rate: f64, tone_on: bool, seed: u64) -> Self {
        let rate_os = 2.0 * rate;
        let mut mix = BlockLine::default();
        mix.set_target_instant(1.0);
        Self {
            rate,
            rate_os: rate_os as f32,
            tone_on,
            seed,
            half_in: HalfRate::new(6, true),
            half_out: HalfRate::new(6, true),
            makers: [[Maker::default(); 2]; 3],
            lanes: [[Lane::default(); 2]; 3],
            lines: Box::new([]),
            freq: [Lag::new(0.004); 3],
            gain: [Lag::new(0.004); 3],
            feedback: Lag::new(0.004),
            pan2: Lag::new(0.004),
            pan3: Lag::new(0.004),
            tone: Lag::new(0.004),
            noise_mix: Lag::new(0.004),
            lp: SurgeBiquad::default(),
            hp: SurgeBiquad::default(),
            mix,
            env: [0.0; 2],
            env_coefficient: libm::pow(0.01, 1.0 / (5.0 * rate_os * 0.001)) as f32,
            noise_gen: [[0.0; 2]; 2],
            random: Random::new(seed),
            at: 0,
        }
    }

    /// Whether the next sample begins a block, when the settings are taken.
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    fn begin_block(&mut self, settings: &Settings) {
        let s = settings.finite();
        for i in 0..3 {
            self.freq[i].set(s.frequency[i]);
            self.gain[i].set(s.gain[i]);
        }
        self.noise_mix.set(s.noise);
        self.feedback.set(s.feedback);
        self.tone.set(s.tone);
        self.pan2.set(s.pan2);
        self.pan3.set(s.pan3);
        // The tone's filters, from where the tone's lag is.
        let (clo, cmid, chi) = (-12.0f32, 67.0f32, -33.0f32);
        let (mut hp_cutoff, mut lp_cutoff) = (chi, cmid);
        let tone = self.tone.v;
        if tone > 0.0 {
            hp_cutoff = tone * (cmid - chi) + chi;
        } else {
            lp_cutoff = -tone * (clo - cmid) + cmid;
        }
        self.lp.low_pass(calc_omega(f64::from(lp_cutoff) / 12.0 - 2.0, self.rate), 0.707);
        self.hp.high_pass(calc_omega(f64::from(hp_cutoff) / 12.0 - 2.0, self.rate), 0.707);
        // The combs' coefficients, Surge's Coeff_COMB extended: all wet.
        let fb = self.feedback.v;
        let fbscaled = if fb < 0.0 { -1.0 } else { 1.0 } * fb.abs().sqrt();
        for e in 0..3 {
            let dtime = ((1.0 / 440.0) * note_to_pitch_inv(self.freq[e].v) * self.rate_os)
                .clamp(FIR_N as f32, (COMB_LENGTH - FIR_N) as f32);
            let reso = fbscaled.clamp(-2.0, 2.0);
            for c in 0..2 {
                let (maker, lane) = (&mut self.makers[e][c], &mut self.lanes[e][c]);
                maker.c = lane.c;
                maker.from_direct([dtime, reso, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0]);
                lane.c = maker.c;
                lane.dc = maker.dc;
            }
        }
        self.mix.set_target_smoothed(s.mix);
    }

    /// One sample of Surge's extended comb on line `which`.
    #[inline]
    fn comb(lane: &mut Lane, line: &mut [f32], x: f32) -> f32 {
        lane.step(&[0, 1]);
        let e = (lane.c[0] * FIR_M as f32).round_ties_even() as i32;
        let dt = (e >> 8) as usize;
        let se = (0xff - (e & 0xff)) as usize;
        let rp = (lane.wp.wrapping_sub(dt).wrapping_sub(FIR_OFFSET)) & (COMB_LENGTH - 1);
        let table = &sinc().table[se * FIR_N * 2..se * FIR_N * 2 + FIR_N];
        let mut lanes = [0.0f32; 4];
        for group in 0..3 {
            for k in 0..4 {
                lanes[k] += line[rp + 4 * group + k] * table[4 * group + k];
            }
        }
        let read = (lanes[0] + lanes[1]) + (lanes[2] + lanes[3]);
        let d = softclip(x + read * lane.c[1]);
        line[lane.wp] = d;
        if lane.wp < FIR_N {
            line[lane.wp + COMB_LENGTH] = d;
        }
        lane.wp = (lane.wp + 1) & (COMB_LENGTH - 1);
        lane.c[3] * read + lane.c[2] * x
    }

    /// Surge's correlated noise at a correlation of 0: white, uniform from -1 to 1.
    #[inline]
    fn noise(&mut self, c: usize) -> f32 {
        let rand = self.random.unit() * 2.0 - 1.0;
        let [last, last2] = &mut self.noise_gen[c];
        *last2 = rand;
        *last = *last2;
        *last
    }

    /// One sample of both sides; `settings` is read only where a block begins.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], settings: &Settings) -> [f32; 2] {
        if self.at == 0 {
            self.begin_block(settings);
        }
        let law = pan_law();
        let (high_l, high_r) = self.half_in.up(x[0], x[1]);
        let mut out = [[0.0f32; 2]; 2];
        for s in 0..2 {
            let input = [high_l[s], high_r[s]];
            let mut excited = [0.0f32; 2];
            for c in 0..2 {
                let (v, e) = (input[c], self.env[c]);
                self.env[c] = self.env_coefficient * (e - v) + v;
                let noise = self.noise(c);
                excited[c] = input[c] + self.noise_mix.v * 3.0 * self.env[c] * noise;
            }
            let index =
                |pan: f32| ((pan.clamp(-1.0, 1.0) + 1.0) * ((PANLAW_SIZE - 1) / 2) as f32) as usize & (PANLAW_SIZE - 1);
            let (pan2, pan3) = (index(self.pan2.v), index(self.pan3.v));
            let mut mixed = [0.0f32; 2];
            for e in 0..3 {
                let pans = match e {
                    0 => [0.59, 0.59],
                    1 => [law[0][pan2], law[1][pan2]],
                    _ => [law[0][pan3], law[1][pan3]],
                };
                for c in 0..2 {
                    let line = &mut self.lines[(2 * e + c) * LINE..(2 * e + c + 1) * LINE];
                    let y = Self::comb(&mut self.lanes[e][c], line, excited[c]);
                    mixed[c] += y * self.gain[e].v * pans[c] / 0.59;
                }
            }
            out[0][s] = soft_lookup(mixed[0]);
            out[1][s] = soft_lookup(mixed[1]);
            if s == 0 {
                for i in 0..3 {
                    self.freq[i].process();
                    self.gain[i].process();
                }
                self.feedback.process();
                self.pan2.process();
                self.pan3.process();
                self.tone.process();
                self.noise_mix.process();
            }
        }
        let (mut l, mut r) = self.half_out.down(out[0], out[1]);
        if self.tone_on {
            self.lp.step();
            l = self.lp.run(0, l);
            r = self.lp.run(1, r);
            self.hp.step();
            l = self.hp.run(0, l);
            r = self.hp.run(1, r);
        }
        let k = self.at;
        let y = [self.mix.fade(k, x[0], l), self.mix.fade(k, x[1], r)];
        self.at = (self.at + 1) % BLOCK;
        if self.at == 0 && self.tone_on {
            self.lp.flush();
            self.hp.flush();
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn settings(frequency: f32, feedback: f32) -> Settings {
        Settings {
            noise: 0.0,
            frequency: [frequency; 3],
            feedback,
            tone: 0.0,
            gain: [0.5, 0.0, 0.0],
            pan2: 0.0,
            pan3: 0.0,
            mix: 1.0,
        }
    }

    /// The level of a quiet sine at `hertz` through it over the second half of a second.
    fn level(s: &Settings, hertz: f64, tone_on: bool) -> f64 {
        let mut comb = Combulator::new(RATE, tone_on, 1);
        let n = 48_000;
        let mut sum = 0.0;
        for k in 0..n {
            let x = 0.02 * (2.0 * PI * hertz * k as f64 / RATE).sin() as f32;
            let [y, _] = comb.next([x, x], s);
            if k >= n / 2 {
                sum += f64::from(y) * f64::from(y);
            }
        }
        (sum / (n / 2) as f64).sqrt()
    }

    /// Positive feedback rings at the frequency and its harmonics, notching halfway between;
    /// negative rings halfway between.
    #[test]
    fn a_comb_rings_at_its_harmonics() {
        let f = 440.0;
        let s = settings(0.0, 0.5);
        let (peak, dip) = (level(&s, 2.0 * f, false), level(&s, 2.5 * f, false));
        assert!(peak > 4.0 * dip, "{peak} {dip}");
        let s = settings(0.0, -0.5);
        let (peak, dip) = (level(&s, 2.5 * f, false), level(&s, 2.0 * f, false));
        assert!(peak > 4.0 * dip, "{peak} {dip}");
    }

    /// The noise rides the input's envelope: nothing in, nothing out.
    #[test]
    fn the_noise_follows_the_input() {
        let mut s = settings(0.0, 0.5);
        s.noise = 1.0;
        let mut comb = Combulator::new(RATE, true, 1);
        let quiet = (0..4_800).map(|_| comb.next([0.0, 0.0], &s)[0].abs()).fold(0.0f32, f32::max);
        assert_eq!(quiet, 0.0);
        let loud = (0..4_800).map(|k| comb.next([if k % 100 < 50 { 0.3 } else { -0.3 }; 2], &s)[0].abs());
        assert!(loud.fold(0.0f32, f32::max) > 0.01);
    }

    /// The tone at -1 darkens: a high harmonic falls, and at 1 a low one falls.
    #[test]
    fn the_tone_darkens_and_brightens() {
        let mut s = settings(0.0, 0.0);
        let bright_open = level(&s, 8_800.0, true);
        let low_open = level(&s, 440.0, true);
        s.tone = -1.0;
        let bright_dark = level(&s, 8_800.0, true);
        s.tone = 1.0;
        let low_bright = level(&s, 440.0, true);
        assert!(bright_dark < 0.1 * bright_open, "{bright_dark} {bright_open}");
        assert!(low_bright < 0.1 * low_open, "{low_bright} {low_open}");
    }

    #[test]
    fn the_pan_law_ends_on_one_side() {
        let law = pan_law();
        assert!((law[0][0] - 1.0).abs() < 1e-6 && law[1][0] == 0.0);
        assert!(law[0][PANLAW_SIZE - 1].abs() < 1e-3 && (law[1][PANLAW_SIZE - 1] - 1.0).abs() < 1e-6);
    }
}

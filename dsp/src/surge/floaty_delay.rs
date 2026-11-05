//! Surge XT's Floaty Delay, ported from sst-effects' FloatyDelay.h, with the pieces it is built
//! from: sst-filters' CytomicSVF, sst-basic-blocks' SimpleLFO (its sine and smooth noise),
//! correlated noise, and SSESincDelayLine (GPL-3.0-or-later; CREDITS.md, section 1). Surge's
//! effect was inspired by Daniel Arena's REAPER JS plug-in.
//!
//! A stereo delay whose read head can play at another rate, backwards or forwards, jumping back
//! when it has run a delay's length, its sound lowered around each jump; the time and a filter on
//! the input wander with a sine and two smooth noises:
//!
//! ```text
//! sine, noise1, noise2   SimpleLFOs at the warp rate (the noises an octave up), once a block
//! mod L      = sine + noise1,  mod R = sine + noise1 (1 - width) + noise2 width
//! input      = Cytomic low pass at cutoff 2^(24 filter depth mod / 12), its resonance
//! read pos   = time |playrate| - the head's travel (or its distance from the end, reversed)
//!              + pitch depth mod (0.01225 (time in samples - 0.002) + 0.002)
//! heard      = line(read pos) smoothed by the distance to a jump over 256 samples (512 reversed),
//!              through a 30 Hz high pass (Cytomic, resonance 0.5)
//! written    = softclip(lowpass at cutoff + 31.02 semitones, resonance 0.55, of input +
//!              feedback heard)
//! out        = dry (1 - mix) + highpass(heard) mix          (the low cut, resonance 0.55)
//! ```
//!
//! The mix is taken as it comes, modulated past 0 to 1, as Surge's takes it: past 1 the dry
//! sound is taken out of phase, below 0 the wet; for safety alone it is held to 8 either way.
//!
//! The line is 2^19 samples, as Surge's, read between samples through Surge's 12-tap sinc. Its
//! controls are worked out once a block of 32, at its own count of samples, so that it is the same
//! whatever the host's blocks; the filters' coefficients move in a line across each block.

use super::common::Random;
use super::fx_modulated::{self as fx, BLOCK, Fader};
use super::tables::{FIR_M, FIR_N, sinc};

/// The line's length, Surge's `max_delay_length`.
pub const LENGTH: usize = 1 << 19;

/// sst-filters' CytomicSVF in two lanes, its coefficients moved in a line across each block.
#[derive(Clone, Copy, Debug, Default)]
pub struct Svf {
    ic1: [f32; 2],
    ic2: [f32; 2],
    /// a1, a2, a3, m0, m1, m2 per lane, and their steps.
    c: [[f32; 6]; 2],
    d: [[f32; 6]; 2],
    started: bool,
}

/// The Cytomic modes the floaty delay uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SvfMode {
    Lowpass,
    Highpass,
}

impl Svf {
    fn coefficients(mode: SvfMode, freq: f32, res: f32, rate_inv: f32) -> [f32; 6] {
        let conorm = (freq * rate_inv).clamp(0.0, 0.499);
        let g = libm::tanf(std::f32::consts::PI * conorm);
        let k = 2.0 - 2.0 * res.clamp(0.0, 0.98);
        let gk = g + k;
        let a1 = 1.0 / (1.0 + g * gk);
        let a2 = g * a1;
        let a3 = g * a2;
        match mode {
            SvfMode::Lowpass => [a1, a2, a3, 0.0, 0.0, 1.0],
            SvfMode::Highpass => [a1, a2, a3, 1.0, -k, -1.0],
        }
    }

    /// Surge's `setCoeffForBlock`: each lane's coefficients go to their new values across the next
    /// block, from where they are; the first time, at once.
    pub fn set_for_block(&mut self, mode: SvfMode, freq: [f32; 2], res: [f32; 2], rate_inv: f32) {
        for lane in 0..2 {
            let target = Self::coefficients(mode, freq[lane], res[lane], rate_inv);
            if !self.started {
                self.c[lane] = target;
            }
            for i in 0..6 {
                self.d[lane][i] = (target[i] - self.c[lane][i]) * (1.0 / BLOCK as f32);
            }
        }
        self.started = true;
    }

    /// Surge's `retainCoeffForBlock`.
    pub fn retain(&mut self) {
        self.d = [[0.0; 6]; 2];
    }

    /// Surge's `processBlockStep` of two lanes.
    #[inline(always)]
    pub fn step(&mut self, x: [f32; 2]) -> [f32; 2] {
        let mut out = [0.0f32; 2];
        for lane in 0..2 {
            let [a1, a2, a3, m0, m1, m2] = self.c[lane];
            let v0 = x[lane];
            let v3 = v0 - self.ic2[lane];
            let v1 = a1 * self.ic1[lane] + a2 * v3;
            let v2 = self.ic2[lane] + (a2 * self.ic1[lane] + a3 * v3);
            self.ic1[lane] = 2.0 * v1 - self.ic1[lane];
            self.ic2[lane] = 2.0 * v2 - self.ic2[lane];
            out[lane] = m0 * v0 + (m1 * v1 + m2 * v2);
            for i in 0..6 {
                self.c[lane][i] += self.d[lane][i];
            }
        }
        out
    }
}

/// sst-basic-blocks' SimpleLFO, its sine and smooth noise, as the floaty delay runs it.
#[derive(Clone, Copy, Debug)]
struct SimpleLfo {
    phase: f64,
    state: [f32; 2],
    history: [f32; 4],
    current: f32,
    restart: bool,
    last: f32,
    noise: bool,
}

fn correlated(state: &mut [f32; 2], correlation: f32, value: f32) -> f32 {
    let wf = correlation;
    let mut wfabs = wf.abs() * 0.8;
    wfabs = 2.0 * wfabs - wfabs * wfabs;
    let wf = if wf > 0.0 { wfabs } else { -wfabs };
    let m = 1.0 / libm::sqrtf(1.0 - wfabs);
    state[1] = value * (1.0 - wfabs) - wf * state[1];
    state[0] = state[1] * (1.0 - wfabs) - wf * state[0];
    state[0] * m
}

fn cubic(y0: f32, y1: f32, y2: f32, y3: f32, mu: f32) -> f32 {
    let mu2 = mu * mu;
    let a0 = y3 - y2 - y0 + y1;
    let a1 = y0 - y1 - a0;
    let a2 = y2 - y0;
    a0 * mu * mu2 + a1 * mu2 + a2 * mu + y1
}

impl SimpleLfo {
    /// A new LFO, attacked: Surge's constructor and `attack`.
    fn new(noise: bool, random: &mut Random) -> Self {
        let mut lfo =
            Self { phase: 0.0, state: [0.0; 2], history: [0.0; 4], current: 0.0, restart: false, last: 0.0, noise };
        lfo.restart_sequence(random);
        if noise {
            lfo.restart = true;
            lfo.phase = 1.000_001;
        }
        lfo
    }

    fn restart_sequence(&mut self, random: &mut Random) {
        let mut urng = || 2.0 * random.unit() - 1.0;
        self.state = [urng(), urng()];
        for _ in 0..50 {
            self.current = correlated(&mut self.state, 0.0, urng());
        }
        let mut tries = 0;
        let mut good = false;
        while tries < 20 && !good {
            good = true;
            for i in 0..4 {
                self.current = correlated(&mut self.state, 0.0, urng());
                self.history[3 - i] = self.current;
                good = good && self.current > -1.0 && self.current < 1.0;
            }
            tries += 1;
        }
    }

    /// Surge's `process_block`, the deform 0, and its target.
    fn block(&mut self, rate: f32, sample_rate: f64, random: &mut Random) -> f32 {
        self.phase += f64::from(fx::envelope_rate_linear(-rate, sample_rate));
        if self.phase > 1.0 || self.phase < 0.0 {
            if self.noise {
                if self.restart {
                    self.restart_sequence(random);
                    self.restart = false;
                }
                self.current = correlated(&mut self.state, 0.0, 2.0 * random.unit() - 1.0);
                self.history = [self.current, self.history[0], self.history[1], self.history[2]];
            }
            if self.phase > 1.0 {
                self.phase -= 1.0;
            } else {
                self.phase += 1.0;
            }
        }
        let target = if self.noise {
            let h = self.history;
            cubic(h[3], h[2], h[1], h[0], self.phase as f32)
        } else {
            libm::sin(std::f64::consts::TAU * self.phase) as f32
        };
        self.last = target;
        target
    }
}

/// The floaty delay's controls, in natural units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// Seconds.
    pub time: f32,
    /// How fast the read head plays, from -5 to 5; below 0, backwards.
    pub playrate: f32,
    /// From 0 to 1.
    pub feedback: f32,
    /// The input filter's cutoff in hertz, and its resonance from 0 to 1.
    pub cutoff: f32,
    pub resonance: f32,
    /// The warp LFOs' rate in hertz (the noises an octave up), and how far apart the sides' are.
    pub warp_rate: f32,
    pub warp_width: f32,
    /// From 0 to 1: how far the warp moves the time and the cutoff.
    pub pitch_depth: f32,
    pub filter_depth: f32,
    /// The high pass on what is heard, in hertz.
    pub low_cut: f32,
    pub mix: f32,
}

impl Default for Controls {
    /// Surge's defaults: 300 ms at a playrate of 1, feedback a half, the cutoff at 440 Hz at a
    /// resonance of a half, the warp at 1 Hz with no depth, the low cut at 13.75 Hz, mixed 0.3.
    fn default() -> Self {
        Self {
            time: 0.3,
            playrate: 1.0,
            feedback: 0.5,
            cutoff: 440.0,
            resonance: 0.5,
            warp_rate: 1.0,
            warp_width: 0.0,
            pitch_depth: 0.0,
            filter_depth: 0.0,
            low_cut: 13.75,
            mix: 0.3,
        }
    }
}

/// Surge's Floaty Delay.
pub struct FloatyDelay {
    lines: [Vec<f32>; 2],
    wp: usize,
    sine: SimpleLfo,
    noise: [SimpleLfo; 2],
    random: Random,
    input: Svf,
    feedback_filter: Svf,
    dc: Svf,
    high: Svf,
    mod_l: Fader,
    mod_r: Fader,
    playrate: Fader,
    feedback: Fader,
    mix: Fader,
    head: f32,
    was_one: bool,
    base_time: f32,
    window: f32,
    started: bool,
    rate: f64,
    k: usize,
}

impl FloatyDelay {
    /// Samples of storage a floaty delay takes.
    pub const fn storage() -> usize {
        2 * LENGTH
    }

    pub fn new(rate: f64) -> Self {
        let _ = sinc();
        Self::fresh(rate, [vec![0.0; LENGTH], vec![0.0; LENGTH]])
    }

    fn fresh(rate: f64, lines: [Vec<f32>; 2]) -> Self {
        let mut random = Random::new(0xf10a_7e1d);
        let sine = SimpleLfo::new(false, &mut random);
        let noise = [SimpleLfo::new(true, &mut random), SimpleLfo::new(true, &mut random)];
        let mut dc = Svf::default();
        dc.set_for_block(SvfMode::Highpass, [30.0; 2], [0.5; 2], (1.0 / rate) as f32);
        Self {
            lines,
            wp: 0,
            sine,
            noise,
            random,
            input: Svf::default(),
            feedback_filter: Svf::default(),
            dc,
            high: Svf::default(),
            mod_l: Fader::default(),
            mod_r: Fader::default(),
            playrate: Fader::default(),
            feedback: Fader::default(),
            mix: Fader::default(),
            head: 0.0,
            was_one: true,
            base_time: 0.0,
            window: 256.0,
            started: false,
            rate,
            k: 0,
        }
    }

    /// Silence, as when it was made.
    pub fn clear(&mut self) {
        let mut lines = std::mem::take(&mut self.lines);
        for line in &mut lines {
            line.fill(0.0);
        }
        *self = Self::fresh(self.rate, lines);
    }

    /// SSESincDelayLine's `read`: the main sinc's taps at the fraction's place, uncorrected.
    fn read(&self, side: usize, delay: f32) -> f32 {
        let line = &self.lines[side];
        let whole = if delay.is_finite() { delay as i64 } else { 0 };
        let frac = delay - whole as f32;
        let place = (((1.0 - frac) * FIR_M as f32) as usize).min(FIR_M);
        let taps = &sinc().table[place * FIR_N * 2..place * FIR_N * 2 + FIR_N];
        let start = (self.wp as i64 - whole - (FIR_N >> 1) as i64) as usize;
        let mut sum = [0.0f32; 4];
        for i in 0..FIR_N {
            sum[i & 3] += line[start.wrapping_add(i) & (LENGTH - 1)] * taps[i];
        }
        (sum[0] + sum[2]) + (sum[1] + sum[3])
    }

    fn control(&mut self, c: &Controls) {
        let f = fx::finite;
        let rate_inv = (1.0 / self.rate) as f32;
        let wr = libm::log2f(f(c.warp_rate, 1.0).max(1e-6));
        let ww = f(c.warp_width, 0.0);
        let pd = f(c.pitch_depth, 0.0);
        let fd = f(c.filter_depth, 0.0);
        let sine = self.sine.block(wr, self.rate, &mut self.random);
        let n1 = self.noise[0].block(wr + 1.0, self.rate, &mut self.random);
        let n2 = self.noise[1].block(wr + 1.0, self.rate, &mut self.random);
        let mut ml = sine + n1;
        let mut mr = sine + (n1 * (1.0 - ww)) + (n2 * ww);
        let cutoff = f(c.cutoff, 440.0).clamp(1e-3, 1e6);
        let freq = |m: f32| (cutoff * libm::exp2f(m * fd * 24.0 / 12.0)).clamp(20.0, 20_000.0);
        let res = f(c.resonance, 0.5);
        self.input.set_for_block(SvfMode::Lowpass, [freq(ml), freq(mr)], [res; 2], rate_inv);
        let fb_freq = cutoff * libm::exp2f(31.02 / 12.0);
        self.feedback_filter.set_for_block(SvfMode::Lowpass, [fb_freq; 2], [0.55; 2], rate_inv);
        self.dc.retain();
        self.base_time = f(c.time, 0.3).clamp(0.002, 8.0) * self.rate as f32;
        ml *= pd;
        mr *= pd;
        let scale = 0.01225 * (self.base_time - 0.002) + 0.002;
        let (ml, mr) = (ml * scale, mr * scale);
        let playrate = f(c.playrate, 1.0).clamp(-16.0, 16.0);
        let feedback = f(c.feedback, 0.5);
        let mix = f(c.mix, 0.3).clamp(-8.0, 8.0);
        self.mod_l.set_target(ml);
        self.mod_r.set_target(mr);
        if self.started {
            self.playrate.set_target(playrate);
            self.feedback.set_target(feedback);
            self.mix.set_target(mix);
        } else {
            self.started = true;
            self.playrate.set_instant(playrate);
            self.feedback.set_instant(feedback);
            self.mix.set_instant(mix);
        }
        let low = f(c.low_cut, 13.75);
        self.high.set_for_block(SvfMode::Highpass, [low; 2], [0.55; 2], rate_inv);
        self.window = 256.0;
    }

    /// One sample of the floaty delay, dry and wet mixed, of one sample of sound; the controls are
    /// read at each control step.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], controls: &Controls) -> [f32; 2] {
        if self.k == 0 {
            self.control(controls);
        }
        let k = self.k;
        let playrate = self.playrate.at(k);
        let absrate = playrate.abs();
        let abs_head = self.head.abs();
        let adjusted = self.base_time * absrate;
        if abs_head >= adjusted {
            self.head = 0.0;
        }
        let mut read = adjusted;
        read -= if playrate >= 0.0 { self.head } else { read - self.head };
        let increment = if playrate >= 0.0 { absrate - 1.0 } else { absrate + 1.0 };
        self.head += increment;
        let min = FIR_N as f32;
        let read_l = (read + self.mod_l.at(k)).max(min);
        let read_r = (read + self.mod_r.at(k)).max(min);
        let smooth = if playrate == 1.0 {
            if !self.was_one {
                if self.head > 1.0 {
                    self.head -= 1.0;
                } else if self.head < 1.0 {
                    self.head += 1.0;
                }
                self.was_one = true;
            }
            1.0
        } else {
            self.was_one = false;
            if playrate < 0.0 {
                self.window = 512.0;
            }
            let w = self.window;
            let s = w.min(abs_head).min(w.min(adjusted - abs_head)).clamp(0.0, w);
            s / w
        };
        let heard = self.dc.step([self.read(0, read_l) * smooth, self.read(1, read_r) * smooth]);
        let input = self.input.step(x);
        let fb = self.feedback.at(k);
        let written = self.feedback_filter.step([input[0] + fb * heard[0], input[1] + fb * heard[1]]);
        let clip = |v: f32| {
            let v = v.clamp(-1.5, 1.5);
            v - 4.0 / 27.0 * v * v * v
        };
        for side in 0..2 {
            let v = clip(written[side]);
            self.lines[side][self.wp] = v;
        }
        self.wp = (self.wp + 1) & (LENGTH - 1);
        let wet = self.high.step(heard);
        let mix = self.mix.at(k);
        let out = [x[0] * (1.0 - mix) + wet[0] * mix, x[1] * (1.0 - mix) + wet[1] * mix];
        self.k += 1;
        if self.k == BLOCK {
            self.k = 0;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// At a playrate of 1 with no warp, an impulse comes back after the time.
    #[test]
    fn an_impulse_comes_back_after_the_time() {
        let mut delay = FloatyDelay::new(RATE);
        let c =
            Controls { time: 0.1, feedback: 0.0, cutoff: 20_000.0, resonance: 0.0, mix: 1.0, ..Controls::default() };
        let out: Vec<f32> =
            (0..12_000).map(|n| delay.next(if n == 1000 { [0.5; 2] } else { [0.0; 2] }, &c)[0]).collect();
        let loudest = (100..out.len()).max_by(|&a, &b| out[a].abs().total_cmp(&out[b].abs())).unwrap();
        assert!((loudest as i64 - 5800).abs() <= 2, "{loudest}");
    }

    /// The Cytomic low pass passes what is low and the high pass stops it.
    #[test]
    fn the_svf_passes_and_stops() {
        let (mut low, mut high) = (Svf::default(), Svf::default());
        low.set_for_block(SvfMode::Lowpass, [1000.0; 2], [0.5; 2], 1.0 / 48_000.0);
        high.set_for_block(SvfMode::Highpass, [1000.0; 2], [0.5; 2], 1.0 / 48_000.0);
        let (mut l, mut h) = ([0.0; 2], [0.0; 2]);
        for _ in 0..48_000 {
            l = low.step([1.0; 2]);
            h = high.step([1.0; 2]);
        }
        assert!((l[0] - 1.0).abs() < 1e-3 && h[0].abs() < 1e-3, "{l:?} {h:?}");
    }

    #[test]
    fn every_playrate_is_finite_and_heard() {
        for playrate in [-2.0f32, -0.5, 0.5, 1.0, 2.0, 4.0] {
            let mut delay = FloatyDelay::new(RATE);
            let c = Controls {
                playrate,
                pitch_depth: 0.5,
                filter_depth: 0.5,
                warp_width: 0.5,
                mix: 1.0,
                ..Controls::default()
            };
            let out: Vec<f32> = (0..48_000).map(|n| delay.next([libm::sinf(n as f32 * 0.03); 2], &c)[0]).collect();
            assert!(out.iter().all(|x| x.is_finite()));
            let level = (out[24_000..].iter().map(|x| x * x).sum::<f32>() / 24_000.0).sqrt();
            assert!(level > 0.01, "{playrate}: {level}");
        }
    }
}

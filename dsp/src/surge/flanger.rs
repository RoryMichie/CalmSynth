//! Surge XT's flanger, ported from sst-effects' Flanger.h (GPL-3.0-or-later; CREDITS.md,
//! section 1).
//!
//! Each channel has a delay line read by up to four combs, each tuned to a pitch (the base pitch,
//! then a spacing in semitones apart), its delay swept by an LFO of its own:
//!
//! ```text
//! base_i     = rate / (8.1758 2^((base pitch + spacing i) / 12))      samples, a comb's period
//! tap_i      = base_i (1 + lfo_i depth) + 1
//! combs      = sum_i weight_i line(tap_i)                (linear interpolation between samples)
//! fb         = softclip(clamp(feedback' combs, -1, 1)),  softclip(x) = 1.5 x - 0.5 x^3
//! fb         = fb - lowpass(fb)                          a one-pole of 0.4 damping
//! written    = input - fb
//! out        = softclip(clamp((1 + gain) (dry? input + mix combs), -1, 1))
//! out        = widened(out), the side times width / 3
//! ```
//!
//! The four modes: dry and combs; combs alone; dry and the combs arpeggiated, one comb at a time
//! stepping through them at the rate, each crossfaded into the next over the last tenth of its
//! turn; and the arpeggiated combs alone. The weights are 1 for each of the first `voices` combs
//! and the fraction of the next. The LFO is a sine (from an 8192-entry table), a triangle, a
//! sawtooth that falls back over its last 2 percent, a square with ramps 2 percent wide, a noise
//! that creeps towards a new random level each cycle, or a sample and hold of one; the random
//! levels are from -1 to 0, as Surge draws them (`rand01() - 1`). Each comb's phase starts a
//! quarter of a cycle on from the last, and the right channel's an eighth on from the left's.
//!
//! The feedback is scaled by heuristics of Surge's own: from the sweep's speed in samples a
//! second, the voices, and the mode, and the square root of the feedback control; the gain by the
//! mode, the voices, and the mix. All of it worked out once a block of 32 at its own count of
//! samples, its controls moved in a line across each block, so that it is the same whatever the
//! host's blocks.
//!
//! The feedback, damping, and mix are taken as they come, modulated past their ranges, as Surge
//! takes them: a feedback past 1 is no longer square-rooted and drives the feedback's clip
//! harder, and below 0 there is none; the damping is held to 0.01 to 0.99 only where it is used,
//! as Surge holds it; a mix past 1 adds more of the combs, below 0 takes them out of phase. For
//! safety alone the mix is held to 8 either way, the feedback and damping to 64, and something
//! not a number is the default.

use super::common::{Lag, Random};
use super::fx_modulated::{self as fx, BLOCK, Fader, Ramp};

/// Each line's length, Surge's `DELAY_SIZE`.
pub const LENGTH: usize = 32_768;
/// Combs a channel.
pub const COMBS: usize = 4;
const TABLE: usize = 8192;
const NOTE_ZERO: f64 = 8.175_798_915_643_71;

/// Surge's modes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Dry and combs, Surge's default.
    #[default]
    Classic,
    /// The combs alone.
    Doppler,
    /// Dry and the combs one at a time.
    ArpMix,
    /// The combs one at a time, alone.
    ArpSolo,
}

/// Surge's LFO waves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wave {
    #[default]
    Sine,
    Triangle,
    Saw,
    /// Surge's "Noise": a creep towards a new random level each cycle.
    Noise,
    /// A new random level each cycle, moved to across a block.
    SampleAndHold,
    Square,
}

/// The flanger's controls, in natural units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// Hertz.
    pub rate: f32,
    /// From 0 to 1 (held to 2): how far each comb's delay sweeps, a share of its period.
    pub depth: f32,
    /// How many combs, from 1 to 4, a fraction weighting the last.
    pub voices: f32,
    /// The first comb's pitch in hertz, and the semitones between combs.
    pub base_pitch: f32,
    pub spacing: f32,
    /// From 0 to 1.
    pub feedback: f32,
    /// From 0 to 1.
    pub damping: f32,
    /// The side's gain in dB, before Surge's third.
    pub width: f32,
    /// From -1 to 1.
    pub mix: f32,
}

impl Default for Controls {
    /// Surge's defaults: 0.25 Hz, full depth, four combs at middle C (261.6 Hz) in unison, no
    /// feedback, damping 10 percent, a mix of 0.8.
    fn default() -> Self {
        Self {
            rate: 0.25,
            depth: 1.0,
            voices: 4.0,
            base_pitch: 261.625_58,
            spacing: 0.0,
            feedback: 0.0,
            damping: 0.1,
            width: 0.0,
            mix: 0.8,
        }
    }
}

/// Surge's flanger.
pub struct Flanger {
    lines: [Vec<f32>; 2],
    heads: [usize; 2],
    phases: [[f32; COMBS]; 2],
    long_phase: [f32; 2],
    lowpass: [f32; 2],
    lfo: [[Ramp; COMBS]; 2],
    base: [[Ramp; COMBS]; 2],
    held: [[f32; COMBS]; 2],
    weights: [[f32; COMBS]; 2],
    depth: Ramp,
    mix: Ramp,
    voices: Ramp,
    feedback: Ramp,
    damping: Ramp,
    zero_pitch: Lag,
    have_processed: bool,
    width: Fader,
    width_started: bool,
    random: Random,
    rate: f64,
    k: usize,
    mode: Mode,
    wave: Wave,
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

impl Flanger {
    /// Samples of storage a flanger takes.
    pub const fn storage() -> usize {
        2 * LENGTH
    }

    pub fn new(rate: f64, mode: Mode, wave: Wave) -> Self {
        let _ = sine_table();
        Self::fresh(rate, mode, wave, [vec![0.0; LENGTH], vec![0.0; LENGTH]])
    }

    fn fresh(rate: f64, mode: Mode, wave: Wave, lines: [Vec<f32>; 2]) -> Self {
        let mut phases = [[0.0; COMBS]; 2];
        for (c, channel) in phases.iter_mut().enumerate() {
            for (i, phase) in channel.iter_mut().enumerate() {
                *phase = ((i as f64 + 0.5 * c as f64) / COMBS as f64) as f32;
            }
        }
        Self {
            lines,
            heads: [0; 2],
            phases,
            long_phase: [0.0, 0.5],
            lowpass: [0.0; 2],
            lfo: [[Ramp::default(); COMBS]; 2],
            base: [[Ramp::default(); COMBS]; 2],
            held: [[0.0; COMBS]; 2],
            weights: [[0.0; COMBS]; 2],
            depth: Ramp::default(),
            mix: Ramp::default(),
            voices: Ramp::default(),
            feedback: Ramp::default(),
            damping: Ramp::default(),
            zero_pitch: Lag::new(0.004),
            have_processed: false,
            width: Fader::default(),
            width_started: false,
            random: Random::new(0x5eed_f1a9),
            rate,
            k: 0,
            mode,
            wave,
        }
    }

    /// Silence, as when it was made: Surge's `initialize`.
    pub fn clear(&mut self) {
        let mut lines = std::mem::take(&mut self.lines);
        for line in &mut lines {
            line.fill(0.0);
        }
        *self = Self::fresh(self.rate, self.mode, self.wave, lines);
    }

    fn read(&self, c: usize, by: f32) -> f32 {
        let line = &self.lines[c];
        let whole = by.min((LENGTH - 2) as f32);
        let whole = if whole.is_nan() { 0 } else { (whole as i32).max(0) as usize };
        let frac = by - whole as f32;
        let k = self.heads[c];
        let k0 = (k + LENGTH - whole - 1) & (LENGTH - 1);
        let k1 = (k + LENGTH - whole) & (LENGTH - 1);
        line[k0] * frac + line[k1] * (1.0 - frac)
    }

    /// The first part of Surge's `processBlock`: the block's controls.
    fn control(&mut self, c: &Controls) {
        let f = fx::finite;
        let pitch_of = |hz: f32| 69.0 + 12.0 * libm::log2f(f(hz, 261.6).max(1e-3) / 440.0);
        let v0 = pitch_of(c.base_pitch);
        if !self.have_processed {
            if v0 > 0.0 {
                self.have_processed = true;
            }
            self.zero_pitch = Lag::new(0.004);
            self.zero_pitch.set(v0);
            self.zero_pitch.instantize();
        }
        let rate_log = libm::log2f(f(c.rate, 1.0).max(1e-6)).clamp(-8.0, 10.0);
        let rate = fx::envelope_rate_linear(-rate_log, self.rate);
        for phase in &mut self.long_phase {
            *phase += rate;
            if *phase >= COMBS as f32 {
                *phase -= COMBS as f32;
            }
        }
        let depth = f(c.depth, 1.0).clamp(0.0, 2.0);
        self.zero_pitch.set(v0);
        self.zero_pitch.process();
        let v0 = self.zero_pitch.v;
        let spacing = f(c.spacing, 0.0);
        let arp = matches!(self.mode, Mode::ArpMix | Mode::ArpSolo);
        let table = sine_table();
        let mut average = 0.0f32;
        for ch in 0..2 {
            for i in 0..COMBS {
                let mut reset = false;
                self.phases[ch][i] += rate;
                if self.phases[ch][i] > 1.0 {
                    reset = true;
                    self.phases[ch][i] -= 1.0;
                }
                let mut phase = self.phases[ch][i];
                if arp {
                    phase = self.long_phase[ch] - (self.long_phase[ch] as i32) as f32;
                }
                let out = match self.wave {
                    Wave::Sine => {
                        let ps = phase * TABLE as f32;
                        let psi = ps as usize;
                        let psf = ps - psi as f32;
                        let psn = (psi + 1) & (TABLE - 1);
                        table[psi & (TABLE - 1)] * (1.0 - psf) + psf * table[psn]
                    }
                    Wave::Triangle => 2.0 * (2.0 * phase - 1.0).abs() - 1.0,
                    Wave::Saw => {
                        let cut = 0.98f32;
                        if phase < cut {
                            (phase / cut) * 2.0 - 1.0
                        } else {
                            (1.0 - (phase - cut) / (1.0 - cut)) * 2.0 - 1.0
                        }
                    }
                    Wave::Square => {
                        let cut = 0.02f32;
                        let m = 2.0 / cut;
                        let c2 = cut / 2.0;
                        if phase < 0.5 - c2 {
                            1.0
                        } else if phase >= 0.5 + c2 && phase <= 1.0 - cut {
                            -1.0
                        } else if phase > 0.5 - c2 && phase < 0.5 + c2 {
                            -m * phase + m / 2.0
                        } else {
                            m * phase - 2.0 * m + m + 1.0
                        }
                    }
                    Wave::Noise | Wave::SampleAndHold => {
                        if reset {
                            self.held[ch][i] = self.random.unit() - 1.0;
                        }
                        if self.wave == Wave::Noise {
                            let cv = self.lfo[ch][i].v;
                            cv + (self.held[ch][i] - cv) * rate * 2.0
                        } else {
                            self.held[ch][i]
                        }
                    }
                };
                self.lfo[ch][i].new_value(out);
                let pitch = v0 + spacing * i as f32;
                let mut nv = (self.rate / NOTE_ZERO) as f32 * libm::exp2f(-pitch / 12.0);
                let most = nv * (1.0 + depth) + 1.0;
                if most >= LENGTH as f32 {
                    nv = nv * 0.999 * LENGTH as f32 / most;
                }
                self.base[ch][i].new_value(nv);
                average += self.base[ch][i].new_v;
            }
        }
        average /= (2 * COMBS) as f32;
        self.zero_pitch.process();

        let approx = rate * self.rate as f32 / BLOCK as f32 * average * depth;
        self.depth.new_value(depth);
        self.mix.new_value(f(c.mix, 0.8).clamp(-8.0, 8.0));
        let voices = f(c.voices, 4.0).clamp(1.0, 4.0);
        self.voices.new_value(voices);
        let mut scale = 0.4 * libm::sqrtf((approx.clamp(2.0, 60.0) + 30.0) / 100.0);
        match self.mode {
            Mode::Classic | Mode::Doppler => scale += (3.0 - (self.voices.v - 1.0)) * 0.45 / 3.0,
            // Surge's switch falls through from the solo arpeggio to the mixed one.
            Mode::ArpSolo => scale += 0.2 + 0.3,
            Mode::ArpMix => scale += 0.3,
        }
        let mut fbv = f(c.feedback, 0.0).clamp(-64.0, 64.0);
        if matches!(self.wave, Wave::Saw | Wave::SampleAndHold) {
            scale *= 0.7;
        }
        if fbv > 0.0 && fbv < 1.0 {
            fbv = libm::sqrtf(fbv);
        }
        self.feedback.new_value(scale * fbv);
        self.damping.new_value(0.4 * f(c.damping, 0.1).clamp(-64.0, 64.0));

        for ch in 0..2 {
            self.weights[ch] = [0.0; COMBS];
            if arp {
                let mut ilp = self.long_phase[ch] as usize;
                let flp = self.long_phase[ch] - ilp as f32;
                if ilp >= COMBS {
                    ilp = 0;
                }
                if flp > 0.9 {
                    let dt = (flp - 0.9) * 10.0;
                    self.weights[ch][ilp] = libm::sqrtf(1.0 - dt);
                    self.weights[ch][(ilp + 1) % COMBS] = libm::sqrtf(dt);
                } else {
                    self.weights[ch][ilp] = 1.0;
                }
            } else {
                self.weights[ch][0] = 1.0;
                let mut i = 0;
                while (i as f32) < voices && i < COMBS {
                    self.weights[ch][i] = 1.0;
                    i += 1;
                }
                let li = voices as usize;
                if li < COMBS {
                    self.weights[ch][li] = voices - li as f32;
                }
            }
        }

        let width = super::db_to_linear(f(c.width, 0.0).clamp(-96.0, 96.0)) * (1.0 / 3.0);
        if self.width_started {
            self.width.set_target_smoothed(width);
        } else {
            self.width_started = true;
            self.width.set_instant(width);
        }
    }

    /// One sample of the flanger, its output whole, of one sample of sound; the controls are read
    /// at each control step.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], controls: &Controls) -> [f32; 2] {
        if self.k == 0 {
            self.control(controls);
        }
        let mut combs = [0.0f32; 2];
        for c in 0..2 {
            for i in 0..COMBS {
                if self.weights[c][i] > 0.0 {
                    let tap = self.base[c][i].v * (1.0 + self.lfo[c][i].v * self.depth.v) + 1.0;
                    combs[c] += self.weights[c][i] * self.read(c, tap);
                }
                self.lfo[c][i].process();
                self.base[c][i].process();
            }
        }
        let mut fb = [0.0f32; 2];
        if self.feedback.v > 0.0 {
            let df = self.damping.v.clamp(0.01, 0.99);
            for c in 0..2 {
                let mut v = (self.feedback.v * combs[c]).clamp(-1.0, 1.0);
                v = 1.5 * v - 0.5 * v * v * v;
                self.lowpass[c] = self.lowpass[c] * (1.0 - df) + v * df;
                fb[c] = v - self.lowpass[c];
            }
        }
        for c in 0..2 {
            self.heads[c] = (self.heads[c] + 1) & (LENGTH - 1);
            let head = self.heads[c];
            self.lines[c][head] = x[c] - fb[c];
        }
        let dry = if matches!(self.mode, Mode::Doppler | Mode::ArpSolo) { 0.0 } else { 1.0 };
        let voices = self.voices.v;
        let mut gain = match self.mode {
            Mode::Classic => -1.0 / libm::sqrtf(7.0 - voices),
            Mode::Doppler => -1.0 / libm::sqrtf(8.0 - voices),
            Mode::ArpMix => -1.0 / libm::sqrtf(6.0),
            Mode::ArpSolo => -1.0 / libm::sqrtf(7.0),
        };
        gain -= 0.07 * self.mix.v;
        let mut out = [0.0f32; 2];
        for c in 0..2 {
            let o = ((1.0 + gain) * (dry * x[c] + self.mix.v * combs[c])).clamp(-1.0, 1.0);
            out[c] = 1.5 * o - 0.5 * o * o * o;
        }
        for ramp in [&mut self.depth, &mut self.mix, &mut self.feedback, &mut self.damping, &mut self.voices] {
            ramp.process();
        }
        let out = fx::widen(out, self.width.at(self.k));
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

    /// With no depth, one comb, combs alone: an impulse comes back after the comb's period, a
    /// two samples on: a sample for its tap of base + 1, and one as it reads before it writes.
    #[test]
    fn a_still_comb_delays_by_its_period() {
        let mut flanger = Flanger::new(RATE, Mode::Doppler, Wave::Sine);
        let c = Controls { depth: 0.0, voices: 1.0, base_pitch: 480.0, mix: 1.0, width: 0.0, ..Controls::default() };
        let out: Vec<f32> =
            (0..4_000).map(|n| flanger.next(if n == 1000 { [0.5; 2] } else { [0.0; 2] }, &c)[0]).collect();
        let loudest = (0..out.len()).max_by(|&a, &b| out[a].abs().total_cmp(&out[b].abs())).unwrap();
        assert_eq!(loudest, 1000 + 100 + 2, "{loudest}");
    }

    /// Feedback makes the comb ring: an impulse comes back again and again.
    #[test]
    fn feedback_rings() {
        let run = |feedback: f32| {
            let mut flanger = Flanger::new(RATE, Mode::Doppler, Wave::Sine);
            let c =
                Controls { depth: 0.0, voices: 1.0, base_pitch: 480.0, feedback, damping: 0.0, ..Controls::default() };
            let out: Vec<f32> =
                (0..4_000).map(|n| flanger.next(if n == 1000 { [0.5; 2] } else { [0.0; 2] }, &c)[0]).collect();
            out[1_350..1_500].iter().map(|x| x.abs()).fold(0.0f32, f32::max)
        };
        assert_eq!(run(0.0), 0.0);
        assert!(run(0.9) > 0.01, "{}", run(0.9));
    }

    #[test]
    fn every_wave_and_mode_is_finite() {
        for mode in [Mode::Classic, Mode::Doppler, Mode::ArpMix, Mode::ArpSolo] {
            for wave in [Wave::Sine, Wave::Triangle, Wave::Saw, Wave::Noise, Wave::SampleAndHold, Wave::Square] {
                let mut flanger = Flanger::new(RATE, mode, wave);
                let c = Controls { rate: 5.0, feedback: 1.0, ..Controls::default() };
                for n in 0..20_000 {
                    let y = flanger.next([libm::sinf(n as f32 * 0.03); 2], &c);
                    assert!(y[0].is_finite() && y[0].abs() <= 1.0);
                }
            }
        }
    }
}

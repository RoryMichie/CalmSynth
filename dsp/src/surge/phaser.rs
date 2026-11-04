//! Surge XT's phaser, ported from sst-effects' Phaser.h and sst-basic-blocks' FXModControl.h
//! (GPL-3.0-or-later; CREDITS.md, section 1).
//!
//! Each channel runs its sound, with its own output fed back, through a chain of all-pass
//! biquads, each of Q 1 + 0.8 sharpness, swept by an LFO; then through a tone filter, a low pass
//! or a high pass by the tone's sign; then it is widened and mixed with the dry sound:
//!
//! ```text
//! d        = clamp(input + 0.95 feedback d, -32, 32)
//! d        = allpass_n(... allpass_1(d))
//! out      = dry (1 - mix) + widened(hp(lp(d))) mix
//! stage i  at 440 2^(2 center + spread 2^(2 (i + 1) / n) + (2 / (i + 1)) lfo) Hz
//! ```
//!
//! The LFO (FXModControl) has seven waves: sine (from an 8192-entry table), triangle, Surge's ramp
//! (rising over 98 percent of the cycle and falling over the rest), its saw (the ramp upside
//! down), a square whose edges each have a ramp half of one percent wide and then a jump, a noise
//! that creeps towards a new random level each cycle, and a sample and hold. The right channel's
//! phase is a quarter of a cycle times the stereo control on from the left's; the random waves
//! draw a level for each side and the stereo control, cubed, sets how far apart they stay. With
//! the rate switched off, the LFO stands still at a phase the rate's control sets.
//!
//! Surge works this out once every 8 blocks of 32, 256 samples, the LFO moving 8 blocks' worth;
//! and as it never steps its LFO's lines between, the stages hear the LFO's value of the step
//! before. The all-passes' coefficients glide by a one-pole lag every sample, the feedback in a
//! line over the 256 samples, the tone's cutoffs follow the tone of the step before; the mix moves
//! a quarter of the way to what is asked each block, and the width's line, set every 256 samples,
//! is run again in each of the 8 blocks, as Surge's is. All counted at its own samples, so that it
//! is the same whatever the host's blocks.
//!
//! "Legacy" (Surge's 1 stage) sets four all-passes at fixed centres and spans, but runs only the
//! first of each channel, as Surge's loop over stages does.

use super::common::Random;
use super::fx_modulated::{self as fx, BLOCK, Biquad, Fader, Ramp};

/// The most stages.
pub const MOST_STAGES: usize = 16;
/// Blocks between control steps, Surge's `slowrate`.
const SLOW: usize = 8;
const TABLE: usize = 8192;

/// The LFO's waves, in Surge's order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wave {
    #[default]
    Sine,
    Triangle,
    /// Surge's "Ramp": rises over 98 percent of the cycle, falls over the rest.
    Ramp,
    /// Surge's "Saw": the ramp upside down.
    Saw,
    Square,
    Noise,
    SampleAndHold,
}

/// sst-basic-blocks' FXModControl, as Surge's phaser has it: two random levels a side.
#[derive(Clone, Copy, Debug)]
pub struct ModLfo {
    phase: f32,
    targets: [f32; 4],
    values: [Ramp; 4],
    depth: Ramp,
    random: Random,
}

impl ModLfo {
    pub fn new(seed: u64) -> Self {
        Self {
            phase: 0.0,
            targets: [0.0; 4],
            values: [Ramp::default(); 4],
            depth: Ramp::default(),
            random: Random::new(seed),
        }
    }

    fn table() -> &'static [f32; TABLE] {
        static SINE: std::sync::OnceLock<Box<[f32; TABLE]>> = std::sync::OnceLock::new();
        SINE.get_or_init(|| {
            let mut table = Box::new([0.0f32; TABLE]);
            for (i, x) in table.iter_mut().enumerate() {
                *x = libm::sin(std::f64::consts::TAU * i as f64 / TABLE as f64) as f32;
            }
            table
        })
    }

    /// Surge's `processStartOfBlock`.
    pub fn start_block(&mut self, wave: Wave, rate: f32, depth: f32, phase_offset: f32, width: f32) {
        let mut reset = false;
        let mut thisrate = rate.max(0.0);
        let width = width.clamp(0.0, 1.0);
        let mut first;
        if thisrate > 0.0 {
            self.phase = (self.phase + thisrate) % 1.0;
            first = self.phase + phase_offset;
        } else {
            first = phase_offset;
            if matches!(wave, Wave::Noise | Wave::SampleAndHold) {
                first *= 16.0;
                if first as i32 != self.phase as i32 {
                    reset = true;
                    self.phase = (first as i32) as f32;
                }
            }
        }
        let phases: [f32; 4] = std::array::from_fn(|i| (first + i as f32 * width * 0.25) % 1.0);
        if thisrate > 0.0 && phases[0] - thisrate <= 0.0 {
            reset = true;
        }
        let table = Self::table();
        let saw = |p: f32| {
            let cut = 0.98f32;
            if p > cut { 2.0 * (1.0 - (p - cut) / (1.0 - cut)) - 1.0 } else { (p / cut) * 2.0 - 1.0 }
        };
        match wave {
            Wave::Sine => {
                for i in 0..4 {
                    let ps = phases[i] * TABLE as f32;
                    let psi = ps as i32;
                    let psn = (psi + 1) as usize & (TABLE - 1);
                    let psf = ps - psi as f32;
                    let v = table[psi as usize & (TABLE - 1)] * (1.0 - psf) + psf * table[psn];
                    self.values[i].new_value(v);
                }
            }
            Wave::Triangle => {
                for i in 0..4 {
                    self.values[i].new_value(2.0 * (2.0 * phases[i] - 1.0).abs() - 1.0);
                }
            }
            Wave::Ramp => {
                for i in 0..4 {
                    self.values[i].new_value(saw(phases[i]));
                }
            }
            Wave::Saw => {
                for i in 0..4 {
                    self.values[i].new_value(-saw(phases[i]));
                }
            }
            Wave::Square => {
                let (cut, m) = (0.01f32, 100.0f32);
                for i in 0..4 {
                    let p = phases[i];
                    let v = if p < 0.5 - cut {
                        1.0
                    } else if p <= 0.5 {
                        -m * p + m / 2.0
                    } else if p < 1.0 - cut {
                        -1.0
                    } else {
                        m * p - m + 1.0
                    };
                    self.values[i].new_value(v);
                }
            }
            Wave::SampleAndHold | Wave::Noise => {
                if reset {
                    for t in &mut self.targets {
                        *t = 2.0 * self.random.unit() - 1.0;
                    }
                }
                if wave == Wave::Noise && rate == 0.0 {
                    thisrate = phases[0] * 0.98;
                }
                let cubed = width * width * width;
                let wih = (1.0 - cubed) * 0.5;
                for i in [0, 2] {
                    let diff = wih * (self.targets[i + 1] - self.targets[i]);
                    let (left, right) = (self.targets[i] + diff, self.targets[i + 1] - diff);
                    if wave == Wave::SampleAndHold || thisrate >= 0.98 {
                        self.values[i].new_value(left);
                        self.values[i + 1].new_value(right);
                    } else {
                        let (cl, cr) = (self.values[i].v, self.values[i + 1].v);
                        self.values[i].new_value((cl + (left - cl) * thisrate * 2.0).clamp(-1.0, 1.0));
                        self.values[i + 1].new_value((cr + (right - cr) * thisrate * 2.0).clamp(-1.0, 1.0));
                    }
                }
            }
        }
        self.depth.new_value(depth);
    }

    /// The left and right values as they stand, Surge's `valueStereo`.
    pub fn stereo(&self) -> [f32; 2] {
        [self.values[0].v * self.depth.v, self.values[1].v * self.depth.v]
    }
}

/// The phaser's controls, in Surge's units where they have none more natural.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// From -1 to 1: the stages' centre, 2 octaves either way of their places.
    pub center: f32,
    /// From -1 to 1.
    pub feedback: f32,
    /// From -1 to 1: the all-passes' Q is 1 + 0.8 sharpness.
    pub sharpness: f32,
    /// Hertz.
    pub rate: f32,
    /// From 0 to 1.
    pub depth: f32,
    /// From 0 to 1: how far apart the two sides' LFOs are.
    pub stereo: f32,
    pub mix: f32,
    /// The side's gain in dB.
    pub width: f32,
    /// From 0 to 1: how far apart the stages are.
    pub spread: f32,
    /// From -1 to 1: below 0 a low pass closes from 5.3 kHz, above 0 a high pass opens from 16 Hz.
    pub tone: f32,
    /// Where the LFO stands, from 0 to 1, when its rate is off.
    pub phase: f32,
}

impl Default for Controls {
    /// Surge's defaults: everything at 0 but the rate, 1 Hz, the mix, half, and the phase, where
    /// Surge's rate control of 0 puts it with the rate off, (0 + 7) / 16.
    fn default() -> Self {
        Self {
            center: 0.0,
            feedback: 0.0,
            sharpness: 0.0,
            rate: 1.0,
            depth: 0.0,
            stereo: 0.0,
            mix: 0.5,
            width: 0.0,
            spread: 0.0,
            tone: 0.0,
            phase: 0.4375,
        }
    }
}

/// What sets the phaser's structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Modes {
    /// From 1 to 16; 1 is Surge's legacy mode.
    pub stages: usize,
    pub wave: Wave,
    /// The LFO stands still, its phase set by the phase control: Surge's rate deactivated.
    pub stopped: bool,
    /// The tone filter is in: Surge's tone not deactivated.
    pub tone: bool,
}

impl Default for Modes {
    /// Surge's: four stages, a sine, and the rate and tone both off, as Surge leaves every
    /// deactivatable parameter its phaser does not set otherwise.
    fn default() -> Self {
        Self { stages: 4, wave: Wave::Sine, stopped: true, tone: false }
    }
}

const LEGACY_FREQ: [f32; 4] = [1.5 / 12.0, 19.5 / 12.0, 35.0 / 12.0, 50.0 / 12.0];
const LEGACY_SPAN: [f32; 4] = [2.0, 1.5, 1.0, 0.5];

/// Surge's phaser.
pub struct Phaser {
    stages: [Biquad; 2 * MOST_STAGES],
    lp: Biquad,
    hp: Biquad,
    lfo: ModLfo,
    feedback: Ramp,
    tone: Ramp,
    width: Fader,
    mix: Fader,
    started: bool,
    d: [f32; 2],
    modes: Modes,
    rate: f64,
    /// The sample within the block and the block within the 8.
    k: usize,
    bi: usize,
}

impl Phaser {
    pub fn new(rate: f64, modes: Modes) -> Self {
        let _ = ModLfo::table();
        Self {
            stages: [Biquad::default(); 2 * MOST_STAGES],
            lp: Biquad::default(),
            hp: Biquad::default(),
            lfo: ModLfo::new(0x9a5e_7f11),
            feedback: Ramp::default(),
            tone: Ramp::default(),
            width: Fader::default(),
            mix: Fader::default(),
            started: false,
            d: [0.0; 2],
            modes: Modes { stages: modes.stages.clamp(1, MOST_STAGES), ..modes },
            rate,
            k: 0,
            bi: 0,
        }
    }

    /// Silence, as when it was made.
    pub fn clear(&mut self) {
        *self = Self::new(self.rate, self.modes);
    }

    /// Surge's `setvars`, every 8 blocks.
    fn control(&mut self, c: &Controls) {
        let f = fx::finite;
        let n = self.modes.stages;
        let rate_hz = f(c.rate, 1.0).max(1e-6);
        let rate = fx::envelope_rate_linear(-libm::log2f(rate_hz), self.rate) * SLOW as f32;
        let depth = f(c.depth, 0.0).clamp(0.0, 2.0);
        let stereo = f(c.stereo, 0.0).clamp(0.0, 1.0);
        if self.modes.stopped {
            self.lfo.start_block(self.modes.wave, 0.0, depth, f(c.phase, 0.0).clamp(0.0, 1.0), stereo);
        } else {
            self.lfo.start_block(self.modes.wave, rate, depth, 0.0, stereo);
        }
        let lfo = self.lfo.stereo();
        let center = f(c.center, 0.0);
        let q = f64::from(1.0 + 0.8 * f(c.sharpness, 0.0));
        let omega = |octaves: f32| fx::omega(440.0 * libm::exp2f(octaves.clamp(-30.0, 30.0)), self.rate);
        if n < 2 {
            for i in 0..2 {
                for side in 0..2 {
                    let w = omega(2.0 * center + LEGACY_FREQ[i] + LEGACY_SPAN[i] * lfo[side]);
                    self.stages[2 * i + side].all_pass(w, q);
                }
            }
        } else {
            let spread = f(c.spread, 0.0);
            for i in 0..n {
                let place = libm::powf(2.0, (i as f32 + 1.0) * 2.0 / n as f32);
                for side in 0..2 {
                    let w = omega(2.0 * center + spread * place + 2.0 / (i as f32 + 1.0) * lfo[side]);
                    self.stages[2 * i + side].all_pass(w, q);
                }
            }
        }
        self.feedback.new_value_over(0.95 * f(c.feedback, 0.0), BLOCK * SLOW);
        self.tone.new_value(f(c.tone, 0.0).clamp(-1.0, 1.0));
        let width = super::db_to_linear(f(c.width, 0.0).clamp(-96.0, 96.0));
        let (clo, cmid, chi) = (-12.0f32, 67.0f32, -33.0f32);
        let (mut hp_cut, mut lp_cut) = (chi, cmid);
        let tone = self.tone.v;
        if tone > 0.0 {
            hp_cut = tone * (cmid - chi) + chi;
        } else {
            lp_cut = -tone * (clo - cmid) + cmid;
        }
        self.lp.low_pass(omega(lp_cut / 12.0 - 2.0), 0.707);
        self.hp.high_pass(omega(hp_cut / 12.0 - 2.0), 0.707);
        if self.started {
            self.width.set_target_smoothed(width);
        } else {
            self.width.set_instant(width);
            self.lp.instantize();
            self.hp.instantize();
        }
    }

    /// One sample of the phaser, dry and wet mixed, of one sample of sound; the controls are read
    /// at each control step.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], controls: &Controls) -> [f32; 2] {
        if self.k == 0 {
            if self.bi == 0 {
                self.control(controls);
            }
            let mix = fx::finite(controls.mix, 0.5).clamp(0.0, 1.0);
            if self.started {
                self.mix.set_target_smoothed(mix);
            } else {
                self.mix.set_instant(mix);
                self.started = true;
            }
        }
        self.feedback.process();
        self.tone.process();
        let fb = self.feedback.v;
        let mut wet = [0.0f32; 2];
        for side in 0..2 {
            let mut d = (x[side] + self.d[side] * fb).clamp(-32.0, 32.0);
            for stage in 0..self.modes.stages {
                d = self.stages[2 * stage + side].process_mono(d);
            }
            self.d[side] = d;
            wet[side] = d;
        }
        let k = self.k;
        if self.modes.tone {
            wet = self.lp.process(wet);
            wet = self.hp.process(wet);
        }
        let wet = fx::widen(wet, self.width.at(k));
        let mix = self.mix.at(k);
        let out = [x[0] * (1.0 - mix) + wet[0] * mix, x[1] * (1.0 - mix) + wet[1] * mix];
        self.k += 1;
        if self.k == BLOCK {
            self.k = 0;
            self.bi = (self.bi + 1) % SLOW;
            if self.modes.tone {
                self.lp.flush();
                self.hp.flush();
            }
            for stage in &mut self.stages[..2 * self.modes.stages] {
                stage.flush();
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// All-passes pass every frequency's level: with the tone out, a still LFO, and no feedback,
    /// the wet sound alone of a sine is as loud as the sine.
    #[test]
    fn the_stages_pass_every_level() {
        let mut phaser = Phaser::new(RATE, Modes { tone: false, stages: 8, ..Modes::default() });
        let c = Controls { mix: 1.0, ..Controls::default() };
        let out: Vec<f32> = (0..48_000).map(|n| phaser.next([libm::sinf(n as f32 * 0.1); 2], &c)[0]).collect();
        let level = (out[24_000..].iter().map(|x| x * x).sum::<f32>() / 24_000.0).sqrt();
        assert!((level - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.01, "{level}");
    }

    /// Half mixed, the stages' phase cancels the dry sound at notches: a sweep of the centre moves
    /// how loud a steady sine comes out.
    #[test]
    fn half_mixed_it_notches() {
        let level = |center: f32| {
            let mut phaser = Phaser::new(RATE, Modes { tone: false, ..Modes::default() });
            let c = Controls { center, ..Controls::default() };
            let out: Vec<f32> = (0..24_000).map(|n| phaser.next([libm::sinf(n as f32 * 0.1); 2], &c)[0]).collect();
            (out[12_000..].iter().map(|x| x * x).sum::<f32>() / 12_000.0).sqrt()
        };
        let levels: Vec<f32> = (-10..=10).map(|c| level(c as f32 / 10.0)).collect();
        let (low, high) = levels.iter().fold((f32::MAX, 0.0f32), |(l, h), &x| (l.min(x), h.max(x)));
        assert!(low < 0.3 * high, "{levels:?}");
    }

    #[test]
    fn every_wave_is_bounded_and_the_lfo_holds_where_stopped() {
        for wave in [Wave::Sine, Wave::Triangle, Wave::Ramp, Wave::Saw, Wave::Square, Wave::Noise, Wave::SampleAndHold]
        {
            let mut lfo = ModLfo::new(1);
            for _ in 0..1000 {
                lfo.start_block(wave, 0.01, 1.0, 0.0, 0.5);
                let [l, r] = lfo.stereo();
                assert!(l.abs() <= 1.0 && r.abs() <= 1.0, "{wave:?}");
            }
        }
        let mut lfo = ModLfo::new(1);
        lfo.start_block(Wave::Sine, 0.0, 1.0, 0.25, 0.0);
        lfo.start_block(Wave::Sine, 0.0, 1.0, 0.25, 0.0);
        assert!((lfo.stereo()[0] - 1.0).abs() < 1e-6);
    }
}

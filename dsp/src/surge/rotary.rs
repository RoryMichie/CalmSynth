//! Surge XT's rotary speaker, ported from sst-effects' RotarySpeaker.h (GPL-3.0-or-later;
//! CREDITS.md, section 1).
//!
//! A Leslie cabinet: the sound, made mono (and driven through a waveshaper, where the drive is
//! on), is split at 800 Hz by an LP2B crossover. The top goes to a horn spinning in front of two
//! listeners, heard through a delay line whose length is the distance from the horn to each ear,
//! read between samples through Surge's sinc, and through a tremolo of the horn's angle to each;
//! the bottom is split again at 200 Hz, and what is between 200 and 800 Hz is swung in level by
//! the rotor, slower than the horn:
//!
//! ```text
//! horn       at (r, i) = a unit circle turning at the horn rate, moved once a block
//! length L   = |(-1 - r, -2 - i)|,  length R = |(1 - r, -2 - i)|
//! delay      = rate 0.0018 doppler length                (in samples, moved across the block)
//! tremolo    = (1 - a) + a (the horn's direction towards the ear),  a = 0.6 tremolo
//! bass       = below 200 + (200 to 800) (0.6 rotor + 0.3)
//! wet        = tremolo horn(delay) + bass
//! out        = dry (1 - mix) + widened(wet) mix
//! ```
//!
//! The mix is taken as it comes, modulated past 0 to 1, as Surge's takes it: past 1 the dry
//! sound is taken out of phase, below 0 the wet; for safety alone it is held to 8 either way.
//!
//! The drive's waveshaper is one of eight of Surge's, scaled by Surge's own empirical gain
//! tweaks and compensations. Its controls are worked out once a block of 32, at its own count of
//! samples, so that it is the same whatever the host's blocks.
//!
//! The horn's line is read as Surge reads it, its taps one place of the sinc table on from the
//! fraction's own (`sinctable1X[sinc + 12 - i]`).

use super::common::Lag;
use super::fx_modulated::{self as fx, BLOCK, Biquad, Fader, Ramp};
use super::tables::{FIR_M, FIR_N, sinc};
use super::waveshapers::{self, Shape, State};

/// The line's length, Surge's `maxDelayLength`.
pub const LENGTH: usize = 1 << 18;

/// The drive's waveshapers, in Surge's order.
pub const SHAPES: [Shape; 8] =
    [Shape::Soft, Shape::Hard, Shape::Asym, Shape::Sine, Shape::Digital, Shape::Ojd, Shape::FullWave, Shape::FuzzSoft];

/// The rotary speaker's controls, in natural units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// How fast the horn turns, in hertz.
    pub horn_rate: f32,
    /// From 0 to 1: how far the horn's distance bends the pitch.
    pub doppler: f32,
    /// From 0 to 1: how far the horn's angle swings the level.
    pub tremolo: f32,
    /// How fast the rotor turns, a share of the horn's rate, from 0 to 2.
    pub rotor_rate: f32,
    /// From 0 to 1, where the drive is on.
    pub drive: f32,
    /// The side's gain in dB.
    pub width: f32,
    pub mix: f32,
}

impl Default for Controls {
    /// Surge's defaults: the horn at 1 Hz, no doppler, tremolo, or rotor, no drive, a third mixed.
    fn default() -> Self {
        Self { horn_rate: 1.0, doppler: 0.0, tremolo: 0.0, rotor_rate: 0.0, drive: 0.0, width: 0.0, mix: 0.33 }
    }
}

/// Surge's quadrature oscillator, `SurgeQuadrOsc<float>`.
#[derive(Clone, Copy, Debug)]
struct Quadrature {
    r: f32,
    i: f32,
    dr: f32,
    di: f32,
}

impl Quadrature {
    fn new() -> Self {
        Self { r: 0.0, i: -1.0, dr: 0.0, di: 0.0 }
    }

    fn set_rate(&mut self, w: f64) {
        self.dr = libm::cos(w) as f32;
        self.di = libm::sin(w) as f32;
        let n = 1.0 / libm::sqrt(f64::from(self.r) * f64::from(self.r) + f64::from(self.i) * f64::from(self.i));
        self.r = (f64::from(self.r) * n) as f32;
        self.i = (f64::from(self.i) * n) as f32;
    }

    fn process(&mut self) {
        let (lr, li) = (self.r, self.i);
        self.r = self.dr * lr - self.di * li;
        self.i = self.dr * li + self.di * lr;
    }
}

/// Surge's rotary speaker.
pub struct Rotary {
    line: Vec<f32>,
    wpos: usize,
    xover: Biquad,
    lowbass: Biquad,
    lfo: Quadrature,
    lf_lfo: Quadrature,
    delay: [Ramp; 2],
    horn: [Ramp; 2],
    drive: Lag,
    width: Fader,
    mix: Fader,
    state: State,
    shape: Shape,
    driven: bool,
    gain_tweak: f32,
    gain_comp: f32,
    rate: f64,
    k: usize,
    started: bool,
}

impl Rotary {
    /// Samples of storage a rotary speaker takes.
    pub const fn storage() -> usize {
        LENGTH
    }

    /// A rotary speaker driven through `SHAPES[model]` where `driven`.
    pub fn new(rate: f64, model: usize, driven: bool) -> Self {
        let _ = sinc();
        let _ = waveshapers::tables();
        Self::fresh(rate, SHAPES[model.min(SHAPES.len() - 1)], driven, vec![0.0; LENGTH])
    }

    fn fresh(rate: f64, shape: Shape, driven: bool, line: Vec<f32>) -> Self {
        let mut xover = Biquad::default();
        xover.low_pass_2b(fx::omega(440.0 * libm::exp2f(0.862_496), rate), 0.707);
        let mut lowbass = Biquad::default();
        lowbass.low_pass_2b(fx::omega(440.0 * libm::exp2f(-1.14), rate), 0.707);
        Self {
            line,
            wpos: 0,
            xover,
            lowbass,
            lfo: Quadrature::new(),
            lf_lfo: Quadrature::new(),
            delay: [Ramp::default(); 2],
            horn: [Ramp::default(); 2],
            drive: Lag::new(0.004),
            width: Fader::default(),
            mix: Fader::default(),
            state: State { r: [0.0; 4], init: true },
            shape,
            driven,
            gain_tweak: 1.0,
            gain_comp: 1.0,
            rate,
            k: 0,
            started: false,
        }
    }

    /// Silence, as when it was made.
    pub fn clear(&mut self) {
        let mut line = std::mem::take(&mut self.line);
        line.fill(0.0);
        *self = Self::fresh(self.rate, self.shape, self.driven, line);
    }

    fn control(&mut self, c: &Controls) {
        let f = fx::finite;
        let drive = f(c.drive, 0.0);
        self.drive.set(drive);
        let width = super::db_to_linear(f(c.width, 0.0).clamp(-96.0, 96.0));
        let mix = f(c.mix, 0.33).clamp(-8.0, 8.0);
        if self.started {
            self.width.set_target_smoothed(width);
            self.mix.set_target_smoothed(mix);
        } else {
            self.started = true;
            self.drive.instantize();
            self.width.set_instant(width);
            self.mix.set_instant(mix);
        }

        let horn_hz = f64::from(f(c.horn_rate, 1.0).clamp(1e-4, 4096.0));
        let tau = std::f64::consts::TAU;
        self.lfo.set_rate(tau * horn_hz / self.rate * BLOCK as f64);
        self.lf_lfo.set_rate(f64::from(f(c.rotor_rate, 0.0)) * tau * horn_hz / self.rate);
        let p0 = -2.0 - self.lfo.i;
        let p1 = -1.0 - self.lfo.r;
        let p2 = 1.0 - self.lfo.r;
        let len_l = libm::sqrtf(p0 * p0 + p1 * p1);
        let len_r = libm::sqrtf(p0 * p0 + p2 * p2);
        let delay = self.rate as f32 * 0.0018 * f(c.doppler, 0.0);
        self.delay[0].new_value(delay * len_l);
        self.delay[1].new_value(delay * len_r);
        let dot_l = (p1 * self.lfo.r + p0 * self.lfo.i) / len_l;
        let dot_r = (p2 * self.lfo.r + p0 * self.lfo.i) / len_r;
        let a = f(c.tremolo, 0.0) * 0.6;
        self.horn[0].new_value((1.0 - a) + a * dot_l);
        self.horn[1].new_value((1.0 - a) + a * dot_r);
        self.lfo.process();
        self.drive.set(drive);

        // Surge's empirical gains: the hard clip falls through to the asymmetric's.
        let (mut tweak, mut compensate, mut starts, mut square) = (1.0f32, 4.0f32, 0.18f32, false);
        match self.shape {
            Shape::Hard | Shape::Asym => (tweak, compensate, starts) = (1.15, 9.0, 0.05),
            Shape::Sine => (tweak, compensate, starts, square) = (4.4, 10.0, 0.0, true),
            Shape::Digital => (tweak, compensate, starts) = (1.0, 4.0, 0.0),
            Shape::FullWave | Shape::FuzzSoft => (tweak, compensate, starts) = (1.0, 2.0, 0.0),
            _ => {}
        }
        self.gain_tweak = tweak;
        self.gain_comp = 1.0;
        if self.driven {
            let d = self.drive.v;
            self.gain_comp = if d < starts {
                1.0
            } else if square {
                1.0 + ((d * d) - starts) * compensate
            } else {
                1.0 + (d - starts) * compensate
            };
        }
    }

    fn read(&self, which: usize, k: usize) -> f32 {
        let time = self.delay[which].v;
        let longest = (LENGTH - FIR_N - 1) as i32;
        let whole = if time.is_nan() { BLOCK as i32 } else { (time as i32).min(longest).max(BLOCK as i32) };
        let rp = self.wpos as i64 - i64::from(whole) + k as i64;
        let place = ((FIR_M as f32 * ((whole + 1) as f32 - time)) as i32).clamp(0, FIR_M as i32 - 1) as usize;
        let table = &sinc().table_1x;
        let mut sum = 0.0f32;
        for i in 0..FIR_N {
            let at = (rp - i as i64) as usize & (LENGTH - 1);
            sum += self.line[at] * table[place * FIR_N + FIR_N - i];
        }
        sum
    }

    /// One sample of the rotary speaker, dry and wet mixed, of one sample of sound; the controls
    /// are read at each control step.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], controls: &Controls) -> [f32; 2] {
        if self.k == 0 {
            self.control(controls);
        }
        let k = self.k;
        let mono = 0.5 * (x[0] + x[1]);
        let input = if self.driven {
            let d = self.drive.v;
            let factor = 1.0 + d * d * 15.0;
            let shaped = if matches!(self.shape, Shape::Soft | Shape::Hard | Shape::Asym) {
                waveshapers::lookup_waveshape(self.shape, f64::from(mono * factor)) as f32
            } else {
                waveshapers::shape(self.shape, &mut self.state, mono, factor)
            };
            self.drive.process();
            shaped * self.gain_tweak / self.gain_comp
        } else {
            mono
        };
        let lower = self.xover.process_mono(input);
        let upper = input - lower;
        self.line[(self.wpos + k) & (LENGTH - 1)] = upper;
        let horn = [self.read(0, k), self.read(1, k)];
        self.delay[0].process();
        self.delay[1].process();
        let sub = self.lowbass.process_mono(lower);
        let mid = lower - sub;
        let bass = sub + mid * (self.lf_lfo.r * 0.6 + 0.3);
        let wet = [self.horn[0].v * horn[0] + bass, self.horn[1].v * horn[1] + bass];
        self.lf_lfo.process();
        self.horn[0].process();
        self.horn[1].process();
        let wet = fx::widen(wet, self.width.at(k));
        let mix = self.mix.at(k);
        let out = [x[0] * (1.0 - mix) + wet[0] * mix, x[1] * (1.0 - mix) + wet[1] * mix];
        self.k += 1;
        if self.k == BLOCK {
            self.k = 0;
            self.xover.flush();
            self.lowbass.flush();
            self.wpos = (self.wpos + BLOCK) & (LENGTH - 1);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// With no doppler, tremolo, or rotor and the drive off, the crossover's parts sum back to the
    /// sound, the top delayed by Surge's least of a block: a low sine passes at its level.
    #[test]
    fn still_it_passes_the_sound() {
        let mut rotary = Rotary::new(RATE, 0, false);
        let c = Controls { mix: 1.0, ..Controls::default() };
        let out: Vec<f32> = (0..48_000).map(|n| rotary.next([libm::sinf(n as f32 * 0.01); 2], &c)[0]).collect();
        let level = (out[24_000..].iter().map(|x| x * x).sum::<f32>() / 24_000.0).sqrt();
        // The bass between 200 and 800 Hz is at 0.3 with the rotor still; a sine of 76 Hz is
        // mostly below 200.
        assert!((level - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.1, "{level}");
    }

    /// The horn's tremolo swings a high sine's level at the horn's rate.
    #[test]
    fn the_horn_swings_the_top() {
        let mut rotary = Rotary::new(RATE, 0, false);
        let c = Controls { horn_rate: 4.0, tremolo: 1.0, doppler: 0.5, mix: 1.0, ..Controls::default() };
        let out: Vec<f32> = (0..96_000).map(|n| rotary.next([libm::sinf(n as f32 * 0.5); 2], &c)[0]).collect();
        let levels: Vec<f32> = out[48_000..]
            .chunks(1_200)
            .map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt())
            .collect();
        let (low, high) = levels.iter().fold((f32::MAX, 0.0f32), |(l, h), &x| (l.min(x), h.max(x)));
        assert!(high > 2.0 * low, "{low} {high}");
    }

    #[test]
    fn every_model_driven_is_finite() {
        for model in 0..SHAPES.len() {
            let mut rotary = Rotary::new(RATE, model, true);
            let c = Controls { drive: 1.0, doppler: 1.0, tremolo: 1.0, rotor_rate: 0.7, ..Controls::default() };
            for n in 0..10_000 {
                let y = rotary.next([libm::sinf(n as f32 * 0.03); 2], &c);
                assert!(y[0].is_finite() && y[1].is_finite(), "{model}");
            }
        }
    }
}

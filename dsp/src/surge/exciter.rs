//! Surge XT's Exciter, Jatin Chowdhury's (ChowDSP), ported from Surge's
//! src/common/dsp/effects/chowdsp/ExciterEffect.cpp and exciter/LevelDetector.cpp
//! (GPL-3.0-or-later; CREDITS.md, section 1): after the Aphex Aural Exciter, a high pass whose
//! output is saturated and multiplied by its own level, followed through a diode, added to the
//! sound.
//!
//! ```text
//! each block:  cutoff = 500 * 20^tone, held from 10 Hz to 0.48 of the rate
//!              drive  = 8 drive^1.5 * 0.2^(1 - tone)            (a lipol, smoothed)
//!              attack, release in ms -> tau = exp(-2 pi 1000 / (rate ms))
//! each sample: up by a halfband of order 6, soft, which halves
//!              twice:  y = high pass(x drive)
//!                      level = follow(diode(y)),  diode(y) = 5 (exp(y 0.05 / 0.0259) - 1)
//!                      y = tanh(y) level
//!              down by the same halfband
//!              out = x + mix y
//! ```
//!
//! The follower goes towards the diode's output by its attack's tau when it rises and its
//! release's when it falls, `z = d + tau (z - d)`, its time constants counted at the host's rate
//! though it runs at twice it, as Surge's are. Surge's follower is given both channels as its
//! channel 0, the left then the right, so they share one state and each pulls it; so does this.
//! The high pass is sst-filters' RBJ high pass at a Q of 0.7071, its coefficients gliding by 0.004
//! a step from where Surge begins them, at half the rate; the drive lipol begins its first line
//! at 1, the mix at nothing.
//!
//! Surge works out its controls once a block of 32; so does this, at its own count of samples
//! from when it was made, so that it is the same whatever the host's blocks.
//!
//! Where it differs from Surge: transcendentals from libm, where Surge's come from the C library.
//!
//! Tested below: at no drive, or no mix, the sound passes untouched; driven, a high sine gains
//! level and a low one not much.

use std::f64::consts::PI;

use super::BLOCK;
use super::blocks::SurgeBiquad;
use super::fx_tone::{HalfRate, LipolBlock, high_pass};

/// What the exciter is set to, read at each block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// 0 to 1.
    pub drive: f32,
    /// 0 to 1: where the high pass is, 500 Hz to 10 kHz in equal ratios.
    pub tone: f32,
    /// The follower's attack and release, in seconds.
    pub attack: f32,
    pub release: f32,
    /// 0 to 1: how much is added to the sound.
    pub mix: f32,
}

/// Surge's Exciter.
#[derive(Clone, Debug)]
pub struct Exciter {
    rate: f64,
    tone: SurgeBiquad,
    up: HalfRate,
    down: HalfRate,
    drive: LipolBlock,
    wet: LipolBlock,
    z: f32,
    tau_attack: f32,
    tau_release: f32,
    exp_factor: f32,
    k: usize,
}

fn finite(x: f32, or: f32) -> f32 {
    if x.is_finite() { x } else { or }
}

impl Exciter {
    pub fn new(rate: f64) -> Self {
        let mut tone = SurgeBiquad::default();
        let (a, b) = high_pass(PI, 0.7071);
        tone.set_coefficients(a, b);
        tone.instantize();
        let mut drive = LipolBlock::default();
        drive.set_target(1.0);
        let mut wet = LipolBlock::default();
        wet.set_target(0.0);
        Self {
            rate,
            tone,
            up: HalfRate::new(3, false),
            down: HalfRate::new(3, false),
            drive,
            wet,
            z: 0.0,
            tau_attack: 0.0,
            tau_release: 0.0,
            exp_factor: (-2.0 * PI * 1000.0 / rate) as f32,
            k: 0,
        }
    }

    /// The same exciter begun afresh, as Surge's when it is suspended.
    pub fn fresh(&self) -> Self {
        Self::new(self.rate)
    }

    fn time_constant(&self, ms: f32) -> f32 {
        if ms < 1.0e-3 { 0.0 } else { libm::expf(self.exp_factor / ms) }
    }

    fn control(&mut self, c: &Controls) {
        let tone = finite(c.tone, 0.5).clamp(0.0, 1.0);
        let cutoff = (500.0 * libm::pow(10_000.0 / 500.0, f64::from(tone))).clamp(10.0, self.rate * 0.48);
        let (a, b) = high_pass(cutoff * (1.0 / self.rate) * 2.0 * PI / 2.0, 0.7071);
        self.tone.set_coefficients(a, b);
        let makeup = libm::powf(0.2, 1.0 - tone);
        let drive = 8.0 * libm::powf(finite(c.drive, 0.5).clamp(0.0, 1.0), 1.5) * makeup;
        self.drive.set_target_smoothed(drive);
        let attack = (finite(c.attack, 0.01) * 1000.0).clamp(2.5, 40.0);
        let release = (finite(c.release, 0.1) * 1000.0).clamp(25.0, 400.0);
        self.tau_attack = self.time_constant(attack);
        self.tau_release = self.time_constant(release);
        self.wet.set_target_smoothed(finite(c.mix, 0.5).clamp(0.0, 1.0));
    }

    #[inline(always)]
    fn follow(&mut self, x: f32) -> f32 {
        const ALPHA: f32 = 0.05 / 0.0259;
        let d = 25.0 * 0.2 * (libm::expf(ALPHA * x) - 1.0);
        let tau = if d > self.z { self.tau_attack } else { self.tau_release };
        self.z = d + tau * (self.z - d);
        self.z
    }

    /// One sample, left and right; `c` is read at each block.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], c: &Controls) -> [f32; 2] {
        if self.k == 0 {
            self.control(c);
        }
        let k = self.k;
        let d = self.drive.at(k);
        let mut high = self.up.up(x[0] * d, x[1] * d, true);
        for i in 0..2 {
            self.tone.step();
            let l = self.tone.run(0, high[0][i]);
            let r = self.tone.run(1, high[1][i]);
            let level_l = self.follow(l);
            let level_r = self.follow(r);
            high[0][i] = libm::tanhf(l) * level_l;
            high[1][i] = libm::tanhf(r) * level_r;
            if !self.z.is_finite() {
                self.z = 0.0;
            }
        }
        let (l, r) = self.down.down(high[0], high[1]);
        let w = self.wet.at(k);
        self.k += 1;
        if self.k == BLOCK {
            self.k = 0;
        }
        [l * w + x[0], r * w + x[1]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn controls(drive: f32, mix: f32) -> Controls {
        Controls { drive, tone: 0.5, attack: 0.01, release: 0.1, mix }
    }

    fn gain(c: &Controls, hertz: f64) -> f32 {
        let mut e = Exciter::new(48_000.0);
        let (mut peak_in, mut peak_out) = (0.0f32, 0.0f32);
        for n in 0..48_000 {
            let x = 0.5 * (std::f64::consts::TAU * hertz * n as f64 / 48_000.0).sin() as f32;
            let y = e.next([x, x], c);
            assert!(y[0].is_finite());
            if n > 24_000 {
                peak_in = peak_in.max(x.abs());
                peak_out = peak_out.max(y[0].abs());
            }
        }
        peak_out / peak_in
    }

    #[test]
    fn with_no_drive_or_no_mix_the_sound_passes() {
        assert!((gain(&controls(0.0, 1.0), 3_000.0) - 1.0).abs() < 1e-4);
        assert!((gain(&controls(1.0, 0.0), 3_000.0) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn driven_a_high_sine_gains_and_a_low_one_hardly() {
        let high = gain(&controls(1.0, 1.0), 6_000.0);
        let low = gain(&controls(1.0, 1.0), 100.0);
        assert!(high > 1.1, "{high}");
        assert!(low < high, "{low} {high}");
    }
}

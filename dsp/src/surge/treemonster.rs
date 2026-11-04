//! Surge XT's Treemonster, ported from sst-effects' TreeMonster.h and effects-shared'
//! TreemonsterCore.h (GPL-3.0-or-later; CREDITS.md, section 1): a pitch tracker that follows the
//! sound's period by its rising zero crossings and plays a sine at that pitch (shifted by so many
//! semitones), mixed between the sine shaped by the sound's envelope and the sine ring-modulating
//! the sound.
//!
//! ```text
//! each block:  t = low cut and high cut of the sound (for detection only)
//!              length_smooth -> length_target, by speed = 0.9999 - speed^4 0.0999 / 128,
//!                               32 48000 / rate times
//!              each side's sine turns 2 pi / length_smooth 2^(pitch / 12) radians a sample
//! each sample: env follows the sound itself (not its size): 5 ms up, 500 ms down
//!              at each rising zero crossing of t above the threshold, with more than 16 samples
//!              since the last, length_target = the samples since (or length_smooth, where that is
//!              more than ten times it); the first such takes length_smooth there at once
//!              wet = sine env (1 - ring) + sine x ring
//!              wet's side times db_to_linear(width); out = x (1 - mix) + wet mix
//! ```
//!
//! Two of Surge's quirks are kept: the envelope that shapes both sides' sines is the left's; and
//! the width, a -100 to 100% control, is taken as decibels, so that it moves the side only from
//! -1 to 1 dB (sst-effects reads every Surge effect's width as decibels; this one's control is a
//! percentage). The right's sine begins a quarter of a cycle on from the left's. The threshold is
//! held against the first sample at or past the crossing, which is near 0 for any smooth sound, so
//! that a low or quiet sound is only tracked with the threshold well down.
//!
//! Surge works out its controls once a block of 32; so does this, at its own count of samples
//! from when it was made, so that it is the same whatever the host's blocks.
//!
//! Where it differs from Surge: Surge's last sample before the first is whatever its memory held;
//! here it is 0.
//!
//! Tested below: a sine of 300 Hz crossing above the threshold is tracked to 300 Hz, and with the
//! ring at 0 the output follows its level; below the threshold no pitch is taken.

use super::BLOCK;
use super::blocks::{QuadrOsc, SurgeBiquad};
use super::fx_tone::{LipolBlock, db_to_linear, high_pass, low_pass_2b, omega};

/// What the Treemonster is set to, read at each block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// The level a crossing must pass to be taken, in dB, -96 to 0.
    pub threshold: f32,
    /// How quickly the pitch follows, 0 to 1.
    pub speed: f32,
    /// The detection's low cut (a high pass) and high cut (a low pass), in hertz.
    pub low_cut: f32,
    pub high_cut: f32,
    /// The sine's shift from the tracked pitch, in semitones.
    pub pitch: f32,
    /// 0 for the envelope-shaped sine, 1 for the ring modulation.
    pub ring: f32,
    /// Surge's -1 to 1, taken as dB of the side.
    pub width: f32,
    pub mix: f32,
}

/// Surge's Treemonster.
#[derive(Clone, Debug)]
pub struct Treemonster {
    /// Whether the detection's low and high cuts are on.
    cuts: (bool, bool),
    rate: f64,
    hp: SurgeBiquad,
    lp: SurgeBiquad,
    osc: [QuadrOsc; 2],
    rm: LipolBlock,
    width: LipolBlock,
    mix: LipolBlock,
    env_a: f64,
    env_r: f64,
    env: [f32; 2],
    length: [f32; 2],
    length_target: [f32; 2],
    length_smooth: [f32; 2],
    first: [bool; 2],
    last: [f32; 2],
    threshold: f32,
    started: bool,
    k: usize,
}

fn finite(x: f32, or: f32) -> f32 {
    if x.is_finite() { x } else { or }
}

impl Treemonster {
    pub fn new(cuts: (bool, bool), rate: f64) -> Self {
        let mut osc = [QuadrOsc::default(); 2];
        for o in &mut osc {
            o.set_rate(0.0);
        }
        osc[0].set_phase(0.0);
        osc[1].set_phase(std::f32::consts::FRAC_PI_2);
        let mut one = LipolBlock::default();
        one.set_target(1.0);
        one.instantize();
        let mut nothing = LipolBlock::default();
        nothing.set_target(0.0);
        nothing.instantize();
        Self {
            cuts,
            rate,
            hp: SurgeBiquad::default(),
            lp: SurgeBiquad::default(),
            osc,
            rm: one,
            width: nothing,
            mix: one,
            env_a: libm::pow(0.01, 1.0 / (5.0 * rate * 0.001)),
            env_r: libm::pow(0.01, 1.0 / (500.0 * rate * 0.001)),
            env: [0.0; 2],
            length: [100.0; 2],
            length_target: [100.0; 2],
            length_smooth: [100.0; 2],
            first: [true; 2],
            last: [0.0; 2],
            threshold: 0.0,
            started: false,
            k: 0,
        }
    }

    /// The same Treemonster begun afresh, as Surge's when it is suspended.
    pub fn fresh(&self) -> Self {
        Self::new(self.cuts, self.rate)
    }

    /// The pitch each side follows now, in hertz.
    pub fn tracked(&self) -> [f64; 2] {
        self.length_smooth.map(|l| self.rate / f64::from(l.max(2.0)))
    }

    fn control(&mut self, c: &Controls) {
        let w = |hertz: f32, or: f32| omega(f64::from(finite(hertz, or).max(0.0)), self.rate);
        let (a, b) = high_pass(w(c.low_cut, 13.75), 0.707);
        self.hp.set_coefficients(a, b);
        let (a, b) = low_pass_2b(w(c.high_cut, 1e6), 0.707);
        self.lp.set_coefficients(a, b);
        if !self.started {
            // Surge's init: its filters at once where they are.
            self.started = true;
            self.hp.instantize();
            self.lp.instantize();
        }
        self.width.set_target_smoothed(db_to_linear(finite(c.width, 1.0)));
        self.mix.set_target_smoothed(finite(c.mix, 1.0));
        self.threshold = db_to_linear(finite(c.threshold, -24.0).clamp(-96.0, 0.0));
        let qs = finite(c.speed, 0.5).clamp(0.0, 1.0);
        let qs = qs * (qs * qs * qs);
        let speed = (0.9999 - f64::from(qs) * 0.0999 / 128.0) as f32;
        let steps = (BLOCK as f64 * 48_000.0 / self.rate) as f32;
        let mut i = 0;
        while (i as f32) < steps && i < 100_000 {
            for c in 0..2 {
                self.length_smooth[c] = speed * self.length_smooth[c] + (1.0 - speed) * self.length_target[c];
            }
            i += 1;
        }
        let two_to_pitch = libm::powf(2.0, finite(c.pitch, 0.0) * (1.0 / 12.0));
        for c in 0..2 {
            let w = (2.0 * std::f64::consts::PI / f64::from(self.length_smooth[c].max(2.0))) * f64::from(two_to_pitch);
            self.osc[c].set_rate(w as f32);
        }
        self.rm.set_target_smoothed(finite(c.ring, 0.5).clamp(0.0, 1.0));
    }

    /// One sample, left and right; `c` is read at each block.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], c: &Controls) -> [f32; 2] {
        const SMALLEST: f32 = 16.0;
        if self.k == 0 {
            self.control(c);
        }
        let k = self.k;
        let mut t = x;
        for (filter, on) in [(&mut self.hp, self.cuts.0), (&mut self.lp, self.cuts.1)] {
            if on {
                filter.step();
                t = [filter.run(0, t[0]), filter.run(1, t[1])];
            }
        }
        for ch in 0..2 {
            let v = f64::from(x[ch]);
            let e = f64::from(self.env[ch]);
            let a = if v > e { self.env_a } else { self.env_r };
            self.env[ch] = (a * (e - v) + v) as f32;
        }
        for ch in 0..2 {
            if self.last[ch] < 0.0 && t[ch] >= 0.0 {
                if t[ch] > self.threshold && self.length[ch] > SMALLEST {
                    self.length_target[ch] = if self.length[ch] > self.length_smooth[ch] * 10.0 {
                        self.length_smooth[ch]
                    } else {
                        self.length[ch]
                    };
                    if self.first[ch] {
                        self.length_smooth[ch] = self.length[ch];
                    }
                    self.first[ch] = false;
                }
                self.length[ch] = 0.0;
            }
        }
        let mut wet = [0.0f32; 2];
        let rm = self.rm.at(k);
        for ch in 0..2 {
            self.osc[ch].process();
            let sine = self.osc[ch].r;
            let shaped = sine * self.env[0];
            let ringed = sine * x[ch];
            wet[ch] = shaped * (1.0 - rm) + ringed * rm;
            self.length[ch] += 1.0;
            self.last[ch] = t[ch];
        }
        let m = 0.5 * (wet[0] + wet[1]);
        let s = 0.5 * (wet[0] - wet[1]) * self.width.at(k);
        let mix = self.mix.at(k);
        let out = [x[0] * (1.0 - mix) + (m + s) * mix, x[1] * (1.0 - mix) + (m - s) * mix];
        self.k += 1;
        if self.k == BLOCK {
            self.k = 0;
            for (filter, on) in [(&mut self.hp, self.cuts.0), (&mut self.lp, self.cuts.1)] {
                if on {
                    filter.flush();
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn controls() -> Controls {
        Controls {
            threshold: -24.0,
            speed: 0.5,
            low_cut: 13.75,
            high_cut: 25_087.7,
            pitch: 0.0,
            ring: 0.0,
            width: 0.0,
            mix: 1.0,
        }
    }

    fn run(level: f32, c: &Controls) -> (Treemonster, f32) {
        let mut t = Treemonster::new((true, true), 48_000.0);
        let mut peak = 0.0f32;
        for n in 0..96_000 {
            let x = level * (std::f64::consts::TAU * 300.0 * n as f64 / 48_000.0).sin() as f32;
            let y = t.next([x, x], c);
            assert!(y[0].is_finite());
            if n > 72_000 {
                peak = peak.max(y[0].abs());
            }
        }
        (t, peak)
    }

    #[test]
    fn a_sine_above_the_threshold_is_tracked() {
        let (t, peak) = run(0.5, &Controls { threshold: -60.0, ..controls() });
        let [l, r] = t.tracked();
        assert!((l - 300.0).abs() < 3.0 && (r - 300.0).abs() < 3.0, "{l} {r}");
        // The ring at 0: the sine at the followed envelope, near the sound's peak.
        assert!((peak - 0.5).abs() < 0.05, "{peak}");
    }

    #[test]
    fn below_the_threshold_nothing_is_taken() {
        let (t, _) = run(0.0005, &Controls { threshold: -60.0, ..controls() });
        let [l, _] = t.tracked();
        assert_eq!(l, 480.0, "the first length, 100 samples");
    }
}

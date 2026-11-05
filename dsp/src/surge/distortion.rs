//! Surge XT's Distortion, ported from Surge's DistortionEffect.cpp (GPL-3.0-or-later; CREDITS.md,
//! section 1): a peaking band before, a waveshaper with feedback between two LP2B high cuts at
//! four times the rate, brought down by two halfbands, a gain, and a peaking band after.
//!
//! ```text
//! every 8 blocks: the bands' and high cuts' coefficients (the cuts at once, at a quarter of
//!                 their frequency, as they run at four times the rate)
//! each block:     dS = the drive's last target; dE = db_to_linear(drive)
//!                 drive target -> dS + (dE - dS) / 4;  out gain likewise
//! each sample:    x = pre band(x) * drive line
//!                 four times:  y = x + feedback y
//!                              y = pre cut(y)
//!                              y = shape(y)                     (see below)
//!                              y = post cut(y + tiny)
//!                 down by two halfbands, order 6 soft then order 6 steep
//!                 out = post band(out gain line * y)
//! ```
//!
//! Soft, Hard, and Asymmetric are read from Surge's tables of 1024 (storage's
//! `lookup_waveshape`), the drive already in the sound. The others (Sine, Digital, OJD, Full
//! Wave, Fuzz Soft Clip) are sst-waveshapers' shapes (waveshapers.rs) at a drive moving from dS
//! by (dE - dS) / 64 each of the block's 128 steps, so that it ends past dE, as Surge's does; the
//! sound is divided by that drive first (but for Digital, which divides by it itself), and less
//! what the shape gives silence at dS, so that silence stays silence. The tiny is 10^-8, negative
//! in the first 16 samples of each block and positive in the last, Surge's guard against
//! denormals.
//!
//! The four steps at the higher rate each take the same input sample: Surge raises the rate by
//! holding each sample four times, with no filter going up.
//!
//! Surge works out its controls once a block of 32 and its filters once every eight blocks; so
//! does this, at its own count of samples from when it was made, so that it is the same whatever
//! the host's blocks. As Surge does, it begins with its drive and gain a quarter of the way up
//! from nothing.
//!
//! The feedback is taken as it comes, modulated past -1 to 1, as Surge takes it; for safety
//! alone it is held to 4 either way.
//!
//! Where it differs from Surge: Surge's stateful shapes keep an `init` flag Surge never sets for
//! this effect; here it begins clear, as zeroed memory leaves it. Surge fades its output over its
//! last 320 blocks of ringing out once its input is silent and then stops; this always runs. A
//! sound fed back to infinity is begun again from nothing.
//!
//! Tested below: with the drive low and no feedback, Soft passes a quiet sine at its level; a
//! loud one is held under full scale; each model is finite on a loud sweep with feedback.

use super::BLOCK;
use super::blocks::SurgeBiquad;
use super::fx_tone::{HalfRate, LipolBlock, db_to_linear, low_pass_2b, omega, peak_eq};
use super::waveshapers::{self, Shape, State};

/// The models of Surge's distortion, in its menu's order (FXWaveShapers).
pub const MODELS: [Shape; 8] =
    [Shape::Soft, Shape::Hard, Shape::Asym, Shape::Sine, Shape::Digital, Shape::Ojd, Shape::FullWave, Shape::FuzzSoft];

/// Surge's `slowrate`.
const SLOWRATE: usize = 8;

/// What the distortion is set to, read at each block (the EQs and cuts every eight).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// The bands before and after: gain in dB, frequency in hertz, bandwidth in octaves.
    pub pre_gain: f32,
    pub pre_frequency: f32,
    pub pre_bandwidth: f32,
    /// The high cuts before and after the shape, in hertz.
    pub pre_high_cut: f32,
    /// The drive in dB.
    pub drive: f32,
    /// What of the last output is added to the next input, -1 to 1 (modulated past it, taken so).
    pub feedback: f32,
    pub post_gain: f32,
    pub post_frequency: f32,
    pub post_bandwidth: f32,
    pub post_high_cut: f32,
    /// The gain after the shape, in dB.
    pub gain: f32,
}

/// Storage's `lookup_waveshape`: one of the 1024-entry tables read at x, in single precision.
fn lookup(shape: Shape, x: f32) -> f32 {
    let t = waveshapers::tables();
    let table = match shape {
        Shape::Hard => &t.hard,
        Shape::Asym => &t.asym,
        _ => &t.soft,
    };
    let x = x * 32.0 + 512.0;
    let e = x as i32;
    let a = x - e as f32;
    if e > 0x3fd {
        return 1.0;
    }
    if e < 1 {
        return -1.0;
    }
    (1.0 - a) * table[(e & 0x3ff) as usize] + a * table[((e + 1) & 0x3ff) as usize]
}

/// Surge's Distortion.
#[derive(Clone, Debug)]
pub struct Distortion {
    model: Shape,
    /// Whether the high cuts before and after the shape are on.
    cuts: (bool, bool),
    rate: f64,
    pre: SurgeBiquad,
    post: SurgeBiquad,
    lp1: SurgeBiquad,
    lp2: SurgeBiquad,
    hr_a: HalfRate,
    hr_b: HalfRate,
    drive: LipolBlock,
    outgain: LipolBlock,
    ws: [State; 2],
    /// The last output at the higher rate, fed back.
    last: [f32; 2],
    feedback: f32,
    d_now: f32,
    d_step: f32,
    dc: f32,
    started: bool,
    k: usize,
    bi: usize,
}

fn finite(x: f32, or: f32) -> f32 {
    if x.is_finite() { x } else { or }
}

impl Distortion {
    /// A distortion of `model` with its high cuts before and after on or off, at `rate`.
    pub fn new(model: Shape, cuts: (bool, bool), rate: f64) -> Self {
        Self {
            model,
            cuts,
            rate,
            pre: SurgeBiquad::default(),
            post: SurgeBiquad::default(),
            lp1: SurgeBiquad::default(),
            lp2: SurgeBiquad::default(),
            hr_a: HalfRate::new(3, false),
            hr_b: HalfRate::new(3, true),
            drive: LipolBlock::default(),
            outgain: LipolBlock::default(),
            ws: [State { r: [0.0; 4], init: false }; 2],
            last: [0.0; 2],
            feedback: 0.0,
            d_now: 1.0,
            d_step: 0.0,
            dc: 0.0,
            started: false,
            k: 0,
            bi: 0,
        }
    }

    /// The same distortion begun afresh, as Surge's when it is suspended.
    pub fn fresh(&self) -> Self {
        Self::new(self.model, self.cuts, self.rate)
    }

    /// Whether the model is one of sst-waveshapers' shapes rather than a table.
    fn shaped(&self) -> bool {
        self.model.index() >= Shape::Sine.index()
    }

    fn control(&mut self, c: &Controls) {
        let drive_db = finite(c.drive, 0.0);
        let gain_db = finite(c.gain, 0.0);
        if !self.started {
            // Surge's init: the drive and gain begun a quarter of the way up from nothing.
            self.started = true;
            self.drive.set_target_smoothed(db_to_linear(drive_db));
            self.outgain.set_target_smoothed(db_to_linear(gain_db));
        }
        if self.bi == 0 {
            let w = |hertz: f32, or: f32| omega(f64::from(finite(hertz, or).max(0.0)), self.rate);
            let (a, b) =
                peak_eq(w(c.pre_frequency, 440.0), f64::from(finite(c.pre_bandwidth, 1.0)), finite(c.pre_gain, 0.0));
            self.pre.set_coefficients(a, b);
            let (a, b) =
                peak_eq(w(c.post_frequency, 440.0), f64::from(finite(c.post_bandwidth, 1.0)), finite(c.post_gain, 0.0));
            self.post.set_coefficients(a, b);
            let (a, b) = low_pass_2b(w(c.pre_high_cut, 1e6) / 4.0, 0.707);
            self.lp1.set_coefficients(a, b);
            self.lp1.instantize();
            let (a, b) = low_pass_2b(w(c.post_high_cut, 1e6) / 4.0, 0.707);
            self.lp2.set_coefficients(a, b);
            self.lp2.instantize();
        }
        self.bi = (self.bi + 1) & (SLOWRATE - 1);
        let d_s = self.drive.target;
        let d_e = db_to_linear(drive_db);
        self.drive.set_target_smoothed(d_e);
        self.outgain.set_target_smoothed(db_to_linear(gain_db));
        self.feedback = finite(c.feedback, 0.0).clamp(-4.0, 4.0);
        self.d_now = d_s;
        self.d_step = 0.0;
        self.dc = 0.0;
        if self.shaped() {
            self.d_step = (d_e - d_s) / (BLOCK * 2) as f32;
            let mut probe = State { r: [0.0; 4], init: false };
            self.dc = waveshapers::shape(self.model, &mut probe, 0.0, d_s);
        }
    }

    /// One sample, left and right; `c` is read at each block.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], c: &Controls) -> [f32; 2] {
        if self.k == 0 {
            self.control(c);
        }
        let k = self.k;
        self.pre.step();
        let d = self.drive.at(k);
        let input = [self.pre.run(0, x[0]) * d, self.pre.run(1, x[1]) * d];
        let tiny = if k & 16 != 0 { 0.000_000_01f32 } else { -0.000_000_01 };
        let shaped = self.shaped();
        let skip_norm = self.model == Shape::Digital;
        let mut high = [[0.0f32; 4]; 2];
        for s in 0..4 {
            let mut lr = [0.0f32; 2];
            for ch in 0..2 {
                lr[ch] = input[ch] + self.feedback * self.last[ch];
            }
            if self.cuts.0 {
                lr[0] = self.lp1.run(0, lr[0]);
                lr[1] = self.lp1.run(1, lr[1]);
            }
            if shaped {
                let inverse = if skip_norm { 1.0 } else { 1.0 / self.d_now };
                // Surge runs both channels as lanes of one register, each lane its own state.
                for ch in 0..2 {
                    lr[ch] = waveshapers::shape(self.model, &mut self.ws[ch], lr[ch] * inverse, self.d_now) - self.dc;
                }
                self.d_now += self.d_step;
            } else {
                lr[0] = lookup(self.model, lr[0]);
                lr[1] = lookup(self.model, lr[1]);
            }
            lr[0] += tiny;
            lr[1] += tiny;
            if self.cuts.1 {
                lr[0] = self.lp2.run(0, lr[0]);
                lr[1] = self.lp2.run(1, lr[1]);
            }
            for ch in 0..2 {
                if !lr[ch].is_finite() {
                    lr[ch] = 0.0;
                }
                self.last[ch] = lr[ch];
                high[ch][s] = lr[ch];
            }
        }
        let (l0, r0) = self.hr_a.down([high[0][0], high[0][1]], [high[1][0], high[1][1]]);
        let (l1, r1) = self.hr_a.down([high[0][2], high[0][3]], [high[1][2], high[1][3]]);
        let (l, r) = self.hr_b.down([l0, l1], [r0, r1]);
        let g = self.outgain.at(k);
        self.post.step();
        let out = [self.post.run(0, l * g), self.post.run(1, r * g)];
        self.k += 1;
        if self.k == BLOCK {
            self.k = 0;
            self.pre.flush();
            self.post.flush();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn controls(drive: f32, feedback: f32) -> Controls {
        Controls {
            pre_gain: 0.0,
            pre_frequency: 440.0,
            pre_bandwidth: 2.0,
            pre_high_cut: 25_000.0,
            drive,
            feedback,
            post_gain: 0.0,
            post_frequency: 440.0,
            post_bandwidth: 2.0,
            post_high_cut: 25_000.0,
            gain: 0.0,
        }
    }

    fn peak(model: Shape, c: &Controls, level: f32, hertz: f64) -> f32 {
        let mut d = Distortion::new(model, (true, true), 48_000.0);
        let mut peak = 0.0f32;
        for n in 0..48_000 {
            let x = level * (std::f64::consts::TAU * hertz * n as f64 / 48_000.0).sin() as f32;
            let y = d.next([x, x], c);
            assert!(y[0].is_finite() && y[1].is_finite(), "{model:?}");
            if n > 24_000 {
                peak = peak.max(y[0].abs());
            }
        }
        peak
    }

    #[test]
    fn soft_passes_a_quiet_sine_at_its_level() {
        let p = peak(Shape::Soft, &controls(-24.0, 0.0), 0.5, 200.0);
        // At -24 dB of drive the sine is 0.031 into tanh, which is all but straight there.
        let expected = 0.5 * db_to_linear(-24.0);
        assert!((p / expected - 1.0).abs() < 0.02, "{p} {expected}");
    }

    #[test]
    fn the_high_cuts_cut() {
        let c = Controls { pre_high_cut: 2_000.0, post_high_cut: 2_000.0, ..controls(-24.0, 0.0) };
        let low = peak(Shape::Soft, &c, 0.5, 200.0);
        let high = peak(Shape::Soft, &c, 0.5, 12_000.0);
        // Two LP2Bs an octave and more below 12 kHz cut it by well over 24 dB.
        assert!(high < low * 0.002, "{low} {high}");
        let c = Controls { pre_high_cut: 2_000.0, post_high_cut: 2_000.0, ..controls(18.0, 0.3) };
        let low = peak(Shape::Ojd, &c, 0.5, 200.0);
        let high = peak(Shape::Ojd, &c, 0.5, 12_000.0);
        assert!(high < low * 0.005, "{low} {high}");
    }

    #[test]
    fn a_loud_sine_is_held_under_full_scale() {
        for model in [Shape::Soft, Shape::Hard, Shape::Ojd] {
            let p = peak(model, &controls(24.0, 0.0), 1.0, 200.0);
            assert!(p < 1.3 && p > 0.7, "{model:?}: {p}");
        }
    }

    #[test]
    fn every_model_is_finite_with_feedback() {
        for model in MODELS {
            for feedback in [-0.9f32, 0.9] {
                peak(model, &controls(12.0, feedback), 1.0, 3_000.0);
            }
        }
    }
}

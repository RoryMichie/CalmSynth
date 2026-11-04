//! Surge XT's WaveShaper effect, ported from Surge's WaveShaperEffect.cpp (GPL-3.0-or-later;
//! CREDITS.md, section 1): a low and a high cut before, any of sst-waveshapers' shapes with a bias
//! and a drive at twice the rate, a low and a high cut after, a gain, and a mix.
//!
//! ```text
//! each block:  the cuts' coefficients (gliding by 0.004 a sample);
//!              drive target = 2^(3 drive / 18), bias target = bias   (each a lag of 0.004 a step)
//!              boost -> 2^(gain / 18), mix -> mix                    (lipols, smoothed)
//! each sample: wet = pre low cut(pre high cut(x))
//!              up by a halfband of order 12, steep, which halves
//!              twice:  wet = shape(6 wet + bias, drive) / 3
//!              down by a halfband of order 12, steep
//!              wet = post low cut(post high cut(wet)) * boost
//!              out = x (1 - mix) + wet mix
//! ```
//!
//! Surge's dB here are not 20 log10 but 18 log2: the drive is 2^(3 dB / 18), about 10^(dB / 20),
//! so that the effect matches the scene's waveshaper at the same drive (the 6 undoing the
//! halfband's halving and the 3 that is divided out after); the gain is 2^(dB / 18), so that 18
//! of its dB double the sound. The cuts are Surge's RBJ high pass and LP2B low pass at a Q of
//! 0.707, each of which may be switched off; a high cut past half the rate passes everything. A
//! shape of Off passes the sound up and down through the halfbands with nothing to undo the
//! first's halving, so at half its level, as Surge's does.
//!
//! Surge begins its drive at `db_to_amp` of the drive (2^(dB / 18), held to 0 to 2) and lets it
//! glide to its real value, and its mix and gain from nothing; so does this, from when it was
//! made. Its shape's registers begin at 0 with the first antiderivative step the curve's own.
//!
//! Surge works out its controls once a block of 32; so does this, at its own count of samples
//! from when it was made, so that it is the same whatever the host's blocks.
//!
//! Where it differs from Surge: Surge reads its drive and gain unmodulated (their stored values,
//! not what modulation makes of them); here what is connected moves them as it moves the others.
//!
//! Tested below: Off passes the sound at half its level; Soft at a low drive passes a quiet sine
//! at its level times the drive; the gain's 18 dB double the sound; a mix of 0 is the sound alone.

use super::BLOCK;
use super::blocks::SurgeBiquad;
use super::common::Lag;
use super::fx_tone::{HalfRate, LipolBlock, high_pass, low_pass_2b, omega};
use super::waveshapers::{self, Shape, State};

/// What the effect is set to, read at each block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// The cuts, in hertz.
    pub pre_low_cut: f32,
    pub pre_high_cut: f32,
    /// Added to the sound before the shape, -1 to 1.
    pub bias: f32,
    /// The drive and gain in Surge's dB (see above).
    pub drive: f32,
    pub post_low_cut: f32,
    pub post_high_cut: f32,
    pub gain: f32,
    /// 0 is the sound alone, 1 the effect alone.
    pub mix: f32,
}

/// Which cuts are on: pre low, pre high, post low, post high.
pub type Cuts = [bool; 4];

/// Surge's `db_to_amp_unbound`: 2^(x / 18), not below 0.
#[inline]
fn db_to_amp_unbound(x: f32) -> f32 {
    libm::powf(2.0, x / 18.0).max(0.0)
}

/// Surge's WaveShaper effect.
#[derive(Clone, Debug)]
pub struct WaveShaperEffect {
    shape: Shape,
    cuts: Cuts,
    rate: f64,
    hp_pre: SurgeBiquad,
    lp_pre: SurgeBiquad,
    hp_post: SurgeBiquad,
    lp_post: SurgeBiquad,
    up: HalfRate,
    down: HalfRate,
    mix: LipolBlock,
    boost: LipolBlock,
    drive: Lag,
    bias: Lag,
    ws: [State; 2],
    started: bool,
    k: usize,
}

fn finite(x: f32, or: f32) -> f32 {
    if x.is_finite() { x } else { or }
}

impl WaveShaperEffect {
    pub fn new(shape: Shape, cuts: Cuts, rate: f64) -> Self {
        Self {
            shape,
            cuts,
            rate,
            hp_pre: SurgeBiquad::default(),
            lp_pre: SurgeBiquad::default(),
            hp_post: SurgeBiquad::default(),
            lp_post: SurgeBiquad::default(),
            up: HalfRate::new(6, true),
            down: HalfRate::new(6, true),
            mix: LipolBlock::default(),
            boost: LipolBlock::default(),
            drive: Lag::new(0.004),
            bias: Lag::new(0.004),
            ws: [State::default(); 2],
            started: false,
            k: 0,
        }
    }

    /// The same effect begun afresh, as Surge's when it is suspended.
    pub fn fresh(&self) -> Self {
        Self::new(self.shape, self.cuts, self.rate)
    }

    fn control(&mut self, c: &Controls) {
        let drive = finite(c.drive, 0.0);
        let bias = finite(c.bias, 0.0).clamp(-1.0, 1.0);
        if !self.started {
            self.started = true;
            self.drive.set(libm::powf(2.0, drive / 18.0).clamp(0.0, 2.0));
            self.bias.set(bias);
        }
        self.mix.set_target_smoothed(finite(c.mix, 1.0).clamp(0.0, 1.0));
        self.boost.set_target_smoothed(db_to_amp_unbound(finite(c.gain, 0.0)));
        self.drive.set(db_to_amp_unbound(3.0 * drive));
        self.bias.set(bias);
        let w = |hertz: f32, or: f32| omega(f64::from(finite(hertz, or).max(0.0)), self.rate);
        let (a, b) = high_pass(w(c.pre_low_cut, 13.75), 0.707);
        self.hp_pre.set_coefficients(a, b);
        let (a, b) = low_pass_2b(w(c.pre_high_cut, 1e6), 0.707);
        self.lp_pre.set_coefficients(a, b);
        let (a, b) = high_pass(w(c.post_low_cut, 13.75), 0.707);
        self.hp_post.set_coefficients(a, b);
        let (a, b) = low_pass_2b(w(c.post_high_cut, 1e6), 0.707);
        self.lp_post.set_coefficients(a, b);
    }

    /// One sample, left and right; `c` is read at each block.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], c: &Controls) -> [f32; 2] {
        if self.k == 0 {
            self.control(c);
        }
        let k = self.k;
        let mut wet = x;
        for (filter, on) in [(&mut self.lp_pre, self.cuts[1]), (&mut self.hp_pre, self.cuts[0])] {
            if on {
                filter.step();
                wet = [filter.run(0, wet[0]), filter.run(1, wet[1])];
            }
        }
        let mut high = self.up.up(wet[0], wet[1], true);
        if self.shape != Shape::None {
            for i in 0..2 {
                for ch in 0..2 {
                    let din = 2.0 * 3.0 * high[ch][i] + self.bias.v;
                    high[ch][i] = waveshapers::shape(self.shape, &mut self.ws[ch], din, self.drive.v) * (1.0 / 3.0);
                    if !high[ch][i].is_finite() {
                        high[ch][i] = 0.0;
                    }
                }
                self.bias.process();
                self.drive.process();
            }
        }
        let (l, r) = self.down.down(high[0], high[1]);
        let mut wet = [l, r];
        for (filter, on) in [(&mut self.lp_post, self.cuts[3]), (&mut self.hp_post, self.cuts[2])] {
            if on {
                filter.step();
                wet = [filter.run(0, wet[0]), filter.run(1, wet[1])];
            }
        }
        let g = self.boost.at(k);
        let m = self.mix.at(k);
        let out = [x[0] * (1.0 - m) + wet[0] * g * m, x[1] * (1.0 - m) + wet[1] * g * m];
        self.k += 1;
        if self.k == BLOCK {
            self.k = 0;
            for (filter, on) in [
                (&mut self.hp_pre, self.cuts[0]),
                (&mut self.lp_pre, self.cuts[1]),
                (&mut self.hp_post, self.cuts[2]),
                (&mut self.lp_post, self.cuts[3]),
            ] {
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
            pre_low_cut: 13.75,
            pre_high_cut: 25_000.0,
            bias: 0.0,
            drive: 0.0,
            post_low_cut: 13.75,
            post_high_cut: 25_000.0,
            gain: 0.0,
            mix: 1.0,
        }
    }

    fn peak(shape: Shape, c: &Controls, level: f32) -> f32 {
        let mut e = WaveShaperEffect::new(shape, [false, false, true, true], 48_000.0);
        let mut peak = 0.0f32;
        for n in 0..48_000 {
            let x = level * (std::f64::consts::TAU * 300.0 * n as f64 / 48_000.0).sin() as f32;
            let y = e.next([x, x], c);
            if n > 24_000 {
                peak = peak.max(y[0].abs());
            }
        }
        peak
    }

    #[test]
    fn off_passes_the_sound() {
        assert!((peak(Shape::None, &controls(), 0.5) - 0.25).abs() < 0.005);
    }

    #[test]
    fn soft_at_a_low_drive_passes_a_quiet_sine() {
        // At -24 of Surge's dB the drive is 2^-4; 3 x 0.1 / 16 into Soft is all but straight.
        let c = Controls { drive: -24.0, ..controls() };
        let p = peak(Shape::Soft, &c, 0.1);
        let expected = 0.1 * libm::powf(2.0, -4.0);
        assert!((p / expected - 1.0).abs() < 0.01, "{p} {expected}");
    }

    #[test]
    fn eighteen_db_of_gain_double_the_sound() {
        let c = Controls { gain: 18.0, ..controls() };
        assert!((peak(Shape::None, &c, 0.5) - 0.5).abs() < 0.005);
    }

    #[test]
    fn a_mix_of_nothing_is_the_sound() {
        let c = Controls { drive: 24.0, mix: 0.0, ..controls() };
        assert!((peak(Shape::Hard, &c, 0.5) - 0.5).abs() < 1e-4);
    }
}

//! Surge XT's chorus, ported from Surge's src/common/dsp/effects/ChorusEffect.h and
//! ChorusEffectImpl.h, its four-voice `ChorusEffect<4>` (GPL-3.0-or-later; CREDITS.md, section 1).
//!
//! One delay line, mono, written with the sound's two channels summed and the voices fed back;
//! four voices read it between samples through Surge's 12-tap sinc, each at a time swept by a
//! triangle LFO of its own, their phases starting at 0, 1/3, 2/3, and 1 (so that the outer two,
//! panned hard left and right, sweep together), and panned evenly from left to right:
//!
//! ```text
//! phase_j   += rate 32 / sample rate, wrapped at 1
//! lfo_j      = (2 |2 phase_j - 1| - 1) depth
//! time_j    -> sample rate time (1 + lfo_j)             (glided by a lag of 0.001 a sample)
//! wet        = sum_j voice_j (sqrt(0.5 -+ 0.5 x_j) / 2)  x_j from -1 to 1
//! wet        = high cut (LP2B), then low cut (HP), Q 0.707 each
//! written    = hardclip(0.5 feedback^3 (wet L + wet R), 1) + dry L + dry R
//! out        = dry (1 - mix) + widened(wet) mix
//! ```
//!
//! The mix is taken as it comes, modulated past 0 to 1, as Surge's takes it: past 1 the dry
//! sound is taken out of phase, below 0 the wet; for safety alone it is held to 8 either way.
//!
//! The time is read as Surge reads it, without the six samples of the sinc's middle that its delay
//! takes off, so that a voice is heard six samples after its time.
//!
//! Its controls are worked out once a block of 32, at its own count of samples, so that it is the
//! same whatever the host's blocks; the feedback, mix, and width move a quarter of the way to what
//! is asked a block and in a line across it, and the filters' coefficients glide by a one-pole lag
//! every sample. The line is 2^18 samples, as Surge's.

use super::common::Lag;
use super::fx_modulated::{self as fx, BLOCK, Biquad, Fader};

/// The line's length in samples, Surge's `max_delay_length`.
pub const LENGTH: usize = 1 << 18;
/// The voices.
pub const VOICES: usize = 4;

/// The chorus's controls, in natural units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// The delay each voice sweeps about, in seconds.
    pub time: f32,
    /// The LFO's rate in hertz and depth, a share of the time from 0 to 1.
    pub rate: f32,
    pub depth: f32,
    /// From 0 to 1: the voices are fed back at half its cube.
    pub feedback: f32,
    /// Hertz; at 0 or below, none.
    pub low_cut: f32,
    /// Hertz; past half the rate, none.
    pub high_cut: f32,
    pub mix: f32,
    /// The side's gain in dB.
    pub width: f32,
}

impl Default for Controls {
    /// Surge's defaults: a time of 2^-6 seconds, 0.25 Hz, depth 30 percent, feedback 50 percent,
    /// the low cut at 55 Hz and the high cut at 3520 Hz, all wet.
    fn default() -> Self {
        Self {
            time: 0.015625,
            rate: 0.25,
            depth: 0.3,
            feedback: 0.5,
            low_cut: 55.0,
            high_cut: 3520.0,
            mix: 1.0,
            width: 0.0,
        }
    }
}

/// Surge's chorus.
pub struct Chorus {
    line: Vec<f32>,
    wpos: usize,
    times: [Lag; VOICES],
    phases: [f64; VOICES],
    pans: [[f32; 2]; VOICES],
    feedback: Fader,
    mix: Fader,
    width: Fader,
    low: Biquad,
    high: Biquad,
    low_on: bool,
    rate: f64,
    k: usize,
    started: bool,
}

impl Chorus {
    /// Samples of storage a chorus takes.
    pub const fn storage() -> usize {
        LENGTH
    }

    pub fn new(rate: f64) -> Self {
        let _ = super::tables::sinc();
        Self::fresh(rate, vec![0.0; LENGTH])
    }

    fn fresh(rate: f64, line: Vec<f32>) -> Self {
        let gain = 1.0 / (VOICES as f32).sqrt();
        let mut phases = [0.0; VOICES];
        let mut pans = [[0.0; 2]; VOICES];
        for i in 0..VOICES {
            let x = i as f32 / (VOICES - 1) as f32;
            phases[i] = f64::from(x);
            let x = 2.0 * x - 1.0;
            pans[i] = [libm::sqrtf(0.5 - 0.5 * x) * gain, libm::sqrtf(0.5 + 0.5 * x) * gain];
        }
        Self {
            line,
            wpos: 0,
            times: [Lag::new(0.001); VOICES],
            phases,
            pans,
            feedback: Fader::default(),
            mix: Fader::default(),
            width: Fader::default(),
            low: Biquad::default(),
            high: Biquad::default(),
            low_on: true,
            rate,
            k: 0,
            started: false,
        }
    }

    /// Silence, as when it was made: Surge's `init`.
    pub fn clear(&mut self) {
        let mut line = std::mem::take(&mut self.line);
        line.fill(0.0);
        *self = Self::fresh(self.rate, line);
    }

    fn filters(&mut self, c: &Controls) {
        let f = fx::finite;
        let low = f(c.low_cut, 0.0);
        self.low_on = low > 0.0;
        self.low.high_pass(fx::omega(low.clamp(0.0, 1e9), self.rate), 0.707);
        self.high.low_pass_2b(fx::omega(f(c.high_cut, 1e9).clamp(0.0, 1e9), self.rate), 0.707);
    }

    /// Surge's `setvars`.
    fn control(&mut self, c: &Controls, init: bool) {
        let f = fx::finite;
        let cube = |x: f32| {
            let x = x.max(0.0);
            x * x * x
        };
        let feedback = 0.5 * cube(f(c.feedback, 0.0).min(2.0));
        let mix = f(c.mix, 1.0).clamp(-8.0, 8.0);
        let width = super::db_to_linear(f(c.width, 0.0).clamp(-96.0, 96.0));
        if init {
            self.feedback.set_target(feedback);
            self.filters(c);
            self.mix.set_target(mix);
            self.width.set_target(width);
            return;
        }
        self.feedback.set_target_smoothed(feedback);
        let rate = f(c.rate, 1.0).clamp(1e-3, 1e4);
        let step = f64::from(fx::envelope_rate_linear(-libm::log2f(rate), self.rate));
        let time = f(c.time, 0.015625).clamp(0.0, 64.0);
        let depth = f(c.depth, 0.0);
        for j in 0..VOICES {
            self.phases[j] += step;
            if self.phases[j] > 1.0 {
                self.phases[j] -= 1.0;
            }
            let lfo = (2.0 * (2.0 * self.phases[j] as f32 - 1.0).abs() - 1.0) * depth;
            self.times[j].set((self.rate * f64::from(time) * f64::from(1.0 + lfo)) as f32);
        }
        self.filters(c);
        self.mix.set_target_smoothed(mix);
        self.width.set_target_smoothed(width);
    }

    /// One sample of the chorus, dry and wet mixed, of one sample of sound; the controls are read
    /// at each control step.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], controls: &Controls) -> [f32; 2] {
        if self.k == 0 {
            if !self.started {
                self.started = true;
                self.control(controls, true);
            }
            self.control(controls, false);
        }
        let k = self.k;
        let mut wet = [0.0f32; 2];
        for j in 0..VOICES {
            self.times[j].process();
            let voice = fx::sinc_read(&self.line, self.wpos, self.times[j].v, k);
            wet[0] += voice * self.pans[j][0];
            wet[1] += voice * self.pans[j][1];
        }
        wet = self.high.process(wet);
        if self.low_on {
            wet = self.low.process(wet);
        }
        let fed = fx::hardclip((wet[0] + wet[1]) * self.feedback.at(k), 1.0) + x[0] + x[1];
        self.line[(self.wpos + k) & (LENGTH - 1)] = fed;
        let wet = fx::widen(wet, self.width.at(k));
        let mix = self.mix.at(k);
        let out = [x[0] * (1.0 - mix) + wet[0] * mix, x[1] * (1.0 - mix) + wet[1] * mix];
        self.k += 1;
        if self.k == BLOCK {
            self.k = 0;
            self.high.flush();
            if self.low_on {
                self.low.flush();
            }
            self.wpos = (self.wpos + BLOCK) & (LENGTH - 1);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// With no depth and no feedback an impulse comes back once, after the time, panned evenly:
    /// each voice reads the sum of both channels, so the left and right sum to sqrt(2) times it.
    #[test]
    fn with_no_depth_an_impulse_comes_back_after_the_time() {
        let mut chorus = Chorus::new(RATE);
        let c = Controls { depth: 0.0, feedback: 0.0, low_cut: 0.0, high_cut: 1e9, ..Controls::default() };
        let out: Vec<[f32; 2]> =
            (0..4_000).map(|n| chorus.next(if n == 1000 { [0.5, 0.5] } else { [0.0; 2] }, &c)).collect();
        let loudest = (0..out.len()).max_by(|&a, &b| out[a][0].abs().total_cmp(&out[b][0].abs())).unwrap();
        assert_eq!(loudest, 1000 + 750 + 6, "{loudest}");
        let sum: f32 = out[1700..1800].iter().map(|s| s[0]).sum();
        // The four voices' left pans, sqrt(0.5 - 0.5 x) / 2, summed.
        let pans: f32 = [-1.0f32, -1.0 / 3.0, 1.0 / 3.0, 1.0].iter().map(|x| (0.5 - 0.5 * x).sqrt() / 2.0).sum();
        assert!((sum - pans).abs() < 0.02, "{sum} against {pans}");
    }

    /// The voices sweep: a steady sine through the chorus wavers in level, as voices beat.
    #[test]
    fn the_voices_sweep() {
        let mut chorus = Chorus::new(RATE);
        let c = Controls { rate: 2.0, ..Controls::default() };
        let out: Vec<f32> = (0..96_000).map(|n| chorus.next([libm::sinf(n as f32 * 0.06); 2], &c)[0]).collect();
        let levels: Vec<f32> = out[24_000..]
            .chunks(2_400)
            .map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt())
            .collect();
        let (low, high) = levels.iter().fold((f32::MAX, 0.0f32), |(l, h), &x| (l.min(x), h.max(x)));
        assert!(high > 1.2 * low, "{low} {high}");
    }
}

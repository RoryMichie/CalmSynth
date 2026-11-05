//! Surge XT's Dual Delay, ported from sst-effects' Delay.h and Surge's DelayEffect.cpp
//! (GPL-3.0-or-later; CREDITS.md, section 1).
//!
//! Two delay lines, left and right, each read between samples through Surge's 12-tap windowed
//! sinc, their taps fed back into themselves and across into each other:
//!
//! ```text
//! tap      = line read `time` samples back           (each side)
//! tap      = -tap where the feedback is negative (and inverts: Surge's extended range)
//! tap      = clip(tap)                                 off, cubic, tanh, hard at 1, hard at 8
//! tap      = high cut (LP2B), then low cut (HP), Q 0.707 each
//! written  = trixpan(input, channel) + |fb|^3 tap + max(0, crossfeed)^3 other side's tap
//! out      = dry (1 - mix) + widened(tap) mix
//! ```
//!
//! Once a block of 32 it works out its controls, as Surge does, at its own count of samples so
//! that it is the same whatever the host's blocks: the feedback, crossfeed, channel, mix, and
//! width each move a quarter of the way to what is asked a block and in a line across it (Surge's
//! `set_target_smoothed`; at the start they are where they are set, as Surge's are once it has
//! run a few milliseconds), the
//! filters' coefficients glide by a one-pole lag every sample, and the modulation steps:
//!
//! ```text
//! phase    += rate 32 / sample rate;  past 0.5, phase -= 1 and the direction turns
//! step      = (2^(depth / 12) - 1) 32
//! lfo       = 0.99 lfo + step   (or - step, turned)
//! time L    = rate 2^(log2 seconds) + lfo - 6,  time R = ... - lfo - 6
//! ```
//!
//! so that the modulation's offset, in samples, is a leaky ramp up and down whose direction turns
//! once a cycle of the rate: a full sweep takes two cycles. A tap's time glides to where it is
//! asked through a one-pole lag of 0.0001 a sample.
//!
//! Each side reads its line in one of two modes. **Tape** reads at the gliding time, so that a
//! time moved bends the pitch as a tape delay's does. **Clean** jumps: a new time is reached by a
//! linear crossfade from the old tap to the new, half as long as the new delay (from 10 ms to half
//! a second, and never less than a block), a request while a fade runs or within half a sample of
//! where it is passed over; the modulation still glides on top of it.
//!
//! The line is 2^18 samples, as Surge's, whatever the rate: 5.46 seconds at 48 kHz.
//!
//! The feedback, crossfeed, depth, and mix are taken as they come, modulated past their ranges,
//! as Surge's `setvars` takes them: a feedback past 1 grows each echo, held only by the clipping;
//! a mix past 1 takes the dry signal out of phase, and below 0 the wet; a depth below 0 turns the
//! modulation the other way. Where the feedback does not invert (Surge's plain range), a feedback
//! modulated below 0 feeds back its magnitude, as Surge's `fabs` has it. For safety alone, the
//! feedback and crossfeed are held to 4 either way, the depth to four octaves, and the mix to 8,
//! well past what stacked routings reach, and something not a number is taken as the default.

use super::common::Lag;
use super::fx_modulated::{self as fx, BLOCK, Biquad, Fader};
use super::tables::FIR_OFFSET;

/// The line's length in samples, Surge's `max_delay_length`.
pub const LENGTH: usize = 1 << 18;

/// How a side reads its line when its time moves: Surge's line modes, the time's deform.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineMode {
    /// Glides, bending the pitch.
    #[default]
    Tape,
    /// Jumps through a crossfade.
    Clean,
}

/// What the feedback passes through: Surge's clipping modes, the feedback's deform.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Clipping {
    Off,
    /// x - (4/27) x^3, Surge's default.
    #[default]
    Soft,
    Tanh,
    /// At 0 dBFS.
    Hard,
    /// At +18 dBFS, 8.
    Hard18,
}

/// What sets a delay's structure, taken at each control step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modes {
    pub left: LineMode,
    pub right: LineMode,
    /// The right side follows the left's time and mode: Surge's right time deactivated.
    pub linked: bool,
    pub clipping: Clipping,
    /// The feedback below 0 is its magnitude rather than inverting the taps: Surge's plain
    /// (not extended) range, where only a routing reaches below 0.
    pub feedback_magnitude: bool,
}

/// The delay's controls, in natural units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// Seconds.
    pub left: f32,
    pub right: f32,
    /// From -1 to 1: the gain is its magnitude cubed; below 0 the taps are inverted, unless
    /// [`Modes::feedback_magnitude`].
    pub feedback: f32,
    /// From 0 to 1, cubed; below 0, none.
    pub crossfeed: f32,
    /// Hertz; the low cut at 0 or below is none.
    pub low_cut: f32,
    pub high_cut: f32,
    /// The modulation's rate in hertz and depth in cents.
    pub rate: f32,
    pub depth: f32,
    /// -1 for the left channel alone, 0 for both, 1 for the right alone.
    pub channel: f32,
    pub mix: f32,
    /// The side's gain in dB.
    pub width: f32,
}

impl Default for Controls {
    /// Surge's defaults: a quarter of a second each side, feedback at 50 percent, the low cut at
    /// 110 Hz and the high cut at 30 semitones over 440 (2489 Hz), the modulation at 0.25 Hz and
    /// no depth, half mixed.
    fn default() -> Self {
        Self {
            left: 0.25,
            right: 0.25,
            feedback: 0.5,
            crossfeed: 0.0,
            low_cut: 110.0,
            high_cut: 2489.0,
            rate: 0.25,
            depth: 0.0,
            channel: 0.0,
            mix: 0.5,
            width: 0.0,
        }
    }
}

/// Surge's `CleanRetime`: a tap repositioned through a linear crossfade.
#[derive(Clone, Copy, Debug)]
struct Retime {
    active: f32,
    outgoing: f32,
    remaining: i32,
    weight: f32,
    step: f32,
}

impl Retime {
    fn new() -> Self {
        Self { active: 0.0, outgoing: 0.0, remaining: 0, weight: 1.0, step: 0.0 }
    }

    fn instantize(&mut self, base: f32) {
        *self = Self { active: base, outgoing: base, ..Self::new() };
    }

    fn request(&mut self, base: f32, length: i32) {
        if self.remaining > 0 || (base - self.active).abs() < 0.5 {
            return;
        }
        self.outgoing = self.active;
        self.active = base;
        self.remaining = length;
        self.weight = 0.0;
        self.step = 1.0 / length as f32;
    }
}

/// One side's reading: its gliding time, the modulation's gliding offset, and its retime.
#[derive(Clone, Copy, Debug)]
struct Side {
    time: Lag,
    offset: Lag,
    clean: Retime,
    mode: LineMode,
    /// Samples of this block still in a fade, counted at the block's start.
    fading: usize,
}

impl Side {
    fn new() -> Self {
        Self { time: Lag::new(0.0001), offset: Lag::new(0.0001), clean: Retime::new(), mode: LineMode::Tape, fading: 0 }
    }
}

/// Surge's Dual Delay.
pub struct Delay {
    lines: [Vec<f32>; 2],
    wpos: usize,
    sides: [Side; 2],
    feedback: Fader,
    crossfeed: Fader,
    pan: Fader,
    mix: Fader,
    width: Fader,
    low: Biquad,
    high: Biquad,
    low_on: bool,
    negative: bool,
    clipping: Clipping,
    phase: f64,
    lfo: f32,
    up: bool,
    rate: f64,
    /// The sample within the block, from 0; and whether it has begun.
    k: usize,
    started: bool,
}

impl Delay {
    /// Samples of storage a delay takes.
    pub const fn storage() -> usize {
        2 * LENGTH
    }

    pub fn new(rate: f64) -> Self {
        let _ = super::tables::sinc();
        Self::fresh(rate, [vec![0.0; LENGTH], vec![0.0; LENGTH]])
    }

    fn fresh(rate: f64, lines: [Vec<f32>; 2]) -> Self {
        Self {
            lines,
            wpos: 0,
            sides: [Side::new(); 2],
            feedback: Fader::default(),
            crossfeed: Fader::default(),
            pan: Fader::default(),
            mix: Fader::default(),
            width: Fader::default(),
            low: Biquad::default(),
            high: Biquad::default(),
            low_on: true,
            negative: false,
            clipping: Clipping::Soft,
            phase: 0.0,
            lfo: 0.0,
            up: true,
            rate,
            k: 0,
            started: false,
        }
    }

    /// Silence, as when it was made: Surge's `initialize`, the controls taken afresh at the next
    /// sample.
    pub fn clear(&mut self) {
        let mut lines = std::mem::take(&mut self.lines);
        for line in &mut lines {
            line.fill(0.0);
        }
        *self = Self::fresh(self.rate, lines);
    }

    fn fade_samples(&self, delay: f32) -> i32 {
        let floor = (self.rate * 0.01) as i32;
        let cap = (self.rate * 0.5) as i32;
        ((0.5 * delay.abs()) as i32).clamp((BLOCK as i32).max(floor), cap)
    }

    /// Surge's `setvars`.
    fn control(&mut self, c: &Controls, modes: Modes, init: bool) {
        let f = fx::finite;
        let mut fbp = f(c.feedback, 0.0).clamp(-4.0, 4.0);
        self.negative = fbp < 0.0 && !modes.feedback_magnitude;
        fbp = fbp.abs();
        let cube = |x: f32| {
            let x = x.max(0.0);
            x * x * x
        };
        self.feedback.set_target_smoothed(cube(fbp));
        self.crossfeed.set_target_smoothed(cube(f(c.crossfeed, 0.0).min(4.0)));

        let rate = f(c.rate, 1.0).clamp(1e-3, 1e4);
        self.phase += f64::from(fx::envelope_rate_linear(-libm::log2f(rate), self.rate));
        if self.phase > 0.5 {
            self.phase -= 1.0;
            self.up = !self.up;
        }
        let depth = f(c.depth, 0.0).clamp(-4800.0, 4800.0) / 100.0;
        let step = (0.000_000_000_01 + libm::powf(2.0, depth / 12.0) - 1.0) * BLOCK as f32;
        self.lfo = 0.99 * self.lfo + if self.up { step } else { -step };

        let seconds = |s: f32| f64::from(f(s, 0.25).clamp(0.0, 64.0));
        let base_l = (self.rate * seconds(c.left)) as f32;
        let base_r = (self.rate * seconds(if modes.linked { c.left } else { c.right })) as f32;
        let offset = FIR_OFFSET as f32;
        let lfo = self.lfo;
        self.sides[0].time.set(base_l + lfo - offset);
        self.sides[1].time.set(base_r - lfo - offset);
        self.sides[0].offset.set(lfo);
        self.sides[1].offset.set(-lfo);

        let mode_r = if modes.linked { modes.left } else { modes.right };
        for (side, mode) in self.sides.iter_mut().zip([modes.left, mode_r]) {
            if mode != side.mode && mode == LineMode::Clean {
                side.clean.instantize(side.time.v - side.offset.v);
            }
            side.mode = mode;
        }
        let targets = [base_l - offset, base_r - offset];
        for (i, target) in targets.into_iter().enumerate() {
            if init {
                self.sides[i].clean.instantize(target);
            } else {
                let length = self.fade_samples(target);
                self.sides[i].clean.request(target, length);
            }
        }
        if init {
            for side in &mut self.sides {
                side.time.instantize();
                side.offset.instantize();
            }
        }

        self.mix.set_target_smoothed(f(c.mix, 0.5).clamp(-8.0, 8.0));
        self.width.set_target_smoothed(super::db_to_linear(f(c.width, 0.0).clamp(-96.0, 96.0)));
        self.pan.set_target_smoothed(f(c.channel, 0.0).clamp(-1.0, 1.0));

        self.high.low_pass_2b(fx::omega(f(c.high_cut, 1e9).clamp(0.0, 1e9), self.rate), 0.707);
        let low = f(c.low_cut, 0.0);
        self.low_on = low > 0.0;
        self.low.high_pass(fx::omega(low.clamp(0.0, 1e9), self.rate), 0.707);
        self.clipping = modes.clipping;

        if init {
            for fader in [&mut self.feedback, &mut self.crossfeed, &mut self.mix, &mut self.width, &mut self.pan] {
                // Each was set smoothed from nothing, a quarter of the way: there at once instead.
                fader.set_instant(fader.target() * 4.0);
            }
            self.low.instantize();
            self.high.instantize();
        }
        for side in &mut self.sides {
            side.fading = side.clean.remaining.clamp(0, BLOCK as i32) as usize;
        }
    }

    fn read(&mut self, which: usize) -> f32 {
        let (k, wpos) = (self.k, self.wpos);
        let line = &self.lines[which];
        let side = &mut self.sides[which];
        side.time.process();
        side.offset.process();
        match side.mode {
            LineMode::Tape => fx::sinc_read(line, wpos, side.time.v, k),
            LineMode::Clean if k < side.fading => {
                let (gain_in, gain_out) = (side.clean.weight, 1.0 - side.clean.weight);
                side.clean.weight += side.clean.step;
                side.clean.remaining -= 1;
                gain_in * fx::sinc_read(line, wpos, side.clean.active + side.offset.v, k)
                    + gain_out * fx::sinc_read(line, wpos, side.clean.outgoing + side.offset.v, k)
            }
            LineMode::Clean => fx::sinc_read(line, wpos, side.clean.active + side.offset.v, k),
        }
    }

    /// One sample of the delay, dry and wet mixed, of one sample of sound; the controls are read
    /// at each control step.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], controls: &Controls, modes: Modes) -> [f32; 2] {
        if self.k == 0 {
            if !self.started {
                self.started = true;
                self.control(controls, modes, true);
            }
            self.control(controls, modes, false);
        }
        let k = self.k;
        let mut tap = [self.read(0), self.read(1)];
        if self.negative {
            tap = [-tap[0], -tap[1]];
        }
        let clip = |t: f32| match self.clipping {
            Clipping::Off => t,
            Clipping::Soft => fx::softclip(t),
            Clipping::Tanh => fx::tanh7(t),
            Clipping::Hard => fx::hardclip(t, 1.0),
            Clipping::Hard18 => fx::hardclip(t, 8.0),
        };
        tap = tap.map(clip);
        tap = self.high.process(tap);
        if self.low_on {
            tap = self.low.process(tap);
        }
        let mut written = fx::trixpan(self.pan.at(k), x);
        let (fb, cf) = (self.feedback.at(k), self.crossfeed.at(k));
        written[0] += fb * tap[0];
        written[1] += fb * tap[1];
        written[1] += cf * tap[0];
        written[0] += cf * tap[1];
        let at = (self.wpos + k) & (LENGTH - 1);
        self.lines[0][at] = written[0];
        self.lines[1][at] = written[1];
        let wet = fx::widen(tap, self.width.at(k));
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

    fn quiet() -> Controls {
        Controls { feedback: 0.0, low_cut: 0.0, high_cut: 1e9, mix: 1.0, ..Controls::default() }
    }

    /// An impulse comes back after the delay's time, to the sample give or take the sinc.
    #[test]
    fn an_impulse_comes_back_after_the_time() {
        for (seconds, mode) in [(0.1f32, LineMode::Tape), (0.0123, LineMode::Clean)] {
            let mut delay = Delay::new(RATE);
            let c = Controls { left: seconds, right: seconds, ..quiet() };
            let modes = Modes { left: mode, right: mode, ..Modes::default() };
            let out: Vec<f32> =
                (0..10_000).map(|n| delay.next(if n == 0 { [1.0; 2] } else { [0.0; 2] }, &c, modes)[0]).collect();
            let loudest = (100..out.len()).max_by(|&a, &b| out[a].abs().total_cmp(&out[b].abs())).unwrap();
            let expected = (f64::from(seconds) * RATE).round() as i64;
            assert!((loudest as i64 - expected).abs() <= 1, "{seconds}: {loudest} against {expected}");
        }
    }

    /// With feedback f, each echo is f^3 of the one before (no clipping, no filters).
    #[test]
    fn each_echo_is_the_feedback_cubed_of_the_last() {
        let mut delay = Delay::new(RATE);
        let c = Controls { left: 0.01, right: 0.01, feedback: 0.8, ..quiet() };
        let modes = Modes { clipping: Clipping::Off, ..Modes::default() };
        let out: Vec<f32> =
            (0..4_000).map(|n| delay.next(if n == 2000 { [1.0; 2] } else { [0.0; 2] }, &c, modes)[0]).collect();
        let echo = |n: usize| out[2000 + 480 * n - 8..2000 + 480 * n + 9].iter().sum::<f32>();
        let ratio = echo(2) / echo(1);
        assert!((ratio - 0.512).abs() < 0.01, "{ratio}");
    }

    /// Negative feedback inverts the taps; crossfeed carries the left into the right.
    #[test]
    fn negative_feedback_inverts_and_crossfeed_crosses() {
        let mut delay = Delay::new(RATE);
        let c = Controls { left: 0.01, right: 0.01, feedback: -0.5, crossfeed: 1.0, channel: -1.0, ..quiet() };
        let modes = Modes { clipping: Clipping::Off, ..Modes::default() };
        let out: Vec<[f32; 2]> =
            (0..3_000).map(|n| delay.next(if n == 2000 { [1.0, 0.0] } else { [0.0; 2] }, &c, modes)).collect();
        let first = out[2470..2491].iter().map(|s| s[0]).fold(0.0f32, |a, b| if b.abs() > a.abs() { b } else { a });
        assert!(first < -0.5, "{first}");
        let crossed = out[2950..2971].iter().map(|s| s[1].abs()).fold(0.0f32, f32::max);
        assert!(crossed > 0.3, "{crossed}");
    }

    /// The modulation bends the time: with depth the echo of a steady sine is no longer the sine.
    #[test]
    fn the_modulation_moves_the_tap() {
        let run = |depth: f32| {
            let mut delay = Delay::new(RATE);
            let c = Controls { depth, rate: 4.0, ..quiet() };
            (0..48_000)
                .map(|n| delay.next([libm::sinf(n as f32 * 0.05); 2], &c, Modes::default())[0])
                .collect::<Vec<f32>>()
        };
        let (still, moved) = (run(0.0), run(100.0));
        let difference: f32 = still[24_000..].iter().zip(&moved[24_000..]).map(|(a, b)| (a - b).abs()).sum();
        assert!(difference > 100.0, "{difference}");
    }
}

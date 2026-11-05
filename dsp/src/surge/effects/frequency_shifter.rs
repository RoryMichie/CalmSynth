//! Surge XT's Frequency Shifter, ported from Surge's FrequencyShifterEffect.cpp (GPL-3.0-or-later;
//! CREDITS.md, section 1): every frequency of the sound moved up or down by the same number of
//! hertz, by single-sideband modulation, the shifted sound fed back through a delay.
//!
//! The sound read back from the delay line is turned into a pair of quadrature signals by
//! mixing it with a quadrature oscillator a quarter of the rate up (less the shift when it is
//! negative), low passing each half with Surge's halfband (order 6, steep), and mixing it back
//! down with a second quadrature oscillator a quarter of the rate up (plus the shift when it is
//! positive); the sum keeps one sideband, moved by the shift:
//!
//! ```text
//! read   = sinc(line, now - time)                  time = rate 2^log2s - 6, gliding by 0.0001
//! a      = halfband(read o1.r),  b = halfband(read o1.i)
//! wet    = 2 (a o2.r + b o2.i)
//! o1 at pi/2 - min(0, w),  o2 at pi/2 + max(0, w),  w = 2 pi shift / rate
//! line   = x + soft(wet fb)                        fb = feedback^3
//! y      = x (1 - mix) + wet mix
//! ```
//!
//! The right side's shift is the left's times `right`; at exactly 1 its oscillators are pulled a
//! hundredth of the way to the left's each block, so that the two stay locked in phase.
//!
//! The feedback, the right's share, and the delay are taken as they come, modulated past their
//! ranges, as Surge's `setvars` takes them: the feedback stops only at 0 (Surge's
//! `amp_to_linear`) and is held by the soft clip in the loop; the right's share may pass -1 to 1;
//! the delay below 1/256 s shortens down to the line's own floor of a block and the sinc's taps,
//! where Surge's reading holds it. For safety alone the feedback is held to 4 and the right's
//! share to 64 either way.
//!
//! Where it differs from Surge: the delay is in seconds rather than Surge's powers of two, the
//! shift in hertz (tempo sync is the engine's, on the module's seconds); not ported, Surge's stopping the effect once its
//! tail has rung out (here it runs on, its tail falling below hearing). The line is Surge's
//! length, 2^18 samples, so its longest delay is 5.46 s at 48 kHz, as Surge's is.
//!
//! Tested below: a sine at 1 kHz shifted by 200 Hz up comes out at 1.2 kHz and by 200 Hz down at
//! 800 Hz, the other sideband well below it; with no shift and no delay to speak of the wet
//! sound is the dry delayed.

use super::super::blocks::QuadrOsc;
use super::super::common::Lag;
use super::super::fx::{BLOCK, BlockLine, HalfRate, ScalarLine, amp_to_linear, soft_lookup};
use super::super::tables::{FIR_M, FIR_N, FIR_OFFSET, sinc};

/// The delay line's length, Surge's max_delay_length.
pub const LINE: usize = 1 << 18;
/// The shortest and longest delay in seconds, Surge's -8 to 5 in powers of two.
pub const SHORTEST: f32 = 0.003_906_25;
pub const LONGEST: f32 = 32.0;
/// The most shift either way, Surge's extended range, in hertz.
pub const MOST_SHIFT: f32 = 10_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// Hertz, the left's shift.
    pub shift: f32,
    /// The right's shift as a share of the left's, -1 to 1 (past it where modulated).
    pub right: f32,
    /// Seconds.
    pub delay: f32,
    /// 0 to 1, cubed as Surge's amp_to_linear; below 0 is none.
    pub feedback: f32,
    pub mix: f32,
}

impl Default for Controls {
    /// Surge's defaults: no shift, the right as the left, the shortest delay, no feedback, all wet.
    fn default() -> Self {
        Self { shift: 0.0, right: 1.0, delay: SHORTEST, feedback: 0.0, mix: 1.0 }
    }
}

fn finite(x: f32, otherwise: f32) -> f32 {
    if x.is_finite() { x } else { otherwise }
}

/// The frequency shifter, its line of 2 x 2^18 samples made once.
#[derive(Clone, Debug)]
pub struct FrequencyShifter {
    line: Box<[[f32; 2]]>,
    wpos: usize,
    fr: HalfRate,
    fi: HalfRate,
    o1l: QuadrOsc,
    o2l: QuadrOsc,
    o1r: QuadrOsc,
    o2r: QuadrOsc,
    time: Lag,
    feedback: ScalarLine,
    mix: BlockLine,
    rate: f64,
    count: usize,
}

impl FrequencyShifter {
    /// Bytes `new` allocates.
    pub const fn storage() -> usize {
        LINE * 2 * size_of::<f32>()
    }

    pub fn new(rate: f64, first: &Controls) -> Self {
        let mut shifter = Self {
            line: vec![[0.0; 2]; LINE].into_boxed_slice(),
            wpos: 0,
            fr: HalfRate::new(6, true),
            fi: HalfRate::new(6, true),
            o1l: QuadrOsc::default(),
            o2l: QuadrOsc::default(),
            o1r: QuadrOsc::default(),
            o2r: QuadrOsc::default(),
            time: Lag::new(0.0001),
            feedback: ScalarLine::new(true),
            mix: BlockLine::default(),
            rate,
            count: 0,
        };
        shifter.init(first);
        shifter
    }

    fn init(&mut self, first: &Controls) {
        self.line.fill([0.0; 2]);
        self.wpos = 0;
        self.fr.reset();
        self.fi.reset();
        self.setvars(first);
        self.count = 0;
    }

    /// Back to the start, as Surge's suspend: its oscillators, lags, and mix go on from where
    /// they were, as Surge's do.
    pub fn reset(&mut self, first: &Controls) {
        self.init(first);
    }

    fn setvars(&mut self, c: &Controls) {
        let d = Controls::default();
        self.feedback.new_value(amp_to_linear(finite(c.feedback, d.feedback).clamp(0.0, 4.0)));
        let delay = finite(c.delay, d.delay).clamp(0.0, LONGEST);
        // Surge's samplerate * note_to_pitch(12 log2 s) - FIRoffset.
        self.time.set((self.rate as f32) * delay - FIR_OFFSET as f32);
        self.mix.set_target_smoothed(finite(c.mix, d.mix));
        let shift = f64::from(finite(c.shift, 0.0).clamp(-MOST_SHIFT, MOST_SHIFT));
        let mut omega = shift * std::f64::consts::PI * 2.0 / self.rate;
        let quarter = std::f64::consts::PI * 0.5;
        self.o1l.set_rate((quarter - omega.min(0.0)) as f32);
        self.o2l.set_rate((quarter + omega.max(0.0)) as f32);
        let right = finite(c.right, 1.0).clamp(-64.0, 64.0);
        if right == 1.0 {
            let a = 0.01f64;
            let pull = |r: &mut f32, l: f32| *r = (a * f64::from(l) + (1.0 - a) * f64::from(*r)) as f32;
            pull(&mut self.o1r.r, self.o1l.r);
            pull(&mut self.o1r.i, self.o1l.i);
            pull(&mut self.o2r.r, self.o2l.r);
            pull(&mut self.o2r.i, self.o2l.i);
        } else {
            omega *= f64::from(right);
        }
        self.o1r.set_rate((quarter - omega.min(0.0)) as f32);
        self.o2r.set_rate((quarter + omega.max(0.0)) as f32);
    }

    /// One sample, its controls taken at each block's start.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], c: &Controls) -> [f32; 2] {
        if self.count == 0 {
            self.setvars(c);
        }
        let k = self.count;
        self.time.process();
        let t = self.time.v;
        let i_dtime = (t as i32).clamp((FIR_N + BLOCK) as i32, (LINE - FIR_N - 1) as i32) as usize;
        let rp = (self.wpos + k).wrapping_sub(i_dtime);
        let place = ((FIR_M as f32 * ((i_dtime + 1) as f32 - t)) as i32).clamp(0, FIR_M as i32 - 1) as usize;
        let table = &sinc().table_1x;
        let base = FIR_N * place + FIR_N;
        let mut read = [0.0f32; 2];
        for i in 0..FIR_N {
            let at = rp.wrapping_sub(i) & (LINE - 1);
            let tap = table[base - i];
            read[0] += self.line[at][0] * tap;
            read[1] += self.line[at][1] * tap;
        }
        self.o1l.process();
        self.o1r.process();
        let (lr, rr) = self.fr.process(read[0] * self.o1l.r, read[1] * self.o1r.r);
        let (li, ri) = self.fi.process(read[0] * self.o1l.i, read[1] * self.o1r.i);
        self.o2l.process();
        self.o2r.process();
        let wet = [2.0 * (lr * self.o2l.r + li * self.o2l.i), 2.0 * (rr * self.o2r.r + ri * self.o2r.i)];
        self.feedback.process();
        let wp = (self.wpos + k) & (LINE - 1);
        let fb = self.feedback.v;
        self.line[wp] = [x[0] + soft_lookup(wet[0] * fb), x[1] + soft_lookup(wet[1] * fb)];
        let out = [self.mix.fade(k, x[0], wet[0]), self.mix.fade(k, x[1], wet[1])];
        self.count += 1;
        if self.count == BLOCK {
            self.count = 0;
            self.wpos = (self.wpos + BLOCK) & (LINE - 1);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// The amplitude of `f` in `y` by correlation.
    fn level(y: &[f32], f: f64) -> f64 {
        let (mut s, mut c) = (0.0, 0.0);
        for (n, &v) in y.iter().enumerate() {
            let p = 2.0 * std::f64::consts::PI * f * n as f64 / RATE;
            s += f64::from(v) * p.sin();
            c += f64::from(v) * p.cos();
        }
        2.0 * (s * s + c * c).sqrt() / y.len() as f64
    }

    fn shifted(shift: f32) -> Vec<f32> {
        let c = Controls { shift, ..Controls::default() };
        let mut fx = FrequencyShifter::new(RATE, &c);
        let mut out = Vec::new();
        for n in 0..48_000 {
            let x = (2.0 * std::f64::consts::PI * 1_000.0 * n as f64 / RATE).sin() as f32 * 0.5;
            let y = fx.next([x, x], &c);
            if n >= 24_000 {
                out.push(y[0]);
            }
        }
        out
    }

    #[test]
    fn it_shifts_up_and_down() {
        let up = shifted(200.0);
        assert!(level(&up, 1_200.0) > 0.4, "{}", level(&up, 1_200.0));
        assert!(level(&up, 800.0) < 0.01, "{}", level(&up, 800.0));
        assert!(level(&up, 1_000.0) < 0.01, "{}", level(&up, 1_000.0));
        let down = shifted(-200.0);
        assert!(level(&down, 800.0) > 0.4, "{}", level(&down, 800.0));
        assert!(level(&down, 1_200.0) < 0.01, "{}", level(&down, 1_200.0));
    }

    #[test]
    fn with_no_shift_it_is_a_delay() {
        let same = shifted(0.0);
        assert!(level(&same, 1_000.0) > 0.45, "{}", level(&same, 1_000.0));
    }
}

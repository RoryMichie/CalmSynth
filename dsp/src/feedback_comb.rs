//! Serum's comb filters, Cmb + to Cmb HL6-, as its code builds them (serum-notes/serum-filter.md,
//! section 4): the sound through Serum's soft clip into a delay line; what the line gives back a
//! period later, times the feedback and held to 5/6 either way, through a filter in the loop, is
//! added back into the line a step behind, and is the wet. It runs at twice the rate, as Serum's
//! voices do, the two steps of a sample averaged. Each step of an input x, the line's place n:
//!
//! ```text
//! line[n] = x
//! d glides to 2 rate / frequency + 1 by pi 50 / (4 rate) of the way a step
//! y = the line read at n - d, between samples by the Catmull-Rom cubic
//! rings:   v = loop(clamp(g y, -5/6, 5/6));  line[n - 1] += v
//! flange:  v = loop(clamp(y, -5/6, 5/6));    line[n - 1] += g v
//! out = wet v + dry x_before
//! ```
//!
//! Rings, Serum's Cmb types, hears only what goes round; flange, its Flg types, hears the delayed
//! sound itself whatever the feedback, so that with the dry it cuts notches even at none.
//!
//! Phased, Serum's FPhs types, the loop's filter is followed by two first-order allpasses on
//! Serum's coefficient tan(w) - 1 at the frequency, as its stage phaser's are (dsp/
//! stage_phaser.rs), their input held to 5/6 either way, once a step.
//!
//! The loop's filter is a high pass at about 1 Hz against a creeping offset, or a one-pole low
//! pass after it, or a one-pole high pass of its own, or both one-poles in a row; each one-pole
//! is Serum's 6 dB filter in two half-steps (dsp/src/chamberlin.rs, the 6 dB responses).

use crate::chamberlin::soft_clip;

/// Which filter is in the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CombLoop {
    /// A high pass at about 1 Hz alone.
    Plain,
    /// That, then a one-pole low pass.
    LowPass,
    /// A one-pole high pass.
    HighPass,
    /// A one-pole high pass, then a one-pole low pass.
    Both,
}

/// The lowest frequency, in hertz, the line is long enough for.
pub const LOWEST: f32 = 5.0;

/// The most what comes back may be either way.
const MOST_BACK: f32 = 5.0 / 6.0;

/// The blocker's step at 44.1 kHz, Serum's, about 1 Hz.
pub(crate) const BLOCKER: f32 = 0.000_071;

/// Serum's 6 dB one-pole, the half-step driven by the input before and then by the input now,
/// the three outputs brought to one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pole {
    low: f32,
    /// The input before less the low: what drives the first half-step.
    high: f32,
}

impl Pole {
    /// The blocker's single step: the low moves by the high it left, and the high is what is left.
    #[inline(always)]
    pub(crate) fn block(&mut self, x: f32, f: f32) -> f32 {
        self.low += f * self.high;
        self.high = x - self.low;
        self.high
    }

    #[inline(always)]
    pub(crate) fn low_pass(&mut self, x: f32, f: f32) -> f32 {
        let before = self.low;
        let first = self.low + f * self.high;
        let second = first + f * (x - first);
        self.low = second;
        self.high = x - second;
        0.25 * before + 0.5 * first + 0.25 * second
    }

    #[inline(always)]
    pub(crate) fn high_pass(&mut self, x: f32, f: f32) -> f32 {
        let before = self.high;
        let first = self.low + f * self.high;
        let middle = x - first;
        let second = first + f * middle;
        self.low = second;
        self.high = x - second;
        0.25 * before + 0.5 * middle + 0.25 * self.high
    }
}

/// What the comb is given for a sample: hertz, the feedback signed, the loop filter's place in
/// octaves from the frequency, and plain gains.
#[derive(Clone, Copy, Debug)]
pub struct CombSettings {
    pub frequency: f32,
    pub feedback: f32,
    /// For a low or high pass, its place; for both, how far below the high pass and above the low
    /// pass sit.
    pub filter: f32,
    pub drive: f32,
    pub dry: f32,
    pub wet: f32,
    /// Two allpasses after the loop's filter: Serum's FPhs types.
    pub phased: bool,
}

pub struct FeedbackComb {
    line: Vec<f32>,
    mask: usize,
    at: usize,
    delay: f32,
    started: bool,
    blocker: Pole,
    high: Pole,
    low: Pole,
    before: f32,
    rate: f32,
    /// The allpasses' input, first output, and last output before.
    phase: [f32; 3],
}

impl FeedbackComb {
    pub fn new(sample_rate: f64) -> Self {
        let length = Self::length(sample_rate);
        Self {
            line: vec![0.0; length],
            mask: length - 1,
            at: 0,
            delay: 0.0,
            started: false,
            blocker: Pole::default(),
            high: Pole::default(),
            low: Pole::default(),
            before: 0.0,
            rate: sample_rate as f32,
            phase: [0.0; 3],
        }
    }

    fn length(sample_rate: f64) -> usize {
        ((2.0 * sample_rate / f64::from(LOWEST)) as usize + 8).next_power_of_two()
    }

    /// Silent again, as new, its line kept and emptied: nothing is allocated.
    pub fn clear(&mut self) {
        self.line.fill(0.0);
        self.at = 0;
        self.delay = 0.0;
        self.started = false;
        self.blocker = Pole::default();
        self.high = Pole::default();
        self.low = Pole::default();
        self.before = 0.0;
        self.phase = [0.0; 3];
    }

    /// The bytes [`FeedbackComb::new`] takes at `sample_rate`.
    pub fn bytes(sample_rate: f64) -> usize {
        Self::length(sample_rate) * size_of::<f32>()
    }

    /// 2 sin(pi f / (4 rate)) for a one-pole at f hertz, held to its top, a quarter of the steps.
    fn coefficient(&self, hertz: f32) -> f32 {
        let along = (hertz / (4.0 * self.rate)).clamp(0.0, 0.25);
        2.0 * (std::f32::consts::PI * along).sin()
    }

    #[inline(always)]
    fn read(&self, place: f32) -> f32 {
        let whole = place.floor();
        let t = place - whole;
        let i = whole as i64 as usize;
        let at = |k: usize| self.line[k & self.mask];
        let (p0, p1, p2, p3) = (at(i.wrapping_sub(1)), at(i), at(i.wrapping_add(1)), at(i.wrapping_add(2)));
        let c1 = 0.5 * (p2 - p0);
        let c2 = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3;
        let c3 = 1.5 * (p1 - p2) + 0.5 * (p3 - p0);
        ((c3 * t + c2) * t + c1) * t + p1
    }

    pub fn next(&mut self, x: f32, s: &CombSettings, kind: CombLoop, flange: bool) -> f32 {
        let x = soft_clip(x * s.drive);
        let longest = (self.mask - 4) as f32;
        let target = (2.0 * self.rate / s.frequency.max(LOWEST) + 1.0).clamp(2.0, longest);
        let glide = std::f32::consts::PI * 50.0 / (4.0 * self.rate);
        if !self.started {
            self.delay = target;
            self.started = true;
        }
        let g = s.feedback.clamp(-1.0, 1.0);
        let blocker = BLOCKER * 44_100.0 / self.rate;
        let (f_high, f_low) = match kind {
            CombLoop::Plain => (0.0, 0.0),
            CombLoop::LowPass => (0.0, self.coefficient(s.frequency * s.filter.exp2())),
            CombLoop::HighPass => (self.coefficient(s.frequency * s.filter.exp2()), 0.0),
            CombLoop::Both => {
                (self.coefficient(s.frequency * (-s.filter).exp2()), self.coefficient(s.frequency * s.filter.exp2()))
            }
        };
        // Serum's allpass coefficient at the frequency, a step at twice the rate.
        let a = if s.phased {
            libm::tanf((std::f32::consts::TAU * s.frequency.max(LOWEST) / (4.0 * self.rate)).min(1.5)) - 1.0
        } else {
            0.0
        };
        let mut sum = 0.0;
        for _ in 0..2 {
            self.at &= self.mask;
            self.line[self.at] = x;
            self.delay += (target - self.delay) * glide;
            let y = self.read(self.at as f32 + (self.line.len() as f32) - self.delay);
            let back = (if flange { y } else { g * y }).clamp(-MOST_BACK, MOST_BACK);
            let v = match kind {
                CombLoop::Plain | CombLoop::LowPass => {
                    // The blocker in one step: its low moves by the high it left, and the high is
                    // what is left of the sound.
                    self.blocker.low += blocker * self.blocker.high;
                    self.blocker.high = back - self.blocker.low;
                    if kind == CombLoop::LowPass {
                        self.low.low_pass(self.blocker.high, f_low)
                    } else {
                        self.blocker.high
                    }
                }
                CombLoop::HighPass => self.high.high_pass(back, f_high),
                CombLoop::Both => {
                    let h = self.high.high_pass(back, f_high);
                    self.low.low_pass(h, f_low)
                }
            };
            let v = if s.phased {
                // Two allpasses, y = a (u - y') + u', the second on the first's.
                let [u_before, first_before, last] = self.phase;
                let u = v.clamp(-MOST_BACK, MOST_BACK);
                let first = a * (u - first_before) + u_before;
                let second = a * (first - last) + first_before;
                self.phase = [u, first, second];
                second
            } else {
                v
            };
            let behind = self.at.wrapping_sub(1) & self.mask;
            self.line[behind] += if flange { g * v } else { v };
            sum += s.wet * v + s.dry * self.before;
            self.before = x;
            self.at += 1;
        }
        0.5 * sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(frequency: f32, feedback: f32) -> CombSettings {
        CombSettings { frequency, feedback, filter: 0.0, drive: 1.0, dry: 0.0, wet: 1.0, phased: false }
    }

    #[test]
    fn a_click_comes_back_each_period_by_the_feedback() {
        // At 48 kHz and 480 Hz the loop is 100 samples; the click is first back after 100.5, each
        // time after times the feedback, the blocker taking next to nothing.
        let mut comb = FeedbackComb::new(48_000.0);
        let s = settings(480.0, 0.5);
        let out: Vec<f32> =
            (0..1_000).map(|i| comb.next(if i == 0 { 0.2 } else { 0.0 }, &s, CombLoop::Plain, false)).collect();
        let peak = |from: usize, to: usize| out[from..to].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let (first, second) = (peak(90, 110), peak(190, 210));
        assert!(first > 0.03 && (second / first - 0.5).abs() < 0.05, "{first} {second}");
        assert!(peak(0, 90) < 1e-6, "nothing comes before the period");
    }

    #[test]
    fn phased_with_no_feedback_the_wet_is_the_delayed_sound_through_an_allpass_at_its_level() {
        // A flange at no feedback with the plain loop, phased: the allpasses change the phase
        // and not the level, so a steady sine comes out of the wet as loud as it went in.
        let s =
            CombSettings { frequency: 480.0, feedback: 0.0, filter: 0.0, drive: 1.0, dry: 0.0, wet: 1.0, phased: true };
        for hertz in [200.0f32, 1000.0] {
            let mut comb = FeedbackComb::new(48_000.0);
            let out: Vec<f32> = (0..48_000)
                .map(|i| {
                    comb.next(
                        0.1 * (std::f32::consts::TAU * hertz * i as f32 / 48_000.0).sin(),
                        &s,
                        CombLoop::Plain,
                        true,
                    )
                })
                .collect();
            let level = (out[24_000..].iter().map(|v| v * v).sum::<f32>() / 24_000.0).sqrt();
            assert!((level / (0.1 / std::f32::consts::SQRT_2) - 1.0).abs() < 0.03, "{hertz} Hz: {level}");
        }
    }

    #[test]
    fn a_negative_feedback_turns_each_return_over() {
        let mut comb = FeedbackComb::new(48_000.0);
        let s = settings(480.0, -0.5);
        let out: Vec<f32> =
            (0..1_000).map(|i| comb.next(if i == 0 { 0.2 } else { 0.0 }, &s, CombLoop::Plain, false)).collect();
        let sum = |from: usize, to: usize| out[from..to].iter().sum::<f32>();
        assert!(sum(90, 110) < 0.0 && sum(190, 210) > 0.0, "{} {}", sum(90, 110), sum(190, 210));
    }

    #[test]
    fn it_stays_finite_and_held_with_everything_at_its_most() {
        for (kind, phased) in [CombLoop::Plain, CombLoop::LowPass, CombLoop::HighPass, CombLoop::Both]
            .into_iter()
            .flat_map(|k| [(k, false), (k, true)])
        {
            let mut comb = FeedbackComb::new(44_100.0);
            let s = CombSettings {
                frequency: 3_000.0,
                feedback: 1.0,
                filter: 3.0,
                drive: 16.0,
                dry: 1.0,
                wet: 1.0,
                phased,
            };
            for i in 0..50_000 {
                let x = if i % 37 < 18 { 1.0 } else { -1.0 };
                let y = comb.next(x, &s, kind, i % 2 == 0);
                assert!(y.is_finite() && y.abs() < 10.0, "{kind:?} at {i}: {y}");
            }
        }
    }

    #[test]
    fn a_flange_hears_the_delayed_sound_at_no_feedback_and_cuts_notches_with_the_dry() {
        // Dry and wet alike at no feedback: the sound and itself a period late, which cancel at
        // half the frequency.
        let s = CombSettings {
            frequency: 480.0,
            feedback: 0.0,
            filter: 0.0,
            drive: 1.0,
            dry: 0.5,
            wet: 0.5,
            phased: false,
        };
        let level = |hertz: f32| {
            let mut comb = FeedbackComb::new(48_000.0);
            let out: Vec<f32> = (0..24_000)
                .map(|i| {
                    comb.next(
                        0.1 * (std::f32::consts::TAU * hertz * i as f32 / 48_000.0).sin(),
                        &s,
                        CombLoop::Plain,
                        true,
                    )
                })
                .collect();
            (out[12_000..].iter().map(|v| v * v).sum::<f32>() / 12_000.0).sqrt()
        };
        let (notch, peak) = (level(240.0), level(480.0));
        assert!(notch < 0.1 * peak, "{notch} {peak}");
    }
}

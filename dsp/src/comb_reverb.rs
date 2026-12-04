//! Serum's Reverb, Combs, and Allpasses filter types, as its code builds them (serum-notes/serum-
//! filter.md, section 4): Freeverb's eight combs, each with a low pass in its loop, side by side,
//! and its four allpasses after them, their lengths Freeverb's tunings over the frequency, so that
//! the reverb is a small room tuned by the cutoff. It runs at twice the rate, as Serum's voices do,
//! the two steps of a sample averaged. Each step of an input x, through Serum's soft clip:
//!
//! ```text
//! comb i:      y = line[n - c_i];  low += (y - low)(1 - damping);  line[n] = feedback low + x;  sum += y
//! allpass j:   v = line[n - a_j];  out = v - 0.5 u;  line[n] = u + 0.5 out;  u = out   (u first the sum)
//! out = wet u + dry x
//! c_i = TUNING_i 64.6 / frequency (2 rate / 88,200) steps, and a_j likewise
//! ```
//!
//! With the allpasses alone each reads through a low pass and a slow tracker of its offset first,
//! and its gain is the feedback.

use crate::chamberlin::soft_clip;

/// Freeverb's comb and allpass lengths, in samples at 44.1 kHz.
const COMBS: [f32; 8] = [1116.0, 1188.0, 1277.0, 1356.0, 1422.0, 1491.0, 1557.0, 1617.0];
const ALLPASSES: [f32; 4] = [556.0, 441.0, 341.0, 225.0];

/// What a tuning is multiplied by over the frequency, at Serum's voices' 88.2 kHz.
const SCALE: f32 = 64.6;

/// The lowest frequency the lines are long enough for, in hertz.
pub const LOWEST: f32 = 16.0;

/// Which of Serum's three types it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReverbForm {
    /// The combs into the allpasses: Serum's Reverb.
    Both,
    /// The combs alone: Serum's Combs.
    Combs,
    /// The allpasses alone, their gain the feedback: Serum's Allpasses.
    Allpasses,
}

#[derive(Clone, Copy, Debug)]
pub struct ReverbSettings {
    pub frequency: f32,
    pub feedback: f32,
    pub damping: f32,
    pub drive: f32,
    pub dry: f32,
    pub wet: f32,
}

pub struct CombReverb {
    lines: Vec<f32>,
    length: usize,
    at: usize,
    lows: [f32; 12],
    offsets: [f32; 4],
    steps_per_88k: f32,
}

impl CombReverb {
    pub fn new(sample_rate: f64) -> Self {
        let length = Self::length(sample_rate);
        Self {
            lines: vec![0.0; 12 * length],
            length,
            at: 0,
            lows: [0.0; 12],
            offsets: [0.0; 4],
            steps_per_88k: (2.0 * sample_rate / 88_200.0) as f32,
        }
    }

    fn length(sample_rate: f64) -> usize {
        let longest = f64::from(COMBS[7] * SCALE / LOWEST) * 2.0 * sample_rate / 88_200.0;
        (longest as usize + 4).next_power_of_two()
    }

    /// The bytes [`CombReverb::new`] takes at `sample_rate`.
    pub fn bytes(sample_rate: f64) -> usize {
        12 * Self::length(sample_rate) * size_of::<f32>()
    }

    #[inline(always)]
    fn tap(&self, line: usize, back: usize) -> f32 {
        self.lines[line * self.length + (self.at.wrapping_sub(back) & (self.length - 1))]
    }

    #[inline(always)]
    fn put(&mut self, line: usize, v: f32) {
        let at = self.at & (self.length - 1);
        self.lines[line * self.length + at] = v;
    }

    pub fn next(&mut self, x: f32, s: &ReverbSettings, form: ReverbForm) -> f32 {
        let x = soft_clip(x * s.drive);
        let along = self.steps_per_88k * SCALE / s.frequency.max(LOWEST);
        let most = self.length - 1;
        let back = |tuning: f32| ((tuning * along).round() as usize).clamp(1, most);
        let combs = COMBS.map(back);
        let allpasses = ALLPASSES.map(back);
        let keep = 1.0 - s.damping.clamp(0.0, 1.0);
        let feedback = s.feedback.clamp(-0.999, 0.999);
        let mut sum = 0.0;
        for _ in 0..2 {
            self.at = self.at.wrapping_add(1);
            let mut u = x;
            if form != ReverbForm::Allpasses {
                let mut total = 0.0;
                for (i, &c) in combs.iter().enumerate() {
                    let y = self.tap(i, c);
                    self.lows[i] += (y - self.lows[i]) * keep;
                    let low = self.lows[i];
                    self.put(i, feedback * low + x);
                    total += y;
                }
                u = total;
            }
            if form != ReverbForm::Combs {
                let g = if form == ReverbForm::Allpasses { feedback } else { 0.5 };
                for (j, &a) in allpasses.iter().enumerate() {
                    let mut v = self.tap(8 + j, a);
                    if form == ReverbForm::Allpasses {
                        self.lows[8 + j] += (v - self.lows[8 + j]) * keep;
                        self.offsets[j] += (self.lows[8 + j] - self.offsets[j]) * 0.01;
                        v = self.lows[8 + j] - self.offsets[j];
                    }
                    let out = v - g * u;
                    self.put(8 + j, u + g * out);
                    u = out;
                }
            }
            sum += s.wet * u + s.dry * x;
        }
        0.5 * sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(frequency: f32, feedback: f32) -> ReverbSettings {
        ReverbSettings { frequency, feedback, damping: 0.0, drive: 1.0, dry: 0.0, wet: 1.0 }
    }

    #[test]
    fn a_click_first_comes_back_after_the_shortest_comb() {
        // At 44.1 kHz and 1,000 Hz the shortest comb is 1116 * 64.6 / 1000 = 72 steps, 36 samples.
        let mut r = CombReverb::new(44_100.0);
        let s = settings(1_000.0, 0.5);
        let out: Vec<f32> = (0..400).map(|i| r.next(if i == 0 { 0.5 } else { 0.0 }, &s, ReverbForm::Combs)).collect();
        let first = out.iter().position(|v| v.abs() > 1e-4).unwrap();
        assert!((35..=37).contains(&first), "first heard at {first}");
    }

    #[test]
    fn its_tail_lasts_longer_with_more_feedback_and_less_with_damping() {
        let tail = |feedback: f32, damping: f32| {
            let mut r = CombReverb::new(44_100.0);
            let s = ReverbSettings { damping, ..settings(500.0, feedback) };
            let out: Vec<f32> =
                (0..44_100).map(|i| r.next(if i == 0 { 0.5 } else { 0.0 }, &s, ReverbForm::Both)).collect();
            out[8_000..12_000].iter().map(|v| v * v).sum::<f32>()
        };
        assert!(tail(0.9, 0.0) > 10.0 * tail(0.5, 0.0));
        assert!(tail(0.9, 0.0) > 1.5 * tail(0.9, 0.8), "{} {}", tail(0.9, 0.0), tail(0.9, 0.8));
    }

    #[test]
    fn it_stays_finite_with_everything_at_its_most() {
        for form in [ReverbForm::Both, ReverbForm::Combs, ReverbForm::Allpasses] {
            let mut r = CombReverb::new(48_000.0);
            let s =
                ReverbSettings { frequency: 20_000.0, feedback: 1.0, damping: 0.0, drive: 16.0, dry: 1.0, wet: 1.0 };
            for i in 0..50_000 {
                let x = if i % 41 < 20 { 1.0 } else { -1.0 };
                let y = r.next(x, &s, form);
                assert!(y.is_finite() && y.abs() < 1e3, "{form:?} at {i}: {y}");
            }
        }
    }
}

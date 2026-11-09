//! Autotune: a voice's pitch moved towards a target, by pitch-synchronous overlap-add (TD-PSOLA),
//! so that its formants stay where they are (Rory, 9 November 2026).
//!
//! The pitch is tracked by YIN (crate::pitch_tracker). The sound comes out L = 2 P + 2 samples late,
//! P the longest period searched, so that every grain is in before it is needed. Grains are taken
//! about analysis marks a period apart and laid about synthesis marks a corrected period apart:
//!
//! ```text
//! P   = the period heard about the mark, or 5 ms where the sound is not pitched
//! r   = 2^(shift / 12), 1 where not pitched
//! s'  = s + P / r                 the next synthesis mark
//! a   = the last analysis mark at or before s, marks P apart
//! out[s + t] += x[a + t] * w(t) / r,   w(t) = 1/2 + cos(pi t / P) / 2, |t| < P, read between samples
//! ```
//!
//! Each window is laid about the mark's own place, between samples, so Hann windows two periods
//! long a period apart add to exactly 1, so where nothing is moved the sound comes
//! out as it went in, late. Moved, they lie P / r apart and add to about r, which the 1 / r takes
//! out. The estimate used for a mark is the one made 1 / lowest after it, as the tracker is about
//! that late.
//!
//! The shift is the correction, smoothed over the retune speed, and the transposition. The
//! correction is amount times the distance from the pitch heard to the target: the nearest note of
//! the scale, kept until the voice is more than 0.6 of a semitone from it, or the target given.

use core::f64::consts::PI;

use crate::pitch_tracker::PitchTracker;

/// The scales, as the pitch classes from the key in each, a bit for each.
pub const SCALES: [(&str, u16); 6] = [
    ("chromatic", 0b1111_1111_1111),
    ("major", 0b1010_1011_0101),
    ("natural minor", 0b0101_1010_1101),
    ("harmonic minor", 0b1001_1010_1101),
    ("major pentatonic", 0b0010_1001_0101),
    ("minor pentatonic", 0b0100_1010_1001),
];

/// What the autotune is moved by at a sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TuneParams {
    /// From 0, none, to 1, all the way to the target.
    pub amount: f32,
    /// Seconds for the correction to reach the target: 0 at once.
    pub speed: f32,
    /// Semitones added after the correction.
    pub transpose: f32,
    /// The target, in semitones from the A at 440 Hz, where one is given and not the scale's.
    pub target: Option<f32>,
    /// How pitched the sound must be to be moved, from 0 to 1.
    pub clarity: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Heard {
    time: u64,
    frequency: f64,
    clarity: f32,
}

const HISTORY: usize = 64;

/// An autotune. Its buffers are made with it.
pub struct Autotune {
    tracker: PitchTracker,
    rate: f64,
    lowest: f64,
    highest: f64,
    /// The key's pitch class, C at 0, and the scale's.
    key: u8,
    scale: u16,
    longest: usize,
    latency: usize,
    input: Box<[[f32; 2]]>,
    out: Box<[[f32; 2]]>,
    count: u64,
    history: [Heard; HISTORY],
    heard: usize,
    synthesis: f64,
    analysis: f64,
    correction: f32,
    target: Option<f32>,
    /// The pitch heard at the latest mark, in semitones from the A at 440 Hz, and the shift laid
    /// on it.
    pitch: f32,
    shift: f32,
}

impl Autotune {
    /// An autotune at `rate`, hearing from `lowest` to `highest` hertz, in a key (C at 0) and
    /// scale (an index into [`SCALES`]).
    pub fn new(rate: f64, lowest: f64, highest: f64, key: u8, scale: usize) -> Self {
        let longest = Self::longest(rate, lowest);
        let latency = 2 * longest + 2;
        let size = latency + 2 * longest + 64;
        Self {
            tracker: PitchTracker::new(rate, lowest, highest),
            rate,
            lowest,
            highest,
            key: key % 12,
            scale: SCALES[scale.min(SCALES.len() - 1)].1,
            longest,
            latency,
            input: vec![[0.0; 2]; size].into(),
            out: vec![[0.0; 2]; size].into(),
            count: 0,
            history: [Heard::default(); HISTORY],
            heard: 0,
            synthesis: 0.0,
            analysis: 0.0,
            correction: 0.0,
            target: None,
            pitch: 0.0,
            shift: 0.0,
        }
    }

    fn longest(rate: f64, lowest: f64) -> usize {
        libm::ceil(rate / lowest.max(20.0)) as usize
    }

    /// How late what comes out is, in samples, at `rate` with the lowest frequency `lowest`.
    pub fn latency(rate: f64, lowest: f64) -> usize {
        2 * Self::longest(rate, lowest) + 2
    }

    /// What one takes, beyond its own size.
    pub fn memory(rate: f64, lowest: f64) -> usize {
        let longest = Self::longest(rate, lowest);
        2 * (Self::latency(rate, lowest) + 2 * longest + 64) * size_of::<[f32; 2]>()
    }

    /// The pitch heard at the latest mark, in semitones from the A at 440 Hz, and the shift
    /// laid on it, in semitones.
    pub fn heard(&self) -> (f32, f32) {
        (self.pitch, self.shift)
    }

    /// Forgets everything heard, as it was when made.
    pub fn clear(&mut self) {
        self.tracker = PitchTracker::new(self.rate, self.lowest, self.highest);
        self.input.fill([0.0; 2]);
        self.out.fill([0.0; 2]);
        self.count = 0;
        self.history = [Heard::default(); HISTORY];
        self.heard = 0;
        self.synthesis = 0.0;
        self.analysis = 0.0;
        self.correction = 0.0;
        self.target = None;
        self.pitch = 0.0;
        self.shift = 0.0;
    }

    /// Hears a sample, and gives the sound moved and the sound as it came, both as late.
    pub fn next(&mut self, sample: [f32; 2], params: &TuneParams) -> ([f32; 2], [f32; 2]) {
        let size = self.input.len() as u64;
        let n = self.count;
        self.input[(n % size) as usize] = sample;
        if self.tracker.push(0.5 * (sample[0] + sample[1])) {
            let estimate = self.tracker.estimate();
            self.heard = (self.heard + 1) % HISTORY;
            self.history[self.heard] = Heard { time: n, frequency: estimate.frequency, clarity: estimate.clarity };
        }
        self.count += 1;
        let Some(playing) = n.checked_sub(self.latency as u64) else {
            return ([0.0; 2], [0.0; 2]);
        };
        if playing == 0 {
            self.synthesis = 0.0;
            self.analysis = 0.0;
        }
        // Every grain whose first sample is this one or the next.
        while self.synthesis - (self.longest as f64) <= (playing + 1) as f64 {
            self.grain(params);
        }
        let slot = (playing % size) as usize;
        let wet = self.out[slot];
        self.out[slot] = [0.0; 2];
        (wet, self.input[slot])
    }

    /// The estimate made about 1 / lowest after `time`: the latest made by then, or the oldest
    /// kept.
    fn heard_about(&self, time: f64) -> Heard {
        let wanted = time + self.longest as f64;
        let at = |back: usize| self.history[(self.heard + HISTORY - back) % HISTORY];
        (0..HISTORY).map(at).find(|heard| heard.time as f64 <= wanted).unwrap_or_else(|| at(HISTORY - 1))
    }

    /// The nearest note of the scale to `semitones`, keeping the last until 0.6 of a semitone away.
    fn nearest(&mut self, semitones: f32) -> f32 {
        if let Some(kept) = self.target
            && (semitones - kept).abs() < 0.6
        {
            return kept;
        }
        let midi = semitones + 69.0;
        let mut best = midi.round();
        let mut distance = f32::MAX;
        for offset in -6i32..=6 {
            let note = midi.round() as i32 + offset;
            let class = (note - i32::from(self.key)).rem_euclid(12);
            if self.scale & (1 << class) != 0 && (midi - note as f32).abs() < distance {
                distance = (midi - note as f32).abs();
                best = note as f32;
            }
        }
        let target = best - 69.0;
        self.target = Some(target);
        target
    }

    fn grain(&mut self, params: &TuneParams) {
        let size = self.input.len() as i64;
        let mark = self.synthesis;
        let heard = self.heard_about(mark);
        let pitched = heard.clarity >= params.clarity && heard.frequency > 0.0;
        let (period, ratio) = if pitched {
            let period = (self.rate / heard.frequency).clamp(2.0, self.longest as f64);
            let semitones = (12.0 * libm::log2(heard.frequency / 440.0)) as f32;
            let target = match params.target {
                Some(target) => target,
                None => self.nearest(semitones),
            };
            let wanted = (target - semitones) * params.amount.clamp(0.0, 1.0);
            let step = (period / self.rate) as f32;
            let keep = if params.speed > 0.0 { libm::expf(-step / params.speed) } else { 0.0 };
            self.correction = keep * self.correction + (1.0 - keep) * wanted;
            self.pitch = semitones;
            self.shift = self.correction + params.transpose;
            (period, libm::exp2(f64::from(self.shift) / 12.0))
        } else {
            self.target = None;
            self.shift = 0.0;
            ((self.rate * 0.005).min(self.longest as f64), 1.0)
        };
        if pitched {
            // The last analysis mark at or before the synthesis mark, a thousandth of a sample's
            // rounding let through, so that unmoved the two stay together.
            while self.analysis + period <= mark + 1e-3 {
                self.analysis += period;
            }
            if self.analysis > mark {
                self.analysis = mark;
            }
        } else {
            // Not pitched, the grains are the sound's own, at the mark.
            self.analysis = mark;
        }
        // Each sample within a period of the mark, weighed by the window about the mark itself,
        // read from as far from the analysis mark, between samples by a straight line.
        let gain = 1.0 / ratio;
        let first = libm::ceil(mark - period) as i64;
        let last = libm::floor(mark + period) as i64;
        for place in first.max(0)..=last {
            let t = place as f64 - mark;
            let w = ((0.5 + 0.5 * libm::cos(PI * t / period)) * gain) as f32;
            let source = self.analysis + t;
            if source < 0.0 {
                continue;
            }
            let (whole, part) = (libm::floor(source) as i64, (source - libm::floor(source)) as f32);
            let [x0, x1] = [self.input[(whole % size) as usize], self.input[((whole + 1) % size) as usize]];
            let slot = &mut self.out[(place % size) as usize];
            for side in 0..2 {
                slot[side] += (x0[side] + (x1[side] - x0[side]) * part) * w;
            }
        }
        self.synthesis = mark + period / ratio;
        if !pitched {
            // The analysis grid starts at the next mark when a pitch is next heard.
            self.analysis = self.synthesis;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn untouched() -> TuneParams {
        TuneParams { amount: 0.0, speed: 0.0, transpose: 0.0, target: None, clarity: 0.7 }
    }

    /// A vowel-like wave at a frequency for each sample.
    fn vowel(frequencies: impl Iterator<Item = f64>) -> Vec<f32> {
        let mut phase = 0.0f64;
        frequencies
            .map(|f| {
                phase = (phase + f / RATE).fract();
                [0.3, 0.5, 0.4, 0.2, 0.1]
                    .iter()
                    .enumerate()
                    .map(|(k, a)| a * libm::sin(2.0 * PI * phase * (k + 1) as f64))
                    .sum::<f64>() as f32
            })
            .collect()
    }

    /// The pitch of the last `seconds` of `sound`, by a tracker of its own.
    fn pitch_of(sound: &[f32]) -> f64 {
        let mut tracker = PitchTracker::new(RATE, 60.0, 1000.0);
        for &x in sound {
            tracker.push(x);
        }
        tracker.estimate().frequency
    }

    #[test]
    fn untouched_the_sound_comes_out_as_it_went_in_late() {
        let mut tune = Autotune::new(RATE, 70.0, 1000.0, 0, 0);
        let latency = Autotune::latency(RATE, 70.0);
        let sound = vowel(std::iter::repeat_n(233.0, 24_000));
        let out: Vec<f32> = sound.iter().map(|&x| tune.next([x, x], &untouched()).0[0]).collect();
        // Once the tracker has settled, within -40 dB of a peak of about 1.3: what is left is each
        // grain read a few hundredths of a sample off, as the estimates differ by hundredths of a
        // hertz from grain to grain.
        for t in latency + 4000..sound.len() {
            assert!((out[t] - sound[t - latency]).abs() < 0.015, "at {t}: {} for {}", out[t], sound[t - latency]);
        }
    }

    #[test]
    fn a_flat_note_is_moved_onto_the_scale_and_its_level_kept() {
        // A note 40 cents flat of the A at 220, in A minor: moved to 220.
        let flat = 220.0 * libm::exp2(-0.4 / 12.0);
        let mut tune = Autotune::new(RATE, 70.0, 1000.0, 9, 2);
        let params = TuneParams { amount: 1.0, ..untouched() };
        let sound = vowel(std::iter::repeat_n(flat, 48_000));
        let out: Vec<f32> = sound.iter().map(|&x| tune.next([x, x], &params).0[0]).collect();
        let got = pitch_of(&out[24_000..]);
        let cents = 1200.0 * libm::log2(got / 220.0);
        assert!(cents.abs() < 5.0, "{got} Hz, {cents} cents");
        let rms = |s: &[f32]| (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
        let (before, after) = (rms(&sound[24_000..]), rms(&out[24_000..]));
        assert!((20.0 * libm::log10f(after / before)).abs() < 1.0, "{before} {after}");
        // Transposed a fifth up as well.
        let mut tune = Autotune::new(RATE, 70.0, 1000.0, 9, 2);
        let params = TuneParams { transpose: 7.0, ..params };
        let out: Vec<f32> = sound.iter().map(|&x| tune.next([x, x], &params).0[0]).collect();
        let got = pitch_of(&out[24_000..]);
        assert!((1200.0 * libm::log2(got / (220.0 * libm::exp2(7.0 / 12.0)))).abs() < 5.0, "{got}");
    }

    #[test]
    fn a_target_given_is_followed() {
        let mut tune = Autotune::new(RATE, 70.0, 1000.0, 0, 0);
        // To the C above, 3 semitones up from the A at 220.
        let params = TuneParams { amount: 1.0, target: Some(-9.0), ..untouched() };
        let sound = vowel(std::iter::repeat_n(220.0, 48_000));
        let out: Vec<f32> = sound.iter().map(|&x| tune.next([x, x], &params).0[0]).collect();
        let got = pitch_of(&out[24_000..]);
        assert!((1200.0 * libm::log2(got / 261.63)).abs() < 5.0, "{got}");
    }
}

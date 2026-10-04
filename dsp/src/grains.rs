//! Grains: short stretches of a sound, each faded in and out by a window, overlapped.
//!
//! A [`Cloud`] holds the grains sounding, a fixed number at most, made once; each reads its
//! sound through a function the caller gives, so that the same cloud plays a prepared sample or a
//! buffer of live sound. [`Births`] says when a grain begins, at a density in grains a second,
//! from evenly to at random. [`Marks`] finds a recording's periods, where each begins, so that
//! grains of two periods each, one emitted for every period of a note, play the recording at the
//! note's pitch with its formants where they were: pitch-synchronous overlap and add, PSOLA.
//!
//! Finding marks allocates, and is done off the audio thread, as a sample is prepared.

use crate::fft::{Complex, ComplexFft, Direction};

/// The most grains a cloud holds at once unless it is made to hold more. A grain begun when it
/// is full is not played.
pub const MOST_GRAINS: usize = 64;

/// Points of the window's rise, between which it is read in a line: an error under a millionth.
const RISE_POINTS: usize = 1024;

/// The rise of a raised cosine from 0 to 1, (1 - cos(pi x)) / 2 for x from 0 to 1, tabled.
fn rise() -> &'static [f32] {
    static RISE: std::sync::OnceLock<Box<[f32]>> = std::sync::OnceLock::new();
    RISE.get_or_init(|| {
        (0..=RISE_POINTS + 1)
            .map(|at| {
                let x = (at as f64 / RISE_POINTS as f64).min(1.0);
                (0.5 * (1.0 - libm::cos(core::f64::consts::PI * x))) as f32
            })
            .collect()
    })
}

/// The window at `t`, from 0 at a grain's start to 1 at its end, of taper `taper`: Tukey's, whose
/// share `taper` of the grain is a raised cosine's rise and fall, half at each end, and the rest
/// flat; a taper of 1 is Hann's window, and of 0 a box. Nothing outside 0 to 1.
pub fn window(t: f64, taper: f64) -> f32 {
    if !(t > 0.0 && t < 1.0) {
        return 0.0;
    }
    let half = taper.clamp(0.0, 1.0) / 2.0;
    let edge = t.min(1.0 - t);
    if edge >= half {
        return 1.0;
    }
    let place = edge / half * RISE_POINTS as f64;
    let whole = place as usize;
    let share = (place - whole as f64) as f32;
    let rise = rise();
    rise[whole] + (rise[whole + 1] - rise[whole]) * share
}

/// The mean of the window's square over a grain: the flat share whole, and each taper's rise
/// three eighths of its length, the mean of a raised cosine squared; 1 - 5 taper / 8.
pub fn mean_square(taper: f64) -> f64 {
    1.0 - 0.625 * taper.clamp(0.0, 1.0)
}

/// The gain that keeps a cloud of grains taken from unrelated places at the level of the sound
/// they are read from: `overlap` grains sound at once on average, each of the window's mean
/// square, their powers adding, so the gain is 1 / sqrt(overlap times the mean square). Where
/// fewer than one sounds at once a grain plays at the sound's own level, never louder.
pub fn cloud_gain(overlap: f64, taper: f64) -> f64 {
    let power = overlap * mean_square(taper);
    if power > 1.0 { 1.0 / libm::sqrt(power) } else { 1.0 }
}

/// The most PSOLA's gain lifts a grain, at a note far below the recording: 12 dB.
const MOST_PULSE_GAIN: f64 = 4.0;

/// The gain of a grain `length` samples long emitted every `hop` samples, pitch-synchronously,
/// that keeps the recording's loudness whatever the note: sqrt(2 hop / length). A train of pulses
/// at a rate f has harmonics f |H(k f)|, so twice the rate is twice each harmonic's amplitude over
/// half as many harmonics, twice the power; the gain takes the power back. At the recording's own
/// pitch and formants, grains of two periods every period, it is 1, and the grains' Hann windows
/// add to 1, so the recording comes back as it was.
pub fn pulse_gain(hop: f64, length: f64) -> f64 {
    if !(length > 0.0 && hop > 0.0) {
        return 1.0;
    }
    libm::sqrt(2.0 * hop / length).min(MOST_PULSE_GAIN)
}

/// One grain.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grain {
    /// Where it reads, in frames of its sound.
    pub position: f64,
    /// Frames of its sound it moves on a sample; below 0 it plays backwards.
    pub step: f64,
    /// Samples it lasts, and samples it has played.
    pub length: f64,
    pub age: f64,
    /// Its window's taper, as [`window`] has it.
    pub taper: f64,
    /// Its gain into the left and the right.
    pub gains: [f32; 2],
}

/// The grains sounding, at most as many as it was made to hold: [`MOST_GRAINS`] by default.
#[derive(Clone, Debug)]
pub struct Cloud {
    grains: Box<[Grain]>,
    count: usize,
}

impl Default for Cloud {
    fn default() -> Self {
        Self::new(MOST_GRAINS)
    }
}

impl Cloud {
    /// One holding at most `most` grains, at least one. It allocates, so is made off the audio
    /// thread.
    pub fn new(most: usize) -> Self {
        Self {
            grains: vec![Grain::default(); most.max(1)].into_boxed_slice(),
            count: 0,
        }
    }

    /// The most grains it holds.
    pub fn most(&self) -> usize {
        self.grains.len()
    }

    /// How many grains sound.
    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Silence: every grain let go.
    pub fn clear(&mut self) {
        self.count = 0;
    }

    /// Adds `grain`, unless it is too short to sound or the cloud is full; whether it was added.
    pub fn add(&mut self, grain: Grain) -> bool {
        if self.count == self.grains.len() ||!(grain.length >= 1.0) || !grain.position.is_finite() {
            return false;
        }
        self.grains[self.count] = grain;
        self.count += 1;
        true
    }

    /// The next sample of every grain, summed: each read by `read` at its position and step, as
    /// the left and the right, windowed and given its gains; then each moved on, and those that
    /// have ended let go. The grains are summed in the order they are held, which is the same
    /// whatever the host's blocks.
    pub fn next(&mut self, mut read: impl FnMut(f64, f64) -> [f32; 2]) -> [f32; 2] {
        let mut sum = [0.0f32; 2];
        let mut at = 0;
        while at < self.count {
            let grain = &mut self.grains[at];
            // The window at the middle of the sample, so that a grain of n samples is n samples
            // of window, none of them at its ends' zeros.
            let w = window((grain.age + 0.5) / grain.length, grain.taper);
            let [left, right] = read(grain.position, grain.step);
            sum[0] += w * grain.gains[0] * left;
            sum[1] += w * grain.gains[1] * right;
            grain.position += grain.step;
            grain.age += 1.0;
            if grain.age >= grain.length {
                self.count -= 1;
                self.grains[at] = self.grains[self.count];
            } else {
                at += 1;
            }
        }
        sum
    }
}

/// When grains begin: at a density in grains a second, the time from one to the next as even as
/// the regularity says, from 0, at random as raindrops fall, to 1, evenly. A grain begins at the
/// first sample.
#[derive(Clone, Copy, Debug, Default)]
pub struct Births {
    /// Samples until the next.
    wait: f64,
}

impl Births {
    /// The next begins at the next sample.
    pub fn restart(&mut self) {
        self.wait = 0.0;
    }

    /// Whether a grain begins at this sample, `rate` samples a second. Where one does, the time
    /// to the next is drawn, from `uniform`, a number from 0 up to 1, by the density and the
    /// regularity as they are now: at random the times are exponential, -ln(1 - u) / density,
    /// as a Poisson process's are, of mean 1 / density, and they are moved in a line toward that
    /// mean as the regularity rises.
    pub fn tick(
        &mut self,
        density: f64,
        regularity: f64,
        rate: f64,
        uniform: impl FnOnce() -> f64,
    ) -> bool {
        if self.wait > 0.0 {
            self.wait -= 1.0;
            return false;
        }
        let density = if density.is_finite() { density.max(0.01) } else { 1.0 };
        let regularity = if regularity.is_nan() { 1.0 } else { regularity.clamp(0.0, 1.0) };
        let mean = 1.0 / density;
        let u = uniform().clamp(0.0, 0.999_999);
        let random = -libm::log(1.0 - u) * mean;
        let gap = (1.0 - regularity) * random + regularity * mean;
        // What is left of the wait, from 0 down to -1, carries, so that the times between are
        // not rounded to whole samples.
        self.wait += (gap * rate).max(1.0) - 1.0;
        true
    }
}

/// The left and right gains that pan a sound of two channels by `pan`, from -1, the left, to 1:
/// a balance of equal power, both 1 at the middle.
pub fn balance(pan: f64) -> [f32; 2] {
    let pan = if pan.is_nan() { 0.0 } else { pan.clamp(-1.0, 1.0) };
    let angle = (pan + 1.0) * core::f64::consts::FRAC_PI_4;
    let root2 = core::f64::consts::SQRT_2;
    [
        (libm::cos(angle) * root2).min(1.0) as f32,
        (libm::sin(angle) * root2).min(1.0) as f32,
    ]
}

// ── Marks ──

/// The lowest and highest pitches a recording's periods are looked for between, in hertz: a
/// bass voice's lowest to a soprano's whistle.
const LOWEST: f64 = 50.0;
const HIGHEST: f64 = 1500.0;
/// Seconds between the frames the pitch is measured in.
const HOP_SECONDS: f64 = 0.005;
/// Seconds between marks where the sound has no pitch.
const UNPITCHED_SECONDS: f64 = 0.005;
/// YIN's threshold: the first dip below it is the period.
const THRESHOLD: f64 = 0.15;
/// Failing one, the deepest dip is taken where it is below this, and otherwise there is no pitch.
const PITCHED_BELOW: f64 = 0.3;
/// A frame this much quieter than the loudest, in power, has no pitch: 60 dB.
const QUIET: f64 = 1e-6;
/// How far either way from a period on the next mark is looked for, as a share of the period.
const SEARCH: f64 = 0.2;

/// Where one period of a recording begins, or, where it has no pitch, a place a fixed time on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// In frames from the recording's start.
    pub at: f64,
    /// Its period, in frames; where it has no pitch, the time between marks.
    pub period: f64,
    pub pitched: bool,
}

/// A recording's marks, in order.
#[derive(Clone, Debug, Default)]
pub struct Marks {
    marks: Box<[Mark]>,
}

impl Marks {
    /// The marks of `samples`, recorded at `rate`, found in two passes.
    ///
    /// First the pitch, every 5 ms, by YIN (de Cheveigne and Kawahara): the difference of the
    /// sound with itself at each lag, d(tau) = e(0) + e(tau) - 2 r(tau), its energies by running
    /// sums and its correlation r by a Fourier transform; taken over the mean of the differences
    /// at shorter lags; the first dip below 0.15, or failing one the deepest below 0.3, and
    /// between lags by a parabola. A frame 60 dB under the loudest has no pitch, and one whose
    /// period is more than a fifth from both its neighbours', which agree, takes theirs.
    ///
    /// Then the marks, walking the recording: where a pitch begins, at its first period's
    /// highest sample; and on through it, each a period on from the one before, moved within a
    /// fifth of a period either way to where a period about it is most like a period about the
    /// one before, by their correlation, and between samples by a parabola. So every mark falls at
    /// the same place in its period, which is what lets grains about them overlap without
    /// cancelling. Where there is no pitch, a mark every 5 ms.
    pub fn find(samples: &[f32], rate: f64) -> Self {
        let periods = periods(samples, rate);
        let hop = (HOP_SECONDS * rate).round().max(1.0);
        let reach = (rate / LOWEST).ceil();
        // Each frame's period is of the frame's middle.
        let middle = reach;
        let period_at = |at: f64| -> Option<f64> {
            if periods.is_empty() {
                return None;
            }
            let frame = ((at - middle) / hop).round().clamp(0.0, (periods.len() - 1) as f64);
            periods[frame as usize]
        };
        let length = samples.len() as f64;
        let spacing = (UNPITCHED_SECONDS * rate).max(1.0);
        let mut marks = Vec::new();
        let mut at = 0.0f64;
        let mut before: Option<Mark> = None;
        while at < length {
            match period_at(at) {
                None => {
                    marks.push(Mark {
                        at,
                        period: spacing,
                        pitched: false,
                    });
                    before = None;
                    at += spacing;
                }
                Some(period) => {
                    let found = match before {
                        None => highest(samples, at, period),
                        Some(mark) => likest(samples, mark.at, at, period),
                    };
                    // Never behind the mark before, which a search could otherwise reach.
                    let found = match before {
                        Some(mark) => found.max(mark.at + 0.5 * period),
                        None => found,
                    };
                    let mark = Mark {
                        at: found,
                        period,
                        pitched: true,
                    };
                    marks.push(mark);
                    before = Some(mark);
                    at = found + period;
                }
            }
        }
        Self {
            marks: marks.into_boxed_slice(),
        }
    }

    pub fn len(&self) -> usize {
        self.marks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.marks.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&Mark> {
        self.marks.get(index)
    }

    /// Every mark, in order.
    pub fn all(&self) -> &[Mark] {
        &self.marks
    }

    /// The index of the mark nearest `at`, in frames.
    pub fn nearest(&self, at: f64) -> Option<usize> {
        if self.marks.is_empty() {
            return None;
        }
        let after = self.marks.partition_point(|mark| mark.at < at);
        if after == 0 {
            return Some(0);
        }
        if after == self.marks.len() {
            return Some(after - 1);
        }
        let (a, b) = (self.marks[after - 1].at, self.marks[after].at);
        Some(if at - a <= b - at { after - 1 } else { after })
    }
}

/// The period of each frame, `HOP_SECONDS` apart, or none where it has no pitch.
fn periods(samples: &[f32], rate: f64) -> Vec<Option<f64>> {
    let longest = (rate / LOWEST).ceil() as usize;
    let shortest = ((rate / HIGHEST).floor() as usize).max(2);
    let window = longest;
    let span = window + longest + 2;
    let hop = ((HOP_SECONDS * rate).round() as usize).max(1);
    if samples.len() < span || longest <= shortest + 2 {
        return Vec::new();
    }
    let size = span.next_power_of_two();
    let bits = size.trailing_zeros();
    let forward = ComplexFft::new(bits, Direction::Forward);
    let inverse = ComplexFft::new(bits, Direction::Inverse);
    // Running sums of the squares, for each lag's energy.
    let mut squares = Vec::with_capacity(samples.len() + 1);
    squares.push(0.0f64);
    for &x in samples {
        let last = *squares.last().unwrap();
        squares.push(last + f64::from(x) * f64::from(x));
    }
    let energy = |from: usize, count: usize| squares[from + count] - squares[from];
    let frames = (samples.len() - span) / hop + 1;
    let loudest = (0..frames)
        .map(|frame| energy(frame * hop, window))
        .fold(0.0f64, f64::max);
    let mut a = vec![Complex::ZERO; size];
    let mut b = vec![Complex::ZERO; size];
    let mut normalized = vec![1.0f64; longest + 2];
    let mut found = Vec::with_capacity(frames);
    for frame in 0..frames {
        let start = frame * hop;
        let e0 = energy(start, window);
        if !(e0 > loudest * QUIET) {
            found.push(None);
            continue;
        }
        for (n, slot) in a.iter_mut().enumerate() {
            *slot = if n < window {
                Complex::new(samples[start + n], 0.0)
            } else {
                Complex::ZERO
            };
        }
        for (n, slot) in b.iter_mut().enumerate() {
            *slot = if n < span {
                Complex::new(samples[start + n], 0.0)
            } else {
                Complex::ZERO
            };
        }
        forward.run(&mut a);
        forward.run(&mut b);
        // The correlation, sum over n of a(n) b(n + tau): the inverse of conj(A) B.
        for (x, y) in a.iter_mut().zip(b.iter()) {
            *x = x.conj() * *y;
        }
        inverse.run(&mut a);
        let scale = 1.0 / size as f64;
        let mut running = 0.0;
        for lag in 1..=longest + 1 {
            let r = f64::from(a[lag].re) * scale;
            let d = (e0 + energy(start + lag, window) - 2.0 * r).max(0.0);
            running += d;
            normalized[lag] = if running > 0.0 { d * lag as f64 / running } else { 1.0 };
        }
        let dips = |lag: usize| {
            normalized[lag] <= normalized[lag - 1] && normalized[lag] <= normalized[lag + 1]
        };
        let first = (shortest..=longest)
            .find(|&lag| normalized[lag] < THRESHOLD)
            .map(|mut lag| {
                // On down to the bottom of the dip it fell into.
                while lag < longest && normalized[lag + 1] < normalized[lag] {
                    lag += 1;
                }
                lag
            });
        let lag = first.or_else(|| {
            (shortest..=longest)
                .filter(|&lag| dips(lag))
                .min_by(|&x, &y| normalized[x].total_cmp(&normalized[y]))
                .filter(|&lag| normalized[lag] < PITCHED_BELOW)
        });
        found.push(lag.map(|lag| lag as f64 + parabola(&normalized, lag)));
    }
    // A period that leaps from both its neighbours, which agree, is an octave's mistake.
    let mut mended = found.clone();
    for frame in 1..found.len().saturating_sub(1) {
        if let (Some(p), Some(before), Some(after)) =
            (found[frame], found[frame - 1], found[frame + 1])
        {
            let near = |x: f64, y: f64, share: f64| (x - y).abs() <= share * y;
            if near(before, after, 0.05) && !near(p, before, 0.2) && !near(p, after, 0.2) {
                mended[frame] = Some((before + after) / 2.0);
            }
        }
    }
    mended
}

/// Where between `at - 1` and `at + 1` the parabola through `values` there is lowest or highest,
/// as an offset from `at`, from -0.5 to 0.5.
fn parabola(values: &[f64], at: usize) -> f64 {
    if at == 0 || at + 1 >= values.len() {
        return 0.0;
    }
    let (before, here, after) = (values[at - 1], values[at], values[at + 1]);
    let bend = before - 2.0 * here + after;
    if bend.abs() > 1e-12 {
        (0.5 * (before - after) / bend).clamp(-0.5, 0.5)
    } else {
        0.0
    }
}

/// The sample at `at`, nothing outside the recording.
fn sample(samples: &[f32], at: isize) -> f64 {
    if at < 0 {
        0.0
    } else {
        samples.get(at as usize).map_or(0.0, |&x| f64::from(x))
    }
}

/// The highest sample from `from` to a period on.
fn highest(samples: &[f32], from: f64, period: f64) -> f64 {
    let start = from.floor() as isize;
    let end = (from + period).ceil() as isize;
    (start..end)
        .max_by(|&x, &y| sample(samples, x).total_cmp(&sample(samples, y)))
        .unwrap_or(start) as f64
}

/// Where within a fifth of `period` of `guess` a period about it is most like a period about
/// `before`, by their correlation over the second's energy, and between samples by a parabola.
fn likest(samples: &[f32], before: f64, guess: f64, period: f64) -> f64 {
    let half = (period / 2.0).round() as isize;
    let reach = (SEARCH * period).ceil() as isize;
    // The windows are compared at whole samples; what the mark before was off a whole sample is
    // added back at the end, as the one found is as far off the place it was compared at.
    let fraction = before - before.round();
    let before = before.round() as isize;
    let centre = guess.round() as isize;
    let scores: Vec<f64> = (-reach..=reach)
        .map(|offset| {
            let there = centre + offset;
            let (mut both, mut energy) = (0.0f64, 0.0f64);
            for n in -half..half {
                let y = sample(samples, there + n);
                both += sample(samples, before + n) * y;
                energy += y * y;
            }
            if energy > 0.0 { both / libm::sqrt(energy) } else { 0.0 }
        })
        .collect();
    let best = (0..scores.len())
        .max_by(|&x, &y| scores[x].total_cmp(&scores[y]))
        .unwrap_or(reach as usize);
    // A parabola through a peak is a parabola through the dip of its negative.
    let negated: Vec<f64> = scores.iter().map(|s| -s).collect();
    (centre - reach + best as isize) as f64 + parabola(&negated, best) + fraction
}

/// The fewest and most periods of the recording a pulse's grain may be.
pub const FEWEST_PERIODS: f64 = 0.1;
pub const MOST_PERIODS: f64 = 64.0;

/// The grain PSOLA plays for a pulse: from the mark nearest `at`, in frames of the recording,
/// where the recording has a pitch, `periods` of its periods about the mark, read at `step`
/// frames a sample, so that its formants are where they were with a step of the recording's rate
/// over the engine's, and move with the step; where it has none, a stretch about `at`, moved by
/// `jitter` times the marks' spacing, from -1 to 1, so that a pulse does not repeat it and buzz,
/// twice `hop` samples long so that its grains overlap by half, as noise is overlapped and added.
/// `hop` is the samples between pulses, the note's period. The grain's gain is [`pulse_gain`], its
/// window Hann's, and it is not yet panned.
///
/// Two periods is PSOLA's own, and keeps the formants as recorded. A grain is one hump of the
/// recording's spectrum in frequency, as wide as the reciprocal of its length, and the pulses
/// sample it at the note's harmonics: longer grains narrow each hump about the recording's own
/// harmonics, so the note's harmonics that fall near one of them sound and the rest fall away;
/// shorter ones widen it until the formants blur into a pulse's even spread.
pub fn pulse(
    marks: &Marks,
    at: f64,
    step: f64,
    hop: f64,
    periods: f64,
    jitter: f64,
) -> Option<Grain> {
    let mark = *marks.get(marks.nearest(at)?)?;
    let step = if step.is_finite() && step > 0.0 { step } else { return None };
    let hop = hop.max(1.0);
    let periods = if periods.is_finite() { periods.clamp(FEWEST_PERIODS, MOST_PERIODS) } else { 2.0 };
    let (centre, length) = if mark.pitched {
        (mark.at, periods * mark.period / step)
    } else {
        (at + jitter.clamp(-1.0, 1.0) * mark.period, 2.0 * hop)
    };
    let gain = if mark.pitched { pulse_gain(hop, length) } else { 1.0 } as f32;
    Some(Grain {
        position: centre - 0.5 * length * step,
        step,
        length,
        age: 0.0,
        taper: 1.0,
        gains: [gain; 2],
    })
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;

    const RATE: f64 = 48_000.0;

    /// A buzz at `hertz`: harmonics 1 to 8 falling as 1 / k, each a sine, so its periods are
    /// sharp-edged and alike.
    fn buzz(hertz: f64, seconds: f64) -> Vec<f32> {
        (0..(seconds * RATE) as usize)
            .map(|n| {
                let t = n as f64 / RATE;
                (1..=8)
                    .map(|k| libm::sin(TAU * hertz * k as f64 * t) / k as f64)
                    .sum::<f64>() as f32
                    * 0.3
            })
            .collect()
    }

    #[test]
    fn the_window_is_hann_at_a_taper_of_1_and_a_box_at_0() {
        for t in [0.1, 0.25, 0.5, 0.8] {
            let hann = 0.5 * (1.0 - libm::cos(TAU * t));
            assert!((f64::from(window(t, 1.0)) - hann).abs() < 1e-5, "{t}");
            assert_eq!(window(t, 0.0), 1.0);
        }
        assert_eq!(window(0.0, 1.0), 0.0);
        assert_eq!(window(1.0, 0.5), 0.0);
        // Tukey's at a half: flat from a quarter to three quarters.
        assert_eq!(window(0.3, 0.5), 1.0);
        assert!((window(0.125, 0.5) - 0.5).abs() < 1e-5);
    }

    #[test]
    fn the_mean_square_is_the_window_s() {
        for taper in [0.0, 0.3, 1.0] {
            let n = 100_000;
            let measured: f64 = (0..n)
                .map(|k| f64::from(window((k as f64 + 0.5) / n as f64, taper)).powi(2))
                .sum::<f64>()
                / n as f64;
            assert!((measured - mean_square(taper)).abs() < 1e-4, "{taper}: {measured}");
        }
    }

    #[test]
    fn grains_of_hann_overlapping_by_half_give_back_a_steady_sound() {
        let mut cloud = Cloud::default();
        let length = 400.0;
        let mut out = Vec::new();
        for n in 0..4000 {
            if n % 200 == 0 {
                assert!(cloud.add(Grain {
                    position: 0.0,
                    step: 1.0,
                    length,
                    age: 0.0,
                    taper: 1.0,
                    gains: [1.0; 2],
                }));
            }
            out.push(cloud.next(|_, _| [1.0, 1.0])[0]);
        }
        for &x in &out[400..] {
            assert!((x - 1.0).abs() < 1e-4, "{x}");
        }
        assert!(cloud.len() <= 2);
    }

    #[test]
    fn a_full_cloud_takes_no_more() {
        let mut cloud = Cloud::default();
        let grain = Grain {
            length: 10.0,
            step: 1.0,
            taper: 1.0,
            gains: [1.0; 2],
            ..Grain::default()
        };
        for _ in 0..MOST_GRAINS {
            assert!(cloud.add(grain));
        }
        assert!(!cloud.add(grain));
        for _ in 0..10 {
            cloud.next(|_, _| [0.0; 2]);
        }
        assert!(cloud.is_empty());
        // One made to hold more takes as many.
        let mut cloud = Cloud::new(256);
        assert_eq!(cloud.most(), 256);
        for _ in 0..256 {
            assert!(cloud.add(grain));
        }
        assert!(!cloud.add(grain));
    }

    #[test]
    fn births_come_at_the_density_evenly_or_at_random() {
        let count = |regularity: f64, seed: &mut u64| {
            let mut births = Births::default();
            let mut times = Vec::new();
            for n in 0..(10.0 * RATE) as usize {
                if births.tick(20.0, regularity, RATE, || {
                    *seed ^= *seed << 13;
                    *seed ^= *seed >> 7;
                    *seed ^= *seed << 17;
                    (*seed >> 11) as f64 / (1u64 << 53) as f64
                }) {
                    times.push(n);
                }
            }
            times
        };
        let mut seed = 0x1234_5678_9abc_def1u64;
        let even = count(1.0, &mut seed);
        assert_eq!(even.len(), 200);
        assert!(even.windows(2).all(|w| w[1] - w[0] == 2400));
        let random = count(0.0, &mut seed);
        // A Poisson count of mean 200 has a deviation of about 14.
        assert!((150..250).contains(&random.len()), "{}", random.len());
        let gaps: Vec<usize> = random.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(gaps.iter().any(|&g| g < 600) && gaps.iter().any(|&g| g > 6000));
    }

    #[test]
    fn a_buzz_is_marked_a_period_apart_at_one_place_in_each() {
        for hertz in [98.0, 220.0, 440.0] {
            let sound = buzz(hertz, 0.5);
            let marks = Marks::find(&sound, RATE);
            let period = RATE / hertz;
            let pitched: Vec<&Mark> = marks.all().iter().filter(|m| m.pitched).collect();
            assert!(pitched.len() as f64 > 0.4 * RATE / period, "{hertz}: {}", pitched.len());
            for pair in pitched.windows(2) {
                let apart = pair[1].at - pair[0].at;
                assert!((apart - period).abs() < 0.05 * period, "{hertz}: {apart} against {period}");
                assert!((pair[0].period - period).abs() < 0.01 * period, "{hertz}: {}", pair[0].period);
            }
            // At the same place in the period: each mark's phase within a 200th of a cycle of
            // the one before's, which is what grains overlapping need, and within a 20th of the
            // first's, as each is found from the one before and the small errors add.
            let phase = |at: f64| (at / period).fract();
            let off = |a: f64, b: f64| ((phase(a) - phase(b) + 0.5).rem_euclid(1.0) - 0.5).abs();
            for pair in pitched.windows(2) {
                assert!(off(pair[1].at, pair[0].at) < 0.005, "{hertz}: {}", off(pair[1].at, pair[0].at));
                assert!(off(pair[1].at, pitched[0].at) < 0.05, "{hertz}: drifted");
            }
        }
    }

    #[test]
    fn noise_and_silence_have_no_pitch() {
        let mut seed = 99u64;
        let noise: Vec<f32> = (0..24_000)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                (seed >> 11) as f32 / (1u64 << 53) as f32 - 0.5
            })
            .collect();
        let marks = Marks::find(&noise, RATE);
        let pitched = marks.all().iter().filter(|m| m.pitched).count();
        assert!(pitched * 10 < marks.len(), "{pitched} of {}", marks.len());
        let silence = vec![0.0f32; 24_000];
        assert!(Marks::find(&silence, RATE).all().iter().all(|m| !m.pitched));
    }

    #[test]
    fn the_nearest_mark_is_found() {
        let marks = Marks {
            marks: [0.0, 100.0, 200.0]
                .map(|at| Mark { at, period: 100.0, pitched: true })
                .into(),
        };
        assert_eq!(marks.nearest(-5.0), Some(0));
        assert_eq!(marks.nearest(49.0), Some(0));
        assert_eq!(marks.nearest(51.0), Some(1));
        assert_eq!(marks.nearest(500.0), Some(2));
    }

    /// The buzz played by PSOLA at `hertz` with formants held, as the oscillator plays it.
    fn psola(sound: &[f32], marks: &Marks, hertz: f64, seconds: f64) -> Vec<f32> {
        let mut cloud = Cloud::default();
        let hop = RATE / hertz;
        let mut phase = 1.0;
        let mut out = Vec::new();
        for n in 0..(seconds * RATE) as usize {
            phase += 1.0 / hop;
            if phase >= 1.0 {
                phase -= 1.0;
                let at = 0.1 * RATE + n as f64;
                if let Some(grain) = pulse(marks, at, 1.0, hop, 2.0, 0.0) {
                    cloud.add(grain);
                }
            }
            out.push(cloud.next(|position, _| {
                let x = sample(sound, position.round() as isize) as f32;
                [x, x]
            })[0]);
        }
        out
    }

    /// The amplitude of `hertz` in `sound`, by a single bin of a Hann-windowed transform.
    fn amplitude(sound: &[f32], hertz: f64) -> f64 {
        let n = sound.len();
        let (mut re, mut im, mut sum) = (0.0, 0.0, 0.0);
        for (k, &x) in sound.iter().enumerate() {
            let w = 0.5 * (1.0 - libm::cos(TAU * k as f64 / n as f64));
            let angle = TAU * hertz * k as f64 / RATE;
            re += w * f64::from(x) * libm::cos(angle);
            im += w * f64::from(x) * libm::sin(angle);
            sum += w;
        }
        2.0 * libm::sqrt(re * re + im * im) / sum
    }

    #[test]
    fn psola_moves_the_pitch_and_keeps_the_loudness() {
        let sound = buzz(110.0, 1.0);
        let marks = Marks::find(&sound, RATE);
        let original = &sound[(0.1 * RATE) as usize..(0.6 * RATE) as usize];
        let rms = |s: &[f32]| libm::sqrt(s.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / s.len() as f64);
        // At its own pitch it is the buzz again, within half a decibel.
        let same = psola(&sound, &marks, 110.0, 0.5);
        let db = 20.0 * libm::log10(rms(&same[2000..]) / rms(original));
        assert!(db.abs() < 0.5, "{db} dB");
        // A fifth up: the new fundamental is there, the old one is not, and the loudness holds
        // within 1.5 dB.
        let up = psola(&sound, &marks, 165.0, 0.5);
        let tail = &up[2000..];
        assert!(amplitude(tail, 165.0) > 10.0 * amplitude(tail, 110.0));
        let db = 20.0 * libm::log10(rms(tail) / rms(original));
        assert!(db.abs() < 1.5, "{db} dB");
    }

    #[test]
    fn psola_keeps_the_formants() {
        // A sound whose third harmonic, 330 Hz, is far the loudest: a formant there. Played an
        // octave and a fifth down by PSOLA its loudest harmonic stays near 330 Hz, where played
        // slower it would move to 110.
        let hertz = 110.0;
        let sound: Vec<f32> = (0..48_000)
            .map(|n| {
                let t = n as f64 / RATE;
                (0.1 * libm::sin(TAU * hertz * t)
                    + 0.6 * libm::sin(TAU * 3.0 * hertz * t)
                    + 0.1 * libm::sin(TAU * 5.0 * hertz * t)) as f32
            })
            .collect();
        let marks = Marks::find(&sound, RATE);
        let low = 110.0 * 2.0 / 3.0;
        let played = psola(&sound, &marks, low, 0.5);
        let tail = &played[4000..];
        let loudest = (1..=8)
            .max_by(|&a, &b| amplitude(tail, low * a as f64).total_cmp(&amplitude(tail, low * b as f64)))
            .unwrap();
        let at = low * loudest as f64;
        assert!((250.0..=420.0).contains(&at), "loudest at {at} Hz, harmonic {loudest}");
    }

    #[test]
    fn the_gains_are_as_reasoned() {
        assert!((pulse_gain(100.0, 200.0) - 1.0).abs() < 1e-12);
        assert!((pulse_gain(50.0, 200.0) - libm::sqrt(0.5)).abs() < 1e-12);
        assert_eq!(pulse_gain(10_000.0, 200.0), MOST_PULSE_GAIN);
        assert_eq!(cloud_gain(0.5, 1.0), 1.0);
        assert!((cloud_gain(8.0, 1.0) - 1.0 / libm::sqrt(3.0)).abs() < 1e-12);
        assert_eq!(balance(0.0), [1.0, 1.0]);
        let [l, r] = balance(-1.0);
        assert!((l - 1.0).abs() < 1e-6 && r.abs() < 1e-6);
    }
}

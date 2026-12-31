//! A sample, prepared for playing at any pitch.
//!
//! Preparing it, which allocates and is done off the audio thread, makes octave copies of it,
//! each filtered and halved from the one above: twice the sample's memory in all. Where it starts,
//! ends, and loops, and a loop's crossfade, are worked out as it plays, so that they may move. Reading it at a speed of s frames
//! of the sample a sample takes the copy j that brings the speed to between 1 and 2, s / 2^j,
//! and reads it through a windowed sinc whose cutoff is that speed's Nyquist, so that nothing
//! folds back and the brightness moves smoothly as the speed does, across the copies too. A
//! slower speed than 1 reads the sample itself, with the sinc at its own Nyquist.

/// Zero crossings on each side of the sinc at its full width.
const CROSSINGS: usize = 16;
/// Kaiser's beta: about 80 dB down outside the band.
const BETA: f64 = 8.0;
/// The table's points to each unit of the sinc's argument, between which it is read in a line.
const RESOLUTION: usize = 256;
/// The cutoff as a share of the Nyquist, which leaves the sinc's transition below it: with 16
/// crossings the band is flat to about 0.37 of the rate and gone by 0.53.
const GUARD: f64 = 0.9;
/// Frames of silence, or of the loop, kept on each side of every copy for the sinc to reach.
const PAD: usize = 2 * CROSSINGS * 2 + 4;
/// The most octave copies below the sample: ten octaves above the sample are read clean.
const MOST_COPIES: usize = 10;
/// The sinc's cutoffs are kept in tables, one for each of so many steps in the octave of speed
/// from 1 to 2, the cutoff rounded down to its step so that nothing folds back: a sixteenth of an
/// octave is a step of 4 percent in the band kept, too small to hear move.
const STEPS: usize = 16;
/// Phases of each table, between two of which the sinc is read in a line.
const PHASES: usize = 128;
/// Taps of the widest table, at the lowest cutoff, GUARD / 2: twice 16 / 0.45, rounded up.
const MOST_TAPS: usize = 72;

/// The windowed sinc at one cutoff, for every phase: `taps` taps a phase, from `reach - 1`
/// frames before the one read to `reach` after, each phase's taps summing to 1.
struct Table {
    reach: usize,
    taps: usize,
    values: Box<[f32]>,
}

/// The tables, one for each step of cutoff, made once and shared by every sample.
fn tables() -> &'static [Table] {
    static TABLES: std::sync::OnceLock<Box<[Table]>> = std::sync::OnceLock::new();
    TABLES.get_or_init(|| {
        let kernel = Kernel::new();
        (0..=STEPS)
            .map(|step| {
                let cutoff = GUARD / libm::exp2(step as f64 / STEPS as f64);
                let reach = libm::ceil(CROSSINGS as f64 / cutoff) as usize;
                // Padded with nothing to a multiple of eight, for reading eight at a time.
                let taps = (2 * reach).next_multiple_of(8);
                let mut values = Vec::with_capacity((PHASES + 1) * taps);
                for phase in 0..=PHASES {
                    let part = phase as f64 / PHASES as f64;
                    let row: Vec<f32> = (0..taps)
                        .map(|tap| {
                            if tap >= 2 * reach {
                                return 0.0;
                            }
                            let offset = tap as f64 - reach as f64 + 1.0;
                            kernel.at((offset - part) * cutoff)
                        })
                        .collect();
                    let sum: f32 = row.iter().sum();
                    values.extend(row.iter().map(|value| value / sum));
                }
                Table { reach, taps, values: values.into_boxed_slice() }
            })
            .collect()
    })
}

/// The sinc, windowed, sampled finely from 0 to its last crossing: sinc(x) w(x / CROSSINGS).
#[derive(Debug)]
struct Kernel {
    table: Box<[f32]>,
}

impl Kernel {
    fn new() -> Self {
        let points = CROSSINGS * RESOLUTION + 2;
        let i0_beta = bessel_i0(BETA);
        let table = (0..points)
            .map(|at| {
                let x = at as f64 / RESOLUTION as f64;
                if x >= CROSSINGS as f64 {
                    return 0.0;
                }
                let sinc =
                    if at == 0 { 1.0 } else { libm::sin(core::f64::consts::PI * x) / (core::f64::consts::PI * x) };
                let r = x / CROSSINGS as f64;
                let window = bessel_i0(BETA * libm::sqrt(1.0 - r * r)) / i0_beta;
                (sinc * window) as f32
            })
            .collect();
        Self { table }
    }

    /// The windowed sinc at `x`, which is even.
    fn at(&self, x: f64) -> f32 {
        let place = x.abs() * RESOLUTION as f64;
        let whole = place as usize;
        if whole + 1 >= self.table.len() {
            return 0.0;
        }
        let part = (place - whole as f64) as f32;
        self.table[whole] + (self.table[whole + 1] - self.table[whole]) * part
    }
}

/// The modified Bessel function of the first kind and order 0, by its series.
fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let quarter = x * x / 4.0;
    for k in 1..64 {
        term *= quarter / (k * k) as f64;
        sum += term;
        if term < sum * 1e-17 {
            break;
        }
    }
    sum
}

/// A loop, in frames of the sample, held within it (see [`Loop::held`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loop {
    /// Where the loop goes back to.
    pub start: f64,
    /// Where it goes back from.
    pub end: f64,
    /// Frames before its end over which it fades into what comes before its start.
    pub crossfade: f64,
}

impl Loop {
    /// The loop between `start` and `end`, fading over `crossfade`, all in frames, held within a
    /// sample of `frames` frames: its end from one frame to the last, its start at least a frame
    /// before its end, and its crossfade within the frames there are before its start and within
    /// its length. Nothing not a number is taken as 0.
    pub fn held(start: f64, end: f64, crossfade: f64, frames: f64) -> Self {
        let number = |x: f64| if x.is_nan() { 0.0 } else { x };
        let end = number(end).min(frames).max(1.0);
        let start = number(start).min(end - 1.0).max(0.0);
        let crossfade = number(crossfade).min(start).min(end - start).max(0.0);
        Self { start, end, crossfade }
    }

    /// Its length, in frames.
    pub fn length(&self) -> f64 {
        self.end - self.start
    }
}

/// One copy: a channel or two, padded on each side.
#[derive(Debug)]
struct Copy {
    channels: Box<[Box<[f32]>]>,
}

impl Copy {
    /// The frame `at` of `channel`, silence beyond the padding.
    fn frame(&self, channel: usize, at: isize) -> f32 {
        let place = at + PAD as isize;
        let samples = &self.channels[channel];
        if place < 0 || place as usize >= samples.len() { 0.0 } else { samples[place as usize] }
    }
}

/// A sample prepared for playing.
pub struct Prepared {
    /// The sample itself and its octave copies, the sample first.
    copies: Box<[Copy]>,
    frames: f64,
    rate: f64,
}

impl core::fmt::Debug for Prepared {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Prepared")
            .field("frames", &self.frames)
            .field("rate", &self.rate)
            .field("copies", &self.copies.len())
            .finish()
    }
}

impl Prepared {
    /// Prepares `channels`, one or two of the same length, recorded at `rate`, whole: where it
    /// starts, ends, and loops is the player's to say as it plays, and may move.
    pub fn new(channels: &[&[f32]], rate: f64) -> Self {
        let frames = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        let first: Box<[Box<[f32]>]> = channels
            .iter()
            .take(2)
            .map(|channel| {
                let mut samples = vec![0.0; PAD + frames + PAD];
                samples[PAD..PAD + frames].copy_from_slice(&channel[..frames]);
                samples.into_boxed_slice()
            })
            .collect();
        let mut copies = vec![Copy { channels: first }];
        let kernel = Kernel::new();
        let mut length = frames;
        while copies.len() <= MOST_COPIES && length > 2 * PAD {
            let above = copies.last().unwrap();
            length = length.div_ceil(2);
            copies.push(halved(above, length, &kernel));
        }
        Self { copies: copies.into_boxed_slice(), frames: frames as f64, rate }
    }

    /// The rate the sample was recorded at.
    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// Frames in the sample.
    pub fn frames(&self) -> f64 {
        self.frames
    }

    /// The octave copies, the sample among them.
    pub fn copies(&self) -> usize {
        self.copies.len()
    }

    /// Bytes held.
    pub fn memory(&self) -> usize {
        self.copies
            .iter()
            .flat_map(|copy| copy.channels.iter())
            .map(|channel| channel.len() * size_of::<f32>())
            .sum::<usize>()
    }

    /// The frame at `position`, in frames from the sample's start, read at `speed` frames a
    /// sample: left and right, the same where the sample has one channel.
    pub fn read(&self, position: f64, speed: f64) -> [f32; 2] {
        let speed = speed.abs();
        // The copy that brings the speed to between 1 and 2, or the sample itself below 1, and
        // the step of cutoff for the speed within it, rounded up.
        let (which, step) = if speed <= 1.0 || !speed.is_finite() {
            (0, 0)
        } else {
            let octaves = libm::log2(speed);
            let whole = (libm::ceil(octaves) - 1.0).max(0.0);
            let which = (whole as usize).min(self.copies.len() - 1);
            let within = octaves - which as f64;
            let step = libm::ceil(within * STEPS as f64).clamp(0.0, STEPS as f64) as usize;
            (which, step)
        };
        let copy = &self.copies[which];
        let table = &tables()[step];
        let at = position / (1u64 << which) as f64;
        if !(at >= 0.0) {
            return [0.0; 2];
        }
        let base = libm::floor(at);
        let place = (at - base) * PHASES as f64;
        let phase = (place as usize).min(PHASES - 1);
        let share = (place - phase as f64) as f32;
        // The sinc for this phase, between the table's two nearest in a line.
        let taps = table.taps;
        let (before, after) =
            (&table.values[phase * taps..(phase + 1) * taps], &table.values[(phase + 1) * taps..(phase + 2) * taps]);
        let mut kernel = [0.0f32; MOST_TAPS];
        for ((k, &b), &a) in kernel.iter_mut().zip(before).zip(after) {
            *k = b + (a - b) * share;
        }
        let kernel = &kernel[..taps];
        let first = PAD + base as usize + 1 - table.reach;
        // Summed in eight lanes, then the lanes in order: the same order on every machine, and
        // one the compiler can do eight at a time. Every table's taps are a multiple of eight.
        let dot = |channel: &[f32]| -> Option<f32> {
            let frames = channel.get(first..first + taps)?;
            let mut lanes = [0.0f32; 8];
            for (f, k) in frames.chunks_exact(8).zip(kernel.chunks_exact(8)) {
                for lane in 0..8 {
                    lanes[lane] += f[lane] * k[lane];
                }
            }
            Some(lanes.iter().sum())
        };
        let left = dot(&copy.channels[0]).unwrap_or(0.0);
        let right = match copy.channels.get(1) {
            Some(channel) => dot(channel).unwrap_or(0.0),
            None => left,
        };
        [left, right]
    }

    /// The frame at `position` as [`Prepared::read`] has it, but within the last `crossfade`
    /// frames of `looped`, faded into the same place a loop's length back, before the loop's
    /// start, so that at the loop's end the sound goes on as it did into the loop's start. The
    /// gains are [`crossfade_gains`] for the two stretches' likeness `r`
    /// ([`Prepared::likeness`]). The fade is worked out as it plays, and not kept in the
    /// sample, so that the loop may move; it costs a second read within the fade.
    pub fn read_looped(&self, position: f64, speed: f64, looped: &Loop, r: f64) -> [f32; 2] {
        let fading_from = looped.end - looped.crossfade;
        if looped.crossfade > 0.0 && position >= fading_from && position < looped.end {
            let t = (position - fading_from) / looped.crossfade;
            let (a, b) = crossfade_gains(t, r);
            let [left, right] = self.read(position, speed);
            let [bl, br] = self.read(position - looped.length(), speed);
            let (a, b) = (a as f32, b as f32);
            [a * left + b * bl, a * right + b * br]
        } else {
            self.read(position, speed)
        }
    }

    /// The frame at `position` read in a line between the two frames about it, of the sample
    /// itself at any speed, as simpler samplers read: what folds back and what is left above the
    /// sample's band are heard, as they are there. Within `looped`, the frame after its end is
    /// the one at its start.
    pub fn read_line(&self, position: f64, looped: Option<&Loop>) -> [f32; 2] {
        self.read_near(position, looped, false)
    }

    /// The frame at `position` read through a cubic between the four frames about it
    /// (Catmull-Rom's), of the sample itself at any speed, as [`Prepared::read_line`] but with
    /// less left above the sample's band.
    pub fn read_cubic(&self, position: f64, looped: Option<&Loop>) -> [f32; 2] {
        self.read_near(position, looped, true)
    }

    fn read_near(&self, position: f64, looped: Option<&Loop>, cubic: bool) -> [f32; 2] {
        if !(position >= 0.0) {
            return [0.0; 2];
        }
        let base = libm::floor(position);
        let t = (position - base) as f32;
        let first = base as isize;
        // A frame past the loop's end is the one as far past its start.
        let place = |k: isize| -> isize {
            match looped {
                Some(looped) if k as f64 >= looped.end && looped.length() >= 1.0 => {
                    libm::floor(looped.start + (k as f64 - looped.start) % looped.length()) as isize
                }
                _ => k,
            }
        };
        let copy = &self.copies[0];
        let at = |channel: usize| {
            let x0 = copy.frame(channel, first);
            let x1 = copy.frame(channel, place(first + 1));
            if !cubic {
                return x0 + (x1 - x0) * t;
            }
            let xm = copy.frame(channel, first - 1);
            let x2 = copy.frame(channel, place(first + 2));
            let c1 = 0.5 * (x1 - xm);
            let c2 = xm - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
            let c3 = 0.5 * (x2 - xm) + 1.5 * (x0 - x1);
            ((c3 * t + c2) * t + c1) * t + x0
        };
        let left = at(0);
        let right = if copy.channels.len() > 1 { at(1) } else { left };
        [left, right]
    }

    /// Moves `position` on by `speed` frames: round to the loop's start where it passes the
    /// loop's end, and otherwise on towards `end`. Whether it has reached `end` with no loop.
    pub fn advance(&self, position: &mut f64, speed: f64, end: f64, looped: Option<&Loop>) -> bool {
        *position += speed.abs();
        match looped {
            Some(looped) => {
                if *position >= looped.end {
                    *position = looped.start + (*position - looped.start) % looped.length();
                }
                false
            }
            None => *position >= end,
        }
    }

    /// Seconds from `position` to `end` at `speed` frames a sample and `sample_rate`.
    pub fn remaining(&self, position: f64, speed: f64, end: f64, sample_rate: f64) -> f64 {
        let speed = speed.abs().max(f64::MIN_POSITIVE);
        ((end - position).max(0.0) / speed) / sample_rate
    }

    /// How alike the two stretches of a loop's crossfade are: its last `crossfade` frames and
    /// the frames before its start, their correlation over every channel, or 1 where either is
    /// silent. A fade of [`LIKENESS_FRAMES`] frames or fewer is measured frame by frame; a longer
    /// one at that many places through it, spread by the golden ratio, so that it costs little
    /// however long the fade and no spacing falls in step with a period of the sound.
    pub fn likeness(&self, looped: &Loop) -> f64 {
        if looped.crossfade <= 0.0 {
            return 1.0;
        }
        let copy = &self.copies[0];
        let whole = looped.crossfade <= LIKENESS_FRAMES as f64;
        let count = if whole { (libm::ceil(looped.crossfade) as usize).max(1) } else { LIKENESS_FRAMES };
        let (ending, before) = (looped.end - looped.crossfade, looped.start - looped.crossfade);
        let (mut both, mut ends, mut befores) = (0.0f64, 0.0f64, 0.0f64);
        for k in 0..count {
            let into = if whole {
                k as f64
            } else {
                let golden = (k as f64 + 0.5) * 0.618_033_988_749_894_9;
                (golden - libm::floor(golden)) * looped.crossfade
            };
            for channel in 0..copy.channels.len() {
                let at = |from: f64| libm::floor(from + into) as isize;
                let e = f64::from(copy.frame(channel, at(ending)));
                let b = f64::from(copy.frame(channel, at(before)));
                both += e * b;
                ends += e * e;
                befores += b * b;
            }
        }
        if ends > 0.0 && befores > 0.0 { both / libm::sqrt(ends * befores) } else { 1.0 }
    }
}

/// The most places [`Prepared::likeness`] measures at.
pub const LIKENESS_FRAMES: usize = 256;

/// A loop's likeness, kept for the loop it was measured for and measured again when the loop
/// moves.
#[derive(Clone, Copy, Debug)]
pub struct Likeness {
    measured: [u64; 3],
    r: f64,
}

impl Default for Likeness {
    fn default() -> Self {
        // No loop is ever the NaN with every bit set, so it starts stale.
        Self { measured: [u64::MAX; 3], r: 1.0 }
    }
}

impl Likeness {
    /// The likeness of `looped` in `sample`.
    pub fn of(&mut self, sample: &Prepared, looped: &Loop) -> f64 {
        let key = [looped.start.to_bits(), looped.end.to_bits(), looped.crossfade.to_bits()];
        if key != self.measured {
            self.measured = key;
            self.r = sample.likeness(looped);
        }
        self.r
    }
}

/// The gains of a crossfade at `t`, from 0 to 1, between two stretches whose correlation is
/// `r`: the fading one's and the rising one's. Each is the straight line, 1 - t and t, scaled
/// alike so that a^2 + b^2 + 2 a b r = 1, which keeps the level of the sum wherever the two
/// are alike to that degree: at r = 1 the straight lines themselves, and at r = 0 the level of
/// two unrelated sounds. `r` is held from 0 to 1.
pub fn crossfade_gains(t: f64, r: f64) -> (f64, f64) {
    let r = if r.is_nan() { 1.0 } else { r.clamp(0.0, 1.0) };
    let (a, b) = (1.0 - t, t);
    let scale = 1.0 / libm::sqrt(a * a + b * b + 2.0 * a * b * r);
    (a * scale, b * scale)
}

/// The copy an octave below `above`, `length` frames long, filtered to half its band.
fn halved(above: &Copy, length: usize, kernel: &Kernel) -> Copy {
    let cutoff = GUARD / 2.0;
    let reach = libm::ceil(CROSSINGS as f64 / cutoff) as isize;
    let taps: Vec<f32> = (-reach..=reach).map(|tap| kernel.at(tap as f64 * cutoff)).collect();
    let total: f32 = taps.iter().sum();
    let channels = (0..above.channels.len())
        .map(|channel| {
            let mut samples = vec![0.0; PAD + length + PAD];
            for (place, sample) in samples.iter_mut().enumerate() {
                let at = 2 * (place as isize - PAD as isize);
                let mut sum = 0.0;
                for (i, &tap) in taps.iter().enumerate() {
                    sum += tap * above.frame(channel, at + i as isize - reach);
                }
                *sample = sum / total;
            }
            samples.into_boxed_slice()
        })
        .collect();
    Copy { channels }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn sine(hz: f64, frames: usize) -> Vec<f32> {
        (0..frames).map(|n| libm::sin(2.0 * core::f64::consts::PI * hz * n as f64 / RATE) as f32).collect()
    }

    /// Reads `count` samples at `speed` from `position`, to the sample's end.
    fn played(sample: &Prepared, mut position: f64, speed: f64, count: usize) -> Vec<f32> {
        (0..count)
            .map(|_| {
                let [left, _] = sample.read(position, speed);
                sample.advance(&mut position, speed, sample.frames(), None);
                left
            })
            .collect()
    }

    /// Reads `count` samples at `speed` from `position`, round `looped`.
    fn looping(sample: &Prepared, mut position: f64, looped: &Loop, count: usize) -> Vec<f32> {
        let r = sample.likeness(looped);
        (0..count)
            .map(|_| {
                let [left, _] = sample.read_looped(position, 1.0, looped, r);
                sample.advance(&mut position, 1.0, sample.frames(), Some(looped));
                left
            })
            .collect()
    }

    fn rms(samples: &[f32]) -> f64 {
        let sum: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
        libm::sqrt(sum / samples.len() as f64)
    }

    /// The frequency of a sine, by its rising crossings of nothing, in hertz.
    fn frequency(samples: &[f32]) -> f64 {
        let crossings: Vec<f64> = samples
            .windows(2)
            .enumerate()
            .filter(|(_, pair)| pair[0] < 0.0 && pair[1] >= 0.0)
            .map(|(at, pair)| at as f64 + f64::from(pair[0] / (pair[0] - pair[1])))
            .collect();
        let periods = (crossings.len() - 1) as f64;
        periods / (crossings[crossings.len() - 1] - crossings[0]) * RATE
    }

    #[test]
    fn read_in_a_line_or_a_cubic_on_a_frame_it_is_the_frame() {
        let source = sine(1000.0, 4800);
        let sample = Prepared::new(&[&source], RATE);
        for at in [10usize, 333, 4000] {
            assert_eq!(sample.read_line(at as f64, None)[0], source[at]);
            assert!((sample.read_cubic(at as f64, None)[0] - source[at]).abs() < 1e-6);
        }
        // Halfway, the line is the frames' mean; the cubic bends towards the sine.
        let half = sample.read_line(100.5, None)[0];
        assert!((half - 0.5 * (source[100] + source[101])).abs() < 1e-6);
        let true_half = libm::sinf(2.0 * core::f32::consts::PI * 1000.0 * 100.5 / RATE as f32);
        let cubic = sample.read_cubic(100.5, None)[0];
        assert!((cubic - true_half).abs() < (half - true_half).abs(), "{cubic} {half} {true_half}");
    }

    #[test]
    fn read_in_a_line_past_a_loops_end_it_goes_round() {
        let source: Vec<f32> = (0..100).map(|k| k as f32).collect();
        let sample = Prepared::new(&[&source], RATE);
        let looped = Loop::held(20.0, 50.0, 0.0, 100.0);
        // Between the last frame of the loop and the one at its start.
        let x = sample.read_line(49.5, Some(&looped))[0];
        assert!((x - 0.5 * (49.0 + 20.0)).abs() < 1e-5, "{x}");
    }

    #[test]
    fn read_at_its_own_speed_it_is_the_sample() {
        let source = sine(1000.0, 9600);
        let sample = Prepared::new(&[&source], RATE);
        let heard = played(&sample, 0.0, 1.0, 9600);
        for at in 100..9500 {
            assert!((heard[at] - source[at]).abs() < 1e-3, "{} at {at}", heard[at]);
        }
    }

    #[test]
    fn read_faster_its_pitch_rises_by_the_speed() {
        let source = sine(1000.0, 48_000);
        let sample = Prepared::new(&[&source], RATE);
        for semitones in [-12.0, -5.0, 7.0, 19.0, 31.0] {
            let speed = libm::pow(2.0, semitones / 12.0);
            // Within the sample's second, short of its end.
            let count = (40_000.0 / speed).min(12_000.0) as usize;
            let heard = played(&sample, 0.0, speed, count);
            let hz = frequency(&heard[200..count - 200]);
            let expected = 1000.0 * speed;
            assert!((hz / expected - 1.0).abs() < 1e-4, "{hz} for {expected}");
        }
    }

    #[test]
    fn read_faster_nothing_folds_back() {
        // 15 kHz read twice as fast would be 30 kHz, folding to 18; three times, 45, folding to
        // 3. Each is gone, 60 dB down or more.
        let source = sine(15_000.0, 48_000);
        let sample = Prepared::new(&[&source], RATE);
        for speed in [2.0, 3.0, 5.5] {
            let heard = played(&sample, 1000.0, speed, 4000);
            assert!(rms(&heard) < 7e-4, "{} at {speed}", rms(&heard));
        }
    }

    #[test]
    fn read_faster_the_band_below_is_kept() {
        // 2 kHz read at 1.5, 3, and 6 times: in the sample, the first copy, and the second.
        let source = sine(2000.0, 96_000);
        let sample = Prepared::new(&[&source], RATE);
        for speed in [1.5, 3.0, 6.0] {
            let heard = played(&sample, 1000.0, speed, 2000);
            let level = rms(&heard) * core::f64::consts::SQRT_2;
            assert!((level - 1.0).abs() < 0.01, "{level} at {speed}");
        }
    }

    #[test]
    fn it_makes_octave_copies_in_twice_its_memory_or_less() {
        let source = sine(100.0, 480_000);
        let sample = Prepared::new(&[&source], RATE);
        assert_eq!(sample.copies(), MOST_COPIES + 1);
        let raw = source.len() * size_of::<f32>();
        assert!(sample.memory() < raw * 2 + 100_000, "{}", sample.memory());
    }

    #[test]
    fn it_ends_at_its_end_point() {
        let source = sine(100.0, 48_000);
        let sample = Prepared::new(&[&source], RATE);
        let mut position = 18_000.0;
        assert!(!sample.advance(&mut position, 700.0, 20_000.0, None));
        assert!(sample.advance(&mut position, 1300.0, 20_000.0, None));
        let [first, _] = sample.read(1234.0, 1.0);
        assert!((first - source[1234]).abs() < 1e-3);
    }

    #[test]
    fn a_loop_of_whole_periods_goes_round_seamlessly() {
        let source = sine(1000.0, 20_000);
        let sample = Prepared::new(&[&source], RATE);
        let looped = Loop::held(4800.0, 9600.0, 0.0, sample.frames());
        let heard = looping(&sample, 9000.0, &looped, 1200);
        for (at, &level) in heard.iter().enumerate() {
            let expected = source[9000 + at - if 9000 + at >= 9600 { 4800 } else { 0 }];
            assert!((level - expected).abs() < 1e-3, "{level} at {at}");
        }
    }

    #[test]
    fn a_loop_moved_as_it_plays_goes_round_where_it_is_now() {
        let source = sine(1000.0, 20_000);
        let sample = Prepared::new(&[&source], RATE);
        let mut position = 9000.0;
        // The loop's end moved before where the sample is: it goes round at once.
        let moved = Loop::held(4800.0, 8000.0, 0.0, sample.frames());
        sample.advance(&mut position, 1.0, sample.frames(), Some(&moved));
        assert_eq!(position, 4800.0 + (9001.0 - 4800.0) % 3200.0);
        // Moved after it: it plays on.
        let later = Loop::held(9500.0, 12_000.0, 0.0, sample.frames());
        sample.advance(&mut position, 1.0, sample.frames(), Some(&later));
        assert!(position < 9500.0);
    }

    #[test]
    fn a_loop_is_held_within_the_sample() {
        let held = Loop::held(-5.0, 1e9, 1e9, 1000.0);
        assert_eq!((held.start, held.end, held.crossfade), (0.0, 1000.0, 0.0));
        let held = Loop::held(900.0, 500.0, 300.0, 1000.0);
        assert_eq!((held.start, held.end, held.crossfade), (499.0, 500.0, 1.0));
        let held = Loop::held(f64::NAN, f64::NAN, f64::NAN, 1000.0);
        assert_eq!((held.start, held.end, held.crossfade), (0.0, 1.0, 0.0));
        let held = Loop::held(400.0, 600.0, 1000.0, 1000.0);
        assert_eq!(held.crossfade, 200.0);
    }

    /// The largest step from one sample to the next, round the loop's end.
    fn step_round(sample: &Prepared, looped: &Loop) -> f32 {
        let heard = looping(sample, 9400.0, looped, 600);
        heard.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn a_crossfade_smooths_a_loop_that_does_not_meet() {
        // 1 kHz steps by at most 2 pi 1000 / 48000 = 0.13 a sample; the loop's end is not a
        // whole period after its start, so without a crossfade it jumps.
        let source = sine(1000.0, 20_000);
        let sample = Prepared::new(&[&source], RATE);
        let looped = |crossfade| Loop::held(4800.0, 9670.0, crossfade, sample.frames());
        assert!(step_round(&sample, &looped(0.0)) > 0.3, "{}", step_round(&sample, &looped(0.0)));
        assert!(step_round(&sample, &looped(480.0)) < 0.14, "{}", step_round(&sample, &looped(480.0)));
    }

    #[test]
    fn likeness_is_near_1_for_alike_stretches_and_near_0_for_unrelated_ones() {
        let source = sine(1000.0, 48_000);
        let sample = Prepared::new(&[&source], RATE);
        // Whole periods apart, long and short: alike.
        for crossfade in [48.0, 480.0, 9600.0] {
            let r = sample.likeness(&Loop::held(12_000.0, 24_000.0, crossfade, 48_000.0));
            assert!(r > 0.99, "{r} over {crossfade}");
        }
        // A quarter of a period apart: a sine against a cosine.
        let r = sample.likeness(&Loop::held(12_000.0, 24_012.0, 4800.0, 48_000.0));
        assert!(r.abs() < 0.05, "{r}");
    }

    #[test]
    fn crossfade_gains_are_straight_for_alike_stretches_and_keep_power_for_unrelated_ones() {
        for t in [0.0, 0.25, 0.5, 0.9] {
            let (a, b) = crossfade_gains(t, 1.0);
            assert!((a - (1.0 - t)).abs() < 1e-12 && (b - t).abs() < 1e-12);
            let (a, b) = crossfade_gains(t, 0.0);
            assert!((a * a + b * b - 1.0).abs() < 1e-12);
            let (a, b) = crossfade_gains(t, 0.4);
            assert!((a * a + b * b + 2.0 * a * b * 0.4 - 1.0).abs() < 1e-12);
        }
    }

    #[test]
    fn it_tells_the_seconds_left_at_its_speed() {
        let source = sine(100.0, 48_000);
        let sample = Prepared::new(&[&source], RATE);
        let left = sample.remaining(24_000.0, 2.0, sample.frames(), RATE);
        assert!((left - 0.25).abs() < 1e-12);
    }

    /// cargo test --release -p calmsynth-dsp -- --ignored reading_costs --nocapture
    #[test]
    #[ignore = "prints what reading costs"]
    fn reading_costs() {
        let left = sine(1000.0, 480_000);
        let right = sine(1500.0, 480_000);
        let sample = Prepared::new(&[&left, &right], RATE);
        for speed in [0.5, 1.0, 1.4, 1.99, 3.0] {
            let count = 400_000usize;
            let started = std::time::Instant::now();
            let mut position = 0.0;
            let mut sum = 0.0f32;
            for _ in 0..count {
                let [l, r] = sample.read(position, speed);
                sum += l + r;
                if sample.advance(&mut position, speed, sample.frames(), None) {
                    position = 0.0;
                }
            }
            let nanoseconds = started.elapsed().as_nanos() as f64 / count as f64;
            println!("speed {speed}: {nanoseconds:.1} ns a stereo sample ({sum})");
        }
    }

    #[test]
    fn a_stereo_sample_keeps_its_sides() {
        let left = sine(1000.0, 9600);
        let right: Vec<f32> = left.iter().map(|s| -s).collect();
        let sample = Prepared::new(&[&left, &right], RATE);
        let [l, r] = sample.read(1000.3, 1.0);
        assert!((l + r).abs() < 1e-6);
        assert!(l.abs() > 0.1);
    }
}

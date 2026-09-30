//! A sample, prepared for playing at any pitch.
//!
//! Preparing it, which allocates and is done off the audio thread, trims it to its start and end
//! points, bakes a loop's crossfade into it, and makes octave copies of it, each filtered and
//! halved from the one above: twice the sample's memory in all. Reading it at a speed of s frames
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
                Table {
                    reach,
                    taps,
                    values: values.into_boxed_slice(),
                }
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
                let sinc = if at == 0 {
                    1.0
                } else {
                    libm::sin(core::f64::consts::PI * x) / (core::f64::consts::PI * x)
                };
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

/// Where a sample plays, in frames of the sample as it was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    /// The first frame played.
    pub start: usize,
    /// The frame after the last played.
    pub end: usize,
    /// The loop, where it loops.
    pub looped: Option<Loop>,
}

/// A loop, in frames of the sample as it was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loop {
    /// The first frame of the loop.
    pub start: usize,
    /// The frame after its last, from which it goes back to its start.
    pub end: usize,
    /// Frames over which the loop's end fades into what came before its start.
    pub crossfade: usize,
}

/// One copy: a channel or two, padded on each side.
#[derive(Debug)]
struct Copy {
    channels: Box<[Box<[f32]>]>,
}

impl Copy {
    /// The frame `at` of `channel`, counted from the region's start, silence beyond the padding.
    fn frame(&self, channel: usize, at: isize) -> f32 {
        let place = at + PAD as isize;
        let samples = &self.channels[channel];
        if place < 0 || place as usize >= samples.len() {
            0.0
        } else {
            samples[place as usize]
        }
    }
}

/// A sample prepared for playing.
pub struct Prepared {
    /// The sample itself and its octave copies, the sample first.
    copies: Box<[Copy]>,
    /// Frames played, from the region's start to its end, or to the loop's end where it loops.
    length: f64,
    /// The loop's start and end in frames from the region's start.
    looped: Option<(f64, f64)>,
    rate: f64,
}

impl core::fmt::Debug for Prepared {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Prepared")
            .field("length", &self.length)
            .field("looped", &self.looped)
            .field("rate", &self.rate)
            .field("copies", &self.copies.len())
            .finish()
    }
}

impl Prepared {
    /// Prepares `channels`, one or two of the same length, recorded at `rate`, to play `region`,
    /// whose points are held within the sample and in order. A loop's crossfade is baked in:
    /// its last `crossfade` frames fade from themselves into the frames before its start, with
    /// gains chosen by how alike the two stretches are (see [`crossfade_gains`]); the crossfade
    /// is held to the frames there are before the loop's start and to the loop's length.
    pub fn new(channels: &[&[f32]], rate: f64, region: Region) -> Self {
        let frames = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        let end = region.end.min(frames);
        let start = region.start.min(end);
        let looped = region.looped.and_then(|l| {
            let loop_end = l.end.clamp(start, end);
            let loop_start = l.start.clamp(start, loop_end);
            (loop_end > loop_start).then_some((loop_start, loop_end, l.crossfade))
        });
        let played_end = looped.map_or(end, |(_, loop_end, _)| loop_end);
        let played = played_end - start;
        let first: Box<[Box<[f32]>]> = channels
            .iter()
            .take(2)
            .map(|channel| {
                let mut samples = vec![0.0; PAD + played + PAD];
                let from = start.saturating_sub(PAD);
                // What comes before the region's start, where the sample has it, so that the
                // sinc reaches real frames and not silence at a trimmed start.
                for (at, frame) in (from..start).enumerate() {
                    samples[PAD - (start - from) + at] = channel[frame];
                }
                samples[PAD..PAD + played].copy_from_slice(&channel[start..played_end]);
                if looped.is_none() {
                    // What follows the end, where there is any, for the same reason; a loop's
                    // end is followed by its start instead, when the loop is baked.
                    for at in 0..PAD {
                        if let Some(&frame) = channel.get(played_end + at) {
                            samples[PAD + played + at] = frame;
                        }
                    }
                }
                samples.into_boxed_slice()
            })
            .collect();
        let mut first = first;
        if let Some((loop_start, loop_end, crossfade)) = looped {
            // The crossfade reads what comes before the loop's start, which may reach before the
            // region's start into what the sample has there, but not before the sample's.
            let fade = crossfade.min(loop_start).min(loop_end - loop_start);
            bake_loop(&mut first, channels, loop_start, loop_end - start, fade, start);
        }
        let mut copies = vec![Copy { channels: first }];
        let kernel = Kernel::new();
        let mut length = played;
        while copies.len() <= MOST_COPIES && length > 2 * PAD {
            let above = copies.last().unwrap();
            length = length.div_ceil(2);
            copies.push(halved(above, length, &kernel));
        }
        Self {
            copies: copies.into_boxed_slice(),
            length: played as f64,
            looped: looped
                .map(|(loop_start, loop_end, _)| ((loop_start - start) as f64, (loop_end - start) as f64)),
            rate,
        }
    }

    /// The rate the sample was recorded at.
    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// Frames played before the end, or the loop's end.
    pub fn length(&self) -> f64 {
        self.length
    }

    /// Whether it loops.
    pub fn loops(&self) -> bool {
        self.looped.is_some()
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

    /// The frame at `position`, in frames from the region's start, read at `speed` frames a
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
        let (before, after) = (
            &table.values[phase * taps..(phase + 1) * taps],
            &table.values[(phase + 1) * taps..(phase + 2) * taps],
        );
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

    /// Moves `position` on by `speed` frames: round to the loop's start where it passes the
    /// loop's end, and to the end where it does not loop. Whether it has passed the end.
    pub fn advance(&self, position: &mut f64, speed: f64) -> bool {
        *position += speed.abs();
        match self.looped {
            Some((start, end)) => {
                if *position >= end {
                    let length = end - start;
                    *position = start + (*position - start) % length;
                }
                false
            }
            None => *position >= self.length,
        }
    }

    /// Seconds left before the end at `speed` frames a sample and `sample_rate`, or none where
    /// it loops.
    pub fn remaining(&self, position: f64, speed: f64, sample_rate: f64) -> Option<f64> {
        if self.looped.is_some() {
            return None;
        }
        let speed = speed.abs().max(f64::MIN_POSITIVE);
        Some(((self.length - position).max(0.0) / speed) / sample_rate)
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

/// Bakes a loop's crossfade into `copy`, whose frame 0 is `start` in `channels`: the loop's last
/// `fade` frames fade into the frames before its start, `loop_start_in_sample` in `channels`,
/// so that at the loop's end the sound goes on as it did into the loop's start; and after the
/// loop's end, `loop_end` in the copy, the loop's start again, for the sinc to reach.
fn bake_loop(
    copy: &mut [Box<[f32]>],
    channels: &[&[f32]],
    loop_start_in_sample: usize,
    loop_end: usize,
    fade: usize,
    start: usize,
) {
    let loop_start = loop_start_in_sample - start;
    if fade > 0 {
        // How alike the two stretches are, over every channel.
        let (mut both, mut ends, mut befores) = (0.0f64, 0.0f64, 0.0f64);
        for (at, channel) in copy.iter().enumerate() {
            let source = channels[at];
            for i in 0..fade {
                let end = f64::from(channel[PAD + loop_end - fade + i]);
                let before = f64::from(source[loop_start_in_sample - fade + i]);
                both += end * before;
                ends += end * end;
                befores += before * before;
            }
        }
        let r = if ends > 0.0 && befores > 0.0 {
            both / libm::sqrt(ends * befores)
        } else {
            1.0
        };
        for (at, channel) in copy.iter_mut().enumerate() {
            let source = channels[at];
            for i in 0..fade {
                let t = (i as f64 + 0.5) / fade as f64;
                let (a, b) = crossfade_gains(t, r);
                let place = PAD + loop_end - fade + i;
                let end = f64::from(channel[place]);
                let before = f64::from(source[loop_start_in_sample - fade + i]);
                channel[place] = (a * end + b * before) as f32;
            }
        }
    }
    for channel in copy.iter_mut() {
        for at in 0..PAD {
            channel[PAD + loop_end + at] = channel[PAD + loop_start + at];
        }
    }
}

/// The copy an octave below `above`, `length` frames long, filtered to half its band.
fn halved(above: &Copy, length: usize, kernel: &Kernel) -> Copy {
    let cutoff = GUARD / 2.0;
    let reach = libm::ceil(CROSSINGS as f64 / cutoff) as isize;
    let taps: Vec<f32> = (-reach..=reach)
        .map(|tap| kernel.at(tap as f64 * cutoff))
        .collect();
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
        (0..frames)
            .map(|n| libm::sin(2.0 * core::f64::consts::PI * hz * n as f64 / RATE) as f32)
            .collect()
    }

    fn whole(frames: usize) -> Region {
        Region {
            start: 0,
            end: frames,
            looped: None,
        }
    }

    /// Reads `count` samples at `speed` from `position`.
    fn played(sample: &Prepared, mut position: f64, speed: f64, count: usize) -> Vec<f32> {
        (0..count)
            .map(|_| {
                let [left, _] = sample.read(position, speed);
                sample.advance(&mut position, speed);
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
    fn read_at_its_own_speed_it_is_the_sample() {
        let source = sine(1000.0, 9600);
        let sample = Prepared::new(&[&source], RATE, whole(source.len()));
        let heard = played(&sample, 0.0, 1.0, 9600);
        for at in 100..9500 {
            assert!((heard[at] - source[at]).abs() < 1e-3, "{} at {at}", heard[at]);
        }
    }

    #[test]
    fn read_faster_its_pitch_rises_by_the_speed() {
        let source = sine(1000.0, 48_000);
        let sample = Prepared::new(&[&source], RATE, whole(source.len()));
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
        let sample = Prepared::new(&[&source], RATE, whole(source.len()));
        for speed in [2.0, 3.0, 5.5] {
            let heard = played(&sample, 1000.0, speed, 4000);
            assert!(rms(&heard) < 7e-4, "{} at {speed}", rms(&heard));
        }
    }

    #[test]
    fn read_faster_the_band_below_is_kept() {
        // 2 kHz read at 1.5, 3, and 6 times: in the sample, the first copy, and the second.
        let source = sine(2000.0, 96_000);
        let sample = Prepared::new(&[&source], RATE, whole(source.len()));
        for speed in [1.5, 3.0, 6.0] {
            let heard = played(&sample, 1000.0, speed, 2000);
            let level = rms(&heard) * core::f64::consts::SQRT_2;
            assert!((level - 1.0).abs() < 0.01, "{level} at {speed}");
        }
    }

    #[test]
    fn it_makes_octave_copies_in_twice_its_memory_or_less() {
        let source = sine(100.0, 480_000);
        let sample = Prepared::new(&[&source], RATE, whole(source.len()));
        assert_eq!(sample.copies(), MOST_COPIES + 1);
        let raw = source.len() * size_of::<f32>();
        assert!(sample.memory() < raw * 2 + 100_000, "{}", sample.memory());
    }

    #[test]
    fn trimmed_it_begins_at_its_start_point() {
        let source = sine(100.0, 48_000);
        let region = Region {
            start: 1234,
            end: 20_000,
            looped: None,
        };
        let sample = Prepared::new(&[&source], RATE, region);
        let [first, _] = sample.read(0.0, 1.0);
        assert!((first - source[1234]).abs() < 1e-3);
        assert_eq!(sample.length(), (20_000 - 1234) as f64);
        let mut position = 18_000.0;
        assert!(!sample.advance(&mut position, 700.0));
        assert!(sample.advance(&mut position, 100.0));
    }

    #[test]
    fn a_loop_of_whole_periods_goes_round_seamlessly() {
        let source = sine(1000.0, 20_000);
        let region = Region {
            start: 0,
            end: 20_000,
            looped: Some(Loop {
                start: 4800,
                end: 9600,
                crossfade: 0,
            }),
        };
        let sample = Prepared::new(&[&source], RATE, region);
        let heard = played(&sample, 9000.0, 1.0, 1200);
        for (at, &level) in heard.iter().enumerate() {
            let expected = source[9000 + at - if 9000 + at >= 9600 { 4800 } else { 0 }];
            assert!((level - expected).abs() < 1e-3, "{level} at {at}");
        }
    }

    /// The largest step from one sample to the next, round the loop's end.
    fn step_round(sample: &Prepared) -> f32 {
        let heard = played(sample, 9400.0, 1.0, 600);
        heard
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn a_crossfade_smooths_a_loop_that_does_not_meet() {
        // 1 kHz steps by at most 2 pi 1000 / 48000 = 0.13 a sample; the loop's end is not a
        // whole period after its start, so without a crossfade it jumps.
        let source = sine(1000.0, 20_000);
        let looped = |crossfade| Region {
            start: 0,
            end: 20_000,
            looped: Some(Loop {
                start: 4800,
                end: 9670,
                crossfade,
            }),
        };
        let bare = Prepared::new(&[&source], RATE, looped(0));
        let faded = Prepared::new(&[&source], RATE, looped(480));
        assert!(step_round(&bare) > 0.3, "{}", step_round(&bare));
        assert!(step_round(&faded) < 0.14, "{}", step_round(&faded));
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
        let sample = Prepared::new(&[&source], RATE, whole(source.len()));
        let left = sample.remaining(24_000.0, 2.0, RATE).unwrap();
        assert!((left - 0.25).abs() < 1e-12);
    }

    /// cargo test --release -p calmsynth-dsp -- --ignored reading_costs --nocapture
    #[test]
    #[ignore = "prints what reading costs"]
    fn reading_costs() {
        let left = sine(1000.0, 480_000);
        let right = sine(1500.0, 480_000);
        let sample = Prepared::new(&[&left, &right], RATE, whole(left.len()));
        for speed in [0.5, 1.0, 1.4, 1.99, 3.0] {
            let count = 400_000usize;
            let started = std::time::Instant::now();
            let mut position = 0.0;
            let mut sum = 0.0f32;
            for _ in 0..count {
                let [l, r] = sample.read(position, speed);
                sum += l + r;
                if sample.advance(&mut position, speed) {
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
        let sample = Prepared::new(&[&left, &right], RATE, whole(9600));
        let [l, r] = sample.read(1000.3, 1.0);
        assert!((l + r).abs() < 1e-6);
        assert!(l.abs() > 0.1);
    }
}

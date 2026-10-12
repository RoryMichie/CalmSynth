//! Splitting sound into bands by frequency, so that the bands added together are the sound again.
//!
//! Three ways, as a splitter's setting chooses.
//!
//! Exact: each band is a one-pole low pass of what the bands below it left, and the last band is
//! what is left after them all:
//!
//! ```text
//! r = x
//! for each crossover f, lowest first:
//!     band = lowpass1(f, r)
//!     r = r - band
//! last band = r
//! ```
//!
//! so the bands add up to x by construction, to rounding, and each pair either side of a crossover
//! is the one-pole low pass and its exact complement, the one-pole high pass: 6 dB an octave,
//! both 3 dB down at the crossover, and no bump. No filter with no latency can do better and still
//! add up to its input exactly: a complement of anything steeper falls 6 dB an octave on one side
//! and rises above 0 dB near the crossover.
//!
//! Linkwitz-Riley: each crossover is a fourth-order Linkwitz-Riley pair, two Butterworth sections
//! of Q 1/sqrt(2) in series, low pass and high pass, 24 dB an octave and each 6 dB down at the
//! crossover. The pair adds up not to the sound but to a second-order allpass at the crossover,
//!
//! ```text
//! (1 + s^4) / (s^2 + sqrt(2) s + 1)^2 = (s^2 - sqrt(2) s + 1) / (s^2 + sqrt(2) s + 1),
//! ```
//!
//! so every band below a crossover is put through that allpass too, and the bands add up to the
//! sound through the allpasses of every crossover in turn: its level flat at every frequency, its
//! phase turned. Both are bilinear transforms at the same warped frequency, so the identity holds
//! in the digital filters as it does in the analog ones.
//!
//! Linear phase: each crossover is a low pass with no phase at all but a fixed delay, a sinc of
//! 2m + 1 taps under a Blackman window, every crossover's the same length, so that every low pass
//! is m samples late and no more. Each band is the difference of the low passes either side of
//! it, and the last is the sound itself, m samples late, less the highest low pass:
//!
//! ```text
//! low[j] = sinc(f[j]) * x            for each crossover j, all m samples late
//! band[0] = low[0]
//! band[j] = low[j] - low[j - 1]
//! band[last] = x delayed m - low[last - 1]
//! ```
//!
//! so the bands add up to the sound m samples late by construction, and each is as steep as the
//! window allows, 6 dB down at its crossover and in phase with its neighbour there. The steepness
//! is a width in hertz, not a slope: a Blackman window's transition is about 5.5 / (2m) of the
//! rate, 2.75 / (m / rate) hertz, the same at every crossover, so a low crossover needs a long
//! window. m is the latency, a setting in seconds. The kernels are rebuilt when a top moves,
//! checked every [`REFRESH`] samples of the splitter's own count so that the sound does not
//! depend on the span it is run in; a rebuild is m rotations of a sine, cheaper than the
//! convolution itself over that many samples.

use crate::svf::fast_tan;

/// How the bands are made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split {
    /// One-pole bands that add up to the sound exactly.
    Exact,
    /// Fourth-order Linkwitz-Riley bands that add up to the sound turned in phase.
    LinkwitzRiley,
    /// Windowed-sinc bands with no phase, adding up to the sound a fixed delay late.
    LinearPhase,
}

/// Butterworth's damping, 1 / Q for a Q of 1 / sqrt(2).
const BUTTERWORTH: f32 = std::f32::consts::SQRT_2;

/// What a cutoff in hertz is to the filters: tan(pi f / rate), the cutoff held from nothing to
/// 0.499 of the rate.
#[inline(always)]
pub fn warped(hertz: f32, period: f32) -> f32 {
    fast_tan(std::f32::consts::PI * (hertz * period).clamp(0.0, 0.499))
}

/// A two-pole state-variable section of Butterworth's Q in Simper's form, as calmsynth's filter
/// is: its two integrators, advanced by one sample by a warped cutoff g, giving the band pass
/// before its damping and the low pass.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Section {
    ic1: f32,
    ic2: f32,
}

impl Section {
    #[inline(always)]
    fn tick(&mut self, x: f32, g: f32) -> (f32, f32) {
        let a1 = 1.0 / (1.0 + g * (g + BUTTERWORTH));
        let (a2, a3) = (g * a1, g * g * a1);
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v1, v2)
    }

    #[inline(always)]
    pub fn low_pass(&mut self, x: f32, g: f32) -> f32 {
        self.tick(x, g).1
    }

    #[inline(always)]
    pub fn high_pass(&mut self, x: f32, g: f32) -> f32 {
        let (v1, v2) = self.tick(x, g);
        x - BUTTERWORTH * v1 - v2
    }

    #[inline(always)]
    pub fn all_pass(&mut self, x: f32, g: f32) -> f32 {
        let (v1, _) = self.tick(x, g);
        x - 2.0 * BUTTERWORTH * v1
    }
}

/// One channel of a splitter: the filters of every crossover, and the allpasses that line the
/// lower bands up with the higher, in storage supplied by the caller, so that there is no most
/// number of bands.
pub struct Splitter {
    crossovers: usize,
    /// For each crossover j, five sections from 5 j: the exact split's one-pole low pass, whose
    /// state is the section's second integrator alone; then two low-pass and two high-pass
    /// sections, Linkwitz-Riley. After them, for each crossover j, the allpasses of the bands
    /// below it, band i's at 5 crossovers + j (j - 1) / 2 + i.
    storage: Box<[Section]>,
}

impl Splitter {
    /// The storage one channel needs for so many crossovers.
    pub fn storage_len(crossovers: usize) -> usize {
        5 * crossovers + crossovers * crossovers.saturating_sub(1) / 2
    }

    /// Makes a channel over `storage`, whose length is [`Splitter::storage_len`].
    pub fn new(storage: Box<[Section]>, crossovers: usize) -> Self {
        assert_eq!(storage.len(), Self::storage_len(crossovers));
        Self { crossovers, storage }
    }

    /// Forgets the sound it holds, as when it was made.
    pub fn clear(&mut self) {
        self.storage.fill(Section::default());
    }

    /// Splits one sample into `bands.len()` bands, lowest first, at the crossovers whose warped
    /// frequencies are `g`, one fewer than the bands, exact or Linkwitz-Riley; linear phase is
    /// [`LinearPhase`]'s.
    #[inline]
    pub fn split(&mut self, split: Split, x: f32, g: &[f32], bands: &mut [f32]) {
        let crossovers = self.crossovers;
        debug_assert_eq!(g.len(), crossovers);
        debug_assert_eq!(bands.len(), crossovers + 1);
        match split {
            Split::Exact => {
                let mut left = x;
                for (j, (&g, band)) in g.iter().zip(bands.iter_mut()).enumerate() {
                    // A one-pole low pass by trapezoidal integration, as a zero-delay filter.
                    let pole = &mut self.storage[5 * j].ic2;
                    let v = (left - *pole) * (g / (1.0 + g));
                    let low = v + *pole;
                    *pole = low + v;
                    *band = low;
                    left -= low;
                }
                bands[crossovers] = left;
            }
            Split::LinkwitzRiley => {
                let (filters, passes) = self.storage.split_at_mut(5 * crossovers);
                let mut high = x;
                for (j, &g) in g.iter().enumerate() {
                    let [_, low_a, low_b, high_a, high_b] = &mut filters[5 * j..5 * j + 5] else {
                        unreachable!("five sections a crossover")
                    };
                    let low = low_b.low_pass(low_a.low_pass(high, g), g);
                    high = high_b.high_pass(high_a.high_pass(high, g), g);
                    let first = j * j.saturating_sub(1) / 2;
                    let below = &mut passes[first..first + j];
                    for (band, pass) in bands[..j].iter_mut().zip(below) {
                        *band = pass.all_pass(*band, g);
                    }
                    bands[j] = low;
                }
                bands[crossovers] = high;
            }
            Split::LinearPhase => unreachable!("a linear-phase split is LinearPhase's"),
        }
    }
}

/// How often a linear-phase splitter looks at its tops to see whether a kernel must be rebuilt,
/// in samples of its own count: a chunk, so that a top moved by a modulator does not cost a
/// rebuild a sample.
pub const REFRESH: u32 = 32;

/// One channel of a linear-phase splitter: the shared window table, the last 2m + 1 samples, and
/// a kernel for each crossover, all in storage supplied by the caller.
pub struct LinearPhase {
    /// The latency: the kernels are 2m + 1 taps and every low pass is m samples late.
    m: usize,
    crossovers: usize,
    rate: f32,
    /// The window over pi k for k from 0 to m, then the history twice over, 2 (2m + 1), then
    /// the kernels, 2m + 1 each, then the top each kernel was built for.
    storage: Box<[f32]>,
    /// Where the next sample goes in the history, from 0 to 2m.
    write: usize,
    /// Samples split since made.
    count: u32,
}

impl LinearPhase {
    /// The storage one channel needs for a latency of `m` samples and so many crossovers.
    pub fn storage_len(m: usize, crossovers: usize) -> usize {
        let taps = 2 * m + 1;
        (m + 1) + 2 * taps + crossovers * taps + crossovers
    }

    /// Makes a channel over `storage`, whose length is [`LinearPhase::storage_len`], with a
    /// kernel built for each of `tops`, in hertz.
    pub fn new(mut storage: Box<[f32]>, m: usize, crossovers: usize, rate: f32, tops: &[f32]) -> Self {
        assert_eq!(storage.len(), Self::storage_len(m, crossovers));
        assert!(m >= 1, "a linear-phase splitter is at least a sample late");
        // A Blackman window of 2m + 1 taps, over pi k: the sinc's denominator. The window is 1
        // at its centre, where the sinc is w / pi.
        let table = &mut storage[..=m];
        table[0] = 1.0 / std::f64::consts::PI as f32;
        for (k, entry) in table.iter_mut().enumerate().skip(1) {
            let along = k as f64 / (2 * m) as f64;
            let window = 0.42 + 0.5 * (2.0 * std::f64::consts::PI * along).cos()
                + 0.08 * (4.0 * std::f64::consts::PI * along).cos();
            *entry = (window / (std::f64::consts::PI * k as f64)) as f32;
        }
        let mut made = Self {
            m,
            crossovers,
            rate,
            storage,
            write: 0,
            count: 0,
        };
        for (j, &top) in tops.iter().enumerate().take(crossovers) {
            made.build(j, top);
        }
        made
    }

    /// How late every band is, in samples.
    pub fn latency(&self) -> usize {
        self.m
    }

    /// Forgets the sound it holds: the history is silence, and its count starts again, as when
    /// it was made. The kernels stay as they were built.
    pub fn clear(&mut self) {
        let taps = 2 * self.m + 1;
        self.storage[self.m + 1..self.m + 1 + 2 * taps].fill(0.0);
        self.write = 0;
        self.count = 0;
    }

    /// Builds crossover `j`'s kernel, a windowed sinc low pass at `hertz`. Its sine is turned
    /// by a rotation in double precision, so the kernel costs no trigonometry beyond one cosine
    /// and one sine.
    fn build(&mut self, j: usize, hertz: f32) {
        let (m, taps) = (self.m, 2 * self.m + 1);
        let radians = 2.0 * std::f64::consts::PI * f64::from((hertz / self.rate).clamp(0.0, 0.499));
        let (table, rest) = self.storage.split_at_mut(m + 1);
        let start = 2 * taps + j * taps;
        let kernel = &mut rest[start..start + taps];
        kernel[m] = table[0] * radians as f32;
        let (mut cos, mut sin) = (1.0f64, 0.0f64);
        let (step_cos, step_sin) = (radians.cos(), radians.sin());
        for k in 1..=m {
            (cos, sin) = (cos * step_cos - sin * step_sin, sin * step_cos + cos * step_sin);
            let tap = table[k] * sin as f32;
            kernel[m - k] = tap;
            kernel[m + k] = tap;
        }
        let tops = self.storage.len() - self.crossovers;
        self.storage[tops + j] = hertz;
    }

    /// Splits one sample into `bands.len()` bands, lowest first, at the crossovers whose tops
    /// in hertz are `tops`, one fewer than the bands, every band `m` samples late.
    #[inline]
    pub fn split(&mut self, x: f32, tops: &[f32], bands: &mut [f32]) {
        let crossovers = self.crossovers;
        debug_assert_eq!(tops.len(), crossovers);
        debug_assert_eq!(bands.len(), crossovers + 1);
        if self.count % REFRESH == 0 {
            let built_for = self.storage.len() - crossovers;
            for j in 0..crossovers {
                if tops[j] != self.storage[built_for + j] {
                    self.build(j, tops[j]);
                }
            }
        }
        self.count = self.count.wrapping_add(1);
        let (m, taps) = (self.m, 2 * self.m + 1);
        let (_, rest) = self.storage.split_at_mut(m + 1);
        let (history, kernels) = rest.split_at_mut(2 * taps);
        let kernels = &kernels[..crossovers * taps];
        history[self.write] = x;
        history[self.write + taps] = x;
        let window = &history[self.write + 1..self.write + 1 + taps];
        self.write = if self.write + 1 == taps { 0 } else { self.write + 1 };
        let mut below = 0.0;
        for j in 0..crossovers {
            let low = dot(&kernels[j * taps..(j + 1) * taps], window);
            bands[j] = low - below;
            below = low;
        }
        // The middle of the window is the sound m samples late.
        bands[crossovers] = window[m] - below;
    }
}

/// The dot product of two slices of one length, in eight lanes so that it vectorises.
#[inline]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len());
    let mut lanes = [0.0f32; 8];
    let (a8, b8) = (a.chunks_exact(8), b.chunks_exact(8));
    let (a_rest, b_rest) = (a8.remainder(), b8.remainder());
    for (x, y) in a8.zip(b8) {
        for lane in 0..8 {
            lanes[lane] += x[lane] * y[lane];
        }
    }
    let mut sum = 0.0;
    for (x, y) in a_rest.iter().zip(b_rest) {
        sum += x * y;
    }
    for pair in [(0, 4), (1, 5), (2, 6), (3, 7)] {
        sum += lanes[pair.0] + lanes[pair.1];
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn sine(frequency: f64, samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|n| (2.0 * std::f64::consts::PI * frequency * n as f64 / RATE).sin() as f32)
            .collect()
    }

    /// Each band, and their sum, of `input` split at `crossovers`.
    fn split(how: Split, crossovers: &[f32], input: &[f32]) -> (Vec<Vec<f32>>, Vec<f32>) {
        let period = (1.0 / RATE) as f32;
        let g: Vec<f32> = crossovers.iter().map(|&f| warped(f, period)).collect();
        let storage = vec![Section::default(); Splitter::storage_len(crossovers.len())];
        let mut splitter = Splitter::new(storage.into_boxed_slice(), crossovers.len());
        let mut bands = vec![Vec::new(); crossovers.len() + 1];
        let mut sum = Vec::new();
        let mut here = vec![0.0; crossovers.len() + 1];
        for &x in input {
            splitter.split(how, x, &g, &mut here);
            for (band, &value) in bands.iter_mut().zip(&here) {
                band.push(value);
            }
            sum.push(here.iter().sum());
        }
        (bands, sum)
    }

    /// The level of the second half, once settled, as a root mean square over that of a sine.
    fn level(samples: &[f32]) -> f64 {
        let half = &samples[samples.len() / 2..];
        let power: f64 = half.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / half.len() as f64;
        (2.0 * power).sqrt()
    }

    fn decibels(level: f64) -> f64 {
        20.0 * level.log10()
    }

    #[test]
    fn exact_bands_add_up_to_the_sound() {
        let input: Vec<f32> = (0..4800)
            .map(|n| ((n * 7919) % 1000) as f32 / 500.0 - 1.0)
            .collect();
        let (_, sum) = split(Split::Exact, &[150.0, 900.0, 4000.0, 12_000.0], &input);
        let worst = sum
            .iter()
            .zip(&input)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(worst < 1e-6, "{worst}");
    }

    #[test]
    fn exact_bands_are_three_db_down_at_the_crossover_and_six_an_octave_beyond() {
        let (bands, _) = split(Split::Exact, &[1000.0], &sine(1000.0, 48_000));
        for band in &bands {
            assert!((decibels(level(band)) + 3.01).abs() < 0.05, "{}", decibels(level(band)));
        }
        // Four octaves above, the low band is about 24 dB down; four below, the high band.
        let (above, _) = split(Split::Exact, &[1000.0], &sine(16_000.0, 48_000));
        let (below, _) = split(Split::Exact, &[1000.0], &sine(62.5, 48_000));
        assert!(decibels(level(&above[0])) < -23.0);
        assert!(decibels(level(&below[1])) < -23.0);
    }

    #[test]
    fn linkwitz_riley_bands_add_up_to_the_sound_in_level_at_every_frequency() {
        for frequency in [40.0, 180.0, 700.0, 1000.0, 2500.0, 9000.0, 17_000.0] {
            let input = sine(frequency, 48_000);
            let (_, sum) = split(Split::LinkwitzRiley, &[200.0, 1000.0, 5000.0], &input);
            let gain = decibels(level(&sum));
            assert!(gain.abs() < 0.01, "{frequency} Hz: {gain} dB");
        }
    }

    #[test]
    fn linkwitz_riley_bands_are_six_db_down_at_the_crossover_and_twenty_four_an_octave_beyond() {
        let (bands, _) = split(Split::LinkwitzRiley, &[1000.0], &sine(1000.0, 48_000));
        for band in &bands {
            assert!((decibels(level(band)) + 6.02).abs() < 0.05, "{}", decibels(level(band)));
        }
        let (above, _) = split(Split::LinkwitzRiley, &[1000.0], &sine(4000.0, 48_000));
        assert!(decibels(level(&above[0])) < -46.0, "{}", decibels(level(&above[0])));
    }

    /// Each band, and their sum, of `input` split linear-phase at `crossovers`, `m` samples late.
    fn split_linear(m: usize, crossovers: &[f32], input: &[f32]) -> (Vec<Vec<f32>>, Vec<f32>) {
        let storage = vec![0.0; LinearPhase::storage_len(m, crossovers.len())].into_boxed_slice();
        let mut splitter = LinearPhase::new(storage, m, crossovers.len(), RATE as f32, crossovers);
        let mut bands = vec![Vec::new(); crossovers.len() + 1];
        let mut sum = Vec::new();
        let mut here = vec![0.0; crossovers.len() + 1];
        for &x in input {
            splitter.split(x, crossovers, &mut here);
            for (band, &value) in bands.iter_mut().zip(&here) {
                band.push(value);
            }
            sum.push(here.iter().sum());
        }
        (bands, sum)
    }

    #[test]
    fn linear_phase_bands_add_up_to_the_sound_late_by_the_latency() {
        let input: Vec<f32> = (0..9600)
            .map(|n| ((n * 7919) % 1000) as f32 / 500.0 - 1.0)
            .collect();
        let m = 960;
        let (_, sum) = split_linear(m, &[150.0, 900.0, 4000.0, 12_000.0], &input);
        let worst = sum[m..]
            .iter()
            .zip(&input)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(worst < 1e-6, "{worst}");
        assert!(sum[..m].iter().all(|&s| s.abs() < 1e-6));
    }

    #[test]
    fn a_linear_phase_band_is_its_sound_delayed_and_nothing_else() {
        // 200 Hz is well inside the low band of a 1 kHz crossover 20 ms long: what comes out is
        // the sine itself, 960 samples late, to a few parts in ten thousand.
        let m = 960;
        let input = sine(200.0, 48_000);
        let (bands, _) = split_linear(m, &[1000.0], &input);
        let worst = bands[0][2 * m..]
            .iter()
            .zip(&input[m..])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(worst < 5e-4, "{worst}");
    }

    #[test]
    fn linear_phase_bands_are_six_db_down_at_the_crossover_and_gone_beyond_its_transition() {
        let m = 960;
        let (bands, _) = split_linear(m, &[1000.0], &sine(1000.0, 48_000));
        for band in &bands {
            assert!((decibels(level(band)) + 6.02).abs() < 0.05, "{}", decibels(level(band)));
        }
        // The transition of a Blackman window 1921 taps long is about 137 Hz wide: 80 Hz either
        // side of the crossover, a band is flat or gone.
        let (below, _) = split_linear(m, &[1000.0], &sine(920.0, 48_000));
        let (above, _) = split_linear(m, &[1000.0], &sine(1080.0, 48_000));
        assert!(decibels(level(&below[0])).abs() < 0.1, "{}", decibels(level(&below[0])));
        assert!(decibels(level(&above[1])).abs() < 0.1, "{}", decibels(level(&above[1])));
        assert!(decibels(level(&above[0])) < -60.0, "{}", decibels(level(&above[0])));
        assert!(decibels(level(&below[1])) < -60.0, "{}", decibels(level(&below[1])));
    }

    #[test]
    fn a_moved_top_rebuilds_its_kernel_and_the_bands_still_add_up() {
        let m = 480;
        let input = sine(500.0, 9600);
        let storage = vec![0.0; LinearPhase::storage_len(m, 1)].into_boxed_slice();
        let mut splitter = LinearPhase::new(storage, m, 1, RATE as f32, &[1000.0]);
        let mut here = [0.0; 2];
        let mut low = Vec::new();
        for (n, &x) in input.iter().enumerate() {
            let top = if n < 4800 { 1000.0 } else { 200.0 };
            splitter.split(x, &[top], &mut here);
            assert!((here[0] + here[1] - input[n.saturating_sub(m)] * (n >= m) as u8 as f32).abs() < 1e-6);
            low.push(here[0]);
        }
        // With the top at 200 Hz, a 500 Hz sine is out of the low band.
        assert!(decibels(level(&low[6000..])) < -60.0, "{}", decibels(level(&low[6000..])));
        assert!(decibels(level(&low[2000..4800])).abs() < 0.1);
    }
}

//! Convolution with an impulse response, at no latency, for the convolver.
//!
//! An impulse response of N taps is cut into three parts, each done the cheapest way that is
//! still in time:
//!
//! ```text
//! taps 0 to 31        a direct FIR, a sample at a time
//! taps 32 to 2047     blocks of 32, transforms of 64, overlap-save
//! taps 2048 onward    blocks of 1024, transforms of 2048, overlap-save
//! ```
//!
//! Overlap-save over blocks of B gives a block's output once the block before it is in, a block
//! late; so taps from B on can be done by it with nothing late, as their own delay covers it.
//! The second part's blocks of 1024 begin at tap 2048, twice their size, so that a block's
//! output is wanted a whole block after its input is in: its work, a transform each way and the
//! multiplying of every partition, is spread over that block's 32 small blocks, a share at
//! each, so that no block of the host's has all of it. Each part's partitions are a frequency-
//! domain delay line (Wefers, Partitioned convolution algorithms for real-time auralization,
//! 2015; Gardner 1995 for the parts of growing size).
//!
//! The two channels go through one complex transform, the left as the real part and the right as
//! the imaginary: the spectra of each are found from it by its symmetry,
//!
//! ```text
//! L[k] = (Z[k] + conj Z[N - k]) / 2
//! R[k] = (Z[k] - conj Z[N - k]) / 2i
//! ```
//!
//! each is multiplied by its own channel's impulse response, and the two outputs, both real, go
//! back through one inverse transform as Y = YL + i YR, whose real part is the left and imaginary
//! the right. The cost, in complex multiply-adds a sample, is about 2 x 33 x 63 / 32 = 130 for
//! the first part, and 2 x 1025 / 1024 = 2 for every 1024 taps of the second: a second at 48 kHz
//! about 225, ten about 1070.
//!
//! What it does depends only on how many samples have gone, never on how they were handed to
//! it, so it gives the same samples whatever the host's blocks.

use std::sync::Arc;

use crate::fft::{Complex, ComplexFft, Direction};

/// The first part's taps, done directly; the second's block.
pub const SMALL: usize = 32;
/// The third part's block, and where it begins: twice it.
pub const LARGE: usize = 1024;
const LARGE_BEGINS: usize = 2 * LARGE;
/// Small blocks in a large one: the shares the large block's work is spread over, the last
/// taking the inverse transform.
const SHARES: usize = LARGE / SMALL;
const SMALL_BINS: usize = SMALL + 1;
const LARGE_BINS: usize = LARGE + 1;

/// The longest impulse response taken, in seconds; a longer one is cut there.
pub const LONGEST_SECONDS: f64 = 30.0;

/// An impulse response made ready for convolving at one rate: the first taps as they are, and
/// the spectra of every partition after them, the inverse transform's division by its length
/// already in them. Immutable, and shared by every voice convolving with it.
pub struct Impulse {
    taps: usize,
    head: [[f32; SMALL]; 2],
    /// Partitions of the second part, each its two channels' spectra, bins 0 to SMALL.
    small: Box<[Complex]>,
    small_parts: usize,
    /// Partitions of the third part, each its two channels' spectra, bins 0 to LARGE.
    large: Box<[Complex]>,
    large_parts: usize,
    small_forward: ComplexFft,
    small_inverse: ComplexFft,
    large_forward: ComplexFft,
    large_inverse: ComplexFft,
}

impl Impulse {
    /// From one channel or two recorded at `recorded` hertz, brought to `rate` and cut at
    /// [`LONGEST_SECONDS`]; one channel is both. With `normalized`, scaled so that the mean of
    /// its channels' energies, the sums of their squares, is 1: white noise through it is about
    /// as loud as it was.
    pub fn new(channels: &[&[f32]], recorded: f64, rate: f64, normalized: bool) -> Self {
        let longest = (LONGEST_SECONDS * rate) as usize;
        let mut sides: Vec<Vec<f32>> = channels
            .iter()
            .take(2)
            .map(|channel| {
                let mut side = resampled(channel, recorded, rate);
                side.truncate(longest);
                side
            })
            .collect();
        if sides.is_empty() {
            sides.push(Vec::new());
        }
        if sides.len() == 1 {
            sides.push(sides[0].clone());
        }
        if normalized {
            let energy = sides
                .iter()
                .map(|side| side.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>())
                .sum::<f64>()
                / 2.0;
            if energy > 0.0 {
                let gain = (1.0 / energy.sqrt()) as f32;
                for side in &mut sides {
                    for s in side.iter_mut() {
                        *s *= gain;
                    }
                }
            }
        }
        let taps = sides[0].len();
        let tap = |channel: usize, n: usize| sides[channel].get(n).copied().unwrap_or(0.0);
        let mut head = [[0.0; SMALL]; 2];
        for (channel, head) in head.iter_mut().enumerate() {
            for (n, h) in head.iter_mut().enumerate() {
                *h = tap(channel, n);
            }
        }
        let small_parts = taps.min(LARGE_BEGINS).saturating_sub(SMALL).div_ceil(SMALL);
        let large_parts = taps.saturating_sub(LARGE_BEGINS).div_ceil(LARGE);
        let small_forward = ComplexFft::new(SMALL.trailing_zeros() + 1, Direction::Forward);
        let large_forward = ComplexFft::new(LARGE.trailing_zeros() + 1, Direction::Forward);
        let spectra = |parts: usize, begins: usize, block: usize, fft: &ComplexFft| {
            let bins = block + 1;
            let mut all = vec![Complex::ZERO; parts * 2 * bins];
            let mut work = vec![Complex::ZERO; 2 * block];
            for part in 0..parts {
                for channel in 0..2 {
                    for (n, w) in work.iter_mut().enumerate() {
                        let n_tap = begins + part * block + n;
                        let value = if n < block { tap(channel, n_tap) } else { 0.0 };
                        *w = Complex::new(value, 0.0);
                    }
                    fft.run(&mut work);
                    let scale = 1.0 / (2 * block) as f32;
                    let at = (part * 2 + channel) * bins;
                    for (k, bin) in all[at..at + bins].iter_mut().enumerate() {
                        *bin = work[k].scale(scale);
                    }
                }
            }
            all.into_boxed_slice()
        };
        Self {
            taps,
            head,
            small: spectra(small_parts, SMALL, SMALL, &small_forward),
            small_parts,
            large: spectra(large_parts, LARGE_BEGINS, LARGE, &large_forward),
            large_parts,
            small_forward,
            small_inverse: ComplexFft::new(SMALL.trailing_zeros() + 1, Direction::Inverse),
            large_forward,
            large_inverse: ComplexFft::new(LARGE.trailing_zeros() + 1, Direction::Inverse),
        }
    }

    /// Its length in taps, at the rate it was made for.
    pub fn taps(&self) -> usize {
        self.taps
    }

    /// The bytes it holds beyond itself.
    pub fn memory(&self) -> usize {
        (self.small.len() + self.large.len()) * size_of::<Complex>()
    }

    /// The bytes a [`Convolution`] with it allocates.
    pub fn state_memory(&self) -> usize {
        let large = self.large_parts > 0;
        let complex = 2 * SMALL_BINS * self.small_parts
            + 2 * SMALL
            + if large { 2 * LARGE_BINS * self.large_parts + 2 * LARGE_BINS + 2 * LARGE } else { 0 };
        // Two large blocks of input a channel, and this block's output and the next's.
        let floats = if large { 2 * 2 * LARGE + 2 * 2 * LARGE } else { 0 };
        complex * size_of::<Complex>() + floats * size_of::<f32>()
    }
}

impl std::fmt::Debug for Impulse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Impulse").field("taps", &self.taps).finish()
    }
}

/// One voice's convolution with an impulse response: what has gone in, and what is to come out.
pub struct Convolution {
    impulse: Arc<Impulse>,
    /// Each channel's last two small blocks, the earlier first; the one filling is the second.
    input: [[f32; 2 * SMALL]; 2],
    /// Where the next sample goes in the small block.
    at: usize,
    /// The second part's frequency-domain delay line: for each partition, two channels' spectra,
    /// the newest at `small_newest`, older ones after it, round.
    small_line: Box<[Complex]>,
    small_newest: usize,
    /// The second part's output for this small block, a channel each.
    small_out: [[f32; SMALL]; 2],
    work: Box<[Complex]>,
    /// Small blocks done since the start.
    blocks: u64,
    // The third part, all empty where there is none.
    /// Each channel's last two large blocks, the earlier first, side by side.
    large_input: Box<[f32]>,
    large_line: Box<[Complex]>,
    large_newest: usize,
    /// Its two channels' spectra being added up over this large block, for the one after next.
    sum: Box<[Complex]>,
    /// The output of this large block, and of the next, being made; a channel each, side by side.
    large_out: Box<[f32]>,
    large_next: Box<[f32]>,
    large_work: Box<[Complex]>,
}

impl Convolution {
    pub fn new(impulse: Arc<Impulse>) -> Self {
        let large = impulse.large_parts > 0;
        let sized = |n: usize| vec![Complex::ZERO; n].into_boxed_slice();
        let floats = |n: usize| vec![0.0f32; n].into_boxed_slice();
        Self {
            input: [[0.0; 2 * SMALL]; 2],
            at: 0,
            small_line: sized(2 * SMALL_BINS * impulse.small_parts),
            small_newest: 0,
            small_out: [[0.0; SMALL]; 2],
            work: sized(2 * SMALL),
            blocks: 0,
            large_input: floats(if large { 2 * 2 * LARGE } else { 0 }),
            large_line: sized(2 * LARGE_BINS * impulse.large_parts),
            large_newest: 0,
            sum: sized(if large { 2 * LARGE_BINS } else { 0 }),
            large_out: floats(if large { 2 * LARGE } else { 0 }),
            large_next: floats(if large { 2 * LARGE } else { 0 }),
            large_work: sized(if large { 2 * LARGE } else { 0 }),
            impulse,
        }
    }

    /// Back to silence, as if nothing had gone in.
    pub fn clear(&mut self) {
        self.input = [[0.0; 2 * SMALL]; 2];
        self.at = 0;
        self.small_line.fill(Complex::ZERO);
        self.small_out = [[0.0; SMALL]; 2];
        self.blocks = 0;
        self.large_input.fill(0.0);
        self.large_line.fill(Complex::ZERO);
        self.sum.fill(Complex::ZERO);
        self.large_out.fill(0.0);
        self.large_next.fill(0.0);
    }

    /// One sample of each channel in, one of each out.
    #[inline]
    pub fn next(&mut self, x: [f32; 2]) -> [f32; 2] {
        let impulse = &*self.impulse;
        let at = self.at;
        let in_large = (self.blocks % SHARES as u64) as usize * SMALL + at;
        let mut y = [0.0f32; 2];
        for channel in 0..2 {
            let input = &mut self.input[channel];
            input[SMALL + at] = x[channel];
            // The first taps: the newest sample is at SMALL + at, and a tap m back from it at
            // SMALL + at - m, which is never below 1.
            let mut head = 0.0f32;
            for (m, &h) in impulse.head[channel].iter().enumerate() {
                head += h * input[SMALL + at - m];
            }
            y[channel] = head + self.small_out[channel][at];
            if impulse.large_parts > 0 {
                self.large_input[channel * 2 * LARGE + LARGE + in_large] = x[channel];
                y[channel] += self.large_out[channel * LARGE + in_large];
            }
        }
        self.at += 1;
        if self.at == SMALL {
            self.at = 0;
            self.small_block();
        }
        y
    }

    /// A small block is in: its part of the second part's output for the next, and a share of
    /// the third's.
    fn small_block(&mut self) {
        let impulse = &*self.impulse;
        if impulse.small_parts > 0 {
            for (n, w) in self.work.iter_mut().enumerate() {
                *w = Complex::new(self.input[0][n], self.input[1][n]);
            }
            impulse.small_forward.run(&mut self.work);
            let parts = impulse.small_parts;
            self.small_newest = (self.small_newest + parts - 1) % parts;
            let newest = self.small_newest * 2 * SMALL_BINS;
            separate(&self.work, &mut self.small_line[newest..newest + 2 * SMALL_BINS]);
            let mut sum = [[Complex::ZERO; SMALL_BINS]; 2];
            for part in 0..parts {
                let slot = (self.small_newest + part) % parts * 2 * SMALL_BINS;
                let h = part * 2 * SMALL_BINS;
                for channel in 0..2 {
                    let line = &self.small_line[slot + channel * SMALL_BINS..][..SMALL_BINS];
                    let h = &impulse.small[h + channel * SMALL_BINS..][..SMALL_BINS];
                    for ((s, &x), &h) in sum[channel].iter_mut().zip(line).zip(h) {
                        *s = *s + x * h;
                    }
                }
            }
            joined(&sum[0], &sum[1], &mut self.work);
            impulse.small_inverse.run(&mut self.work);
            for n in 0..SMALL {
                let y = self.work[SMALL + n];
                self.small_out[0][n] = y.re;
                self.small_out[1][n] = y.im;
            }
        }
        for input in &mut self.input {
            input.copy_within(SMALL.., 0);
        }
        self.blocks += 1;
        if impulse.large_parts > 0 {
            self.large_share();
        }
    }

    /// A share of the third part's work. The share after a large block is in takes up the
    /// output made over that block and transforms the block; each share then multiplies its
    /// partitions; and the last transforms the sum back, the output of the large block after
    /// the next.
    fn large_share(&mut self) {
        let impulse = &*self.impulse;
        let share = (self.blocks % SHARES as u64) as usize;
        let parts = impulse.large_parts;
        if share == 0 {
            std::mem::swap(&mut self.large_out, &mut self.large_next);
            for (n, w) in self.large_work.iter_mut().enumerate() {
                *w = Complex::new(self.large_input[n], self.large_input[2 * LARGE + n]);
            }
            impulse.large_forward.run(&mut self.large_work);
            self.large_newest = (self.large_newest + parts - 1) % parts;
            let newest = self.large_newest * 2 * LARGE_BINS;
            separate(&self.large_work, &mut self.large_line[newest..newest + 2 * LARGE_BINS]);
            for channel in 0..2 {
                self.large_input.copy_within(
                    channel * 2 * LARGE + LARGE..(channel + 1) * 2 * LARGE,
                    channel * 2 * LARGE,
                );
            }
            self.sum.fill(Complex::ZERO);
        }
        if share < SHARES - 1 {
            // Partitions spread over every share but the last, as evenly as they go.
            let first = share * parts / (SHARES - 1);
            let last = (share + 1) * parts / (SHARES - 1);
            for part in first..last {
                let slot = (self.large_newest + part) % parts * 2 * LARGE_BINS;
                let h = part * 2 * LARGE_BINS;
                for channel in 0..2 {
                    let line = &self.large_line[slot + channel * LARGE_BINS..][..LARGE_BINS];
                    let h = &impulse.large[h + channel * LARGE_BINS..][..LARGE_BINS];
                    let sum = &mut self.sum[channel * LARGE_BINS..][..LARGE_BINS];
                    for ((s, &x), &h) in sum.iter_mut().zip(line).zip(h) {
                        *s = *s + x * h;
                    }
                }
            }
        } else {
            let (left, right) = self.sum.split_at(LARGE_BINS);
            joined(left, right, &mut self.large_work);
            impulse.large_inverse.run(&mut self.large_work);
            for n in 0..LARGE {
                let y = self.large_work[LARGE + n];
                self.large_next[n] = y.re;
                self.large_next[LARGE + n] = y.im;
            }
        }
    }
}

/// The two channels' half spectra, bins 0 to N / 2 each, from the transform of left + i right.
#[inline]
fn separate(z: &[Complex], into: &mut [Complex]) {
    let n = z.len();
    let bins = n / 2 + 1;
    let (left, right) = into.split_at_mut(bins);
    for k in 0..bins {
        let (a, b) = (z[k], z[(n - k) % n].conj());
        left[k] = (a + b).scale(0.5);
        // (a - b) / 2i: times -i / 2.
        let d = a - b;
        right[k] = Complex::new(d.im * 0.5, -d.re * 0.5);
    }
}

/// The spectrum of left + i right, both real, from their half spectra.
#[inline]
fn joined(left: &[Complex], right: &[Complex], into: &mut [Complex]) {
    let n = into.len();
    let bins = n / 2 + 1;
    let i_times = |c: Complex| Complex::new(-c.im, c.re);
    for k in 0..bins {
        into[k] = left[k] + i_times(right[k]);
    }
    for k in bins..n {
        into[k] = left[n - k].conj() + i_times(right[n - k].conj());
    }
}

/// Zero crossings of the resampling kernel either side, and the points it is tabled at in each.
const CROSSINGS: usize = 32;
const PER_CROSSING: usize = 512;

/// `samples` recorded at `from` hertz brought to `to`, by a sinc under a Blackman window
/// [`CROSSINGS`] zero crossings either side, cut off at the lower rate's half less 5 percent;
/// as they are where the rates are the same. The kernel is tabled at [`PER_CROSSING`] points a
/// crossing and read between them in a straight line, within 5e-6 of itself, so that ten
/// seconds take a fraction of one.
fn resampled(samples: &[f32], from: f64, to: f64) -> Vec<f32> {
    if (from - to).abs() < 1e-9 || samples.is_empty() {
        return samples.to_vec();
    }
    let table: Vec<f64> = (0..=CROSSINGS * PER_CROSSING + 1)
        .map(|i| {
            let u = i as f64 / PER_CROSSING as f64;
            if u >= CROSSINGS as f64 {
                return 0.0;
            }
            let x = std::f64::consts::PI * u;
            let sinc = if i == 0 { 1.0 } else { libm::sin(x) / x };
            let v = u / CROSSINGS as f64;
            let w = 0.42 + 0.5 * libm::cos(std::f64::consts::PI * v) + 0.08 * libm::cos(std::f64::consts::TAU * v);
            sinc * w
        })
        .collect();
    let kernel = |u: f64| {
        let place = u.abs() * PER_CROSSING as f64;
        let i = place as usize;
        if i >= CROSSINGS * PER_CROSSING {
            return 0.0;
        }
        let t = place - i as f64;
        table[i] + (table[i + 1] - table[i]) * t
    };
    let step = from / to;
    let cutoff = 0.95 * (to / from).min(1.0);
    let half = CROSSINGS as f64 / cutoff;
    let length = (samples.len() as f64 / step).ceil() as usize;
    (0..length)
        .map(|n| {
            let t = n as f64 * step;
            let low = (t - half).ceil().max(0.0) as usize;
            let high = ((t + half).floor() as usize).min(samples.len() - 1);
            let mut sum = 0.0f64;
            for (m, &s) in samples.iter().enumerate().take(high + 1).skip(low) {
                sum += f64::from(s) * kernel(cutoff * (t - m as f64));
            }
            (sum * cutoff) as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(n: usize, seed: u64) -> Vec<f32> {
        let mut x = seed | 1;
        (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
            })
            .collect()
    }

    /// The impulse response convolved directly with the input, in double precision.
    fn direct(h: &[f32], x: &[f32]) -> Vec<f64> {
        (0..x.len())
            .map(|n| {
                (0..h.len().min(n + 1))
                    .map(|m| f64::from(h[m]) * f64::from(x[n - m]))
                    .sum()
            })
            .collect()
    }

    #[test]
    fn it_is_the_direct_convolution_at_every_length_and_with_no_latency() {
        // Lengths that end inside each part and on the edges between them.
        for taps in [1, 5, 32, 33, 100, 2047, 2048, 2049, 3000, 5000, 9000] {
            let (hl, hr) = (noise(taps, 7), noise(taps, 11));
            let impulse = Arc::new(Impulse::new(&[&hl, &hr], 48_000.0, 48_000.0, false));
            assert_eq!(impulse.taps(), taps);
            let mut convolution = Convolution::new(impulse);
            let samples = 12_000;
            let (xl, xr) = (noise(samples, 3), noise(samples, 5));
            let (dl, dr) = (direct(&hl, &xl), direct(&hr, &xr));
            let peak = dl.iter().chain(&dr).fold(0.0f64, |p, &s| p.max(s.abs()));
            for n in 0..samples {
                let [l, r] = convolution.next([xl[n], xr[n]]);
                let worst = (f64::from(l) - dl[n]).abs().max((f64::from(r) - dr[n]).abs());
                assert!(worst < 2e-5 * peak, "{taps} taps, sample {n}: off by {worst}");
            }
        }
    }

    #[test]
    fn one_channel_is_both_and_normalizing_makes_its_energy_one() {
        let h = noise(4000, 9);
        let impulse = Impulse::new(&[&h], 48_000.0, 48_000.0, true);
        let mut convolution = Convolution::new(Arc::new(impulse));
        let mut out = Vec::new();
        for n in 0..6000 {
            out.push(convolution.next(if n == 0 { [1.0, 1.0] } else { [0.0, 0.0] }));
        }
        let energy: f64 = out.iter().map(|[l, _]| f64::from(*l).powi(2)).sum();
        assert!((energy - 1.0).abs() < 1e-4, "{energy}");
        // The two sides go through the real and the imaginary parts of one transform, so they
        // agree to its rounding, not to the bit.
        assert!(out.iter().all(|[l, r]| (l - r).abs() < 1e-6));
    }

    #[test]
    fn a_response_at_another_rate_keeps_its_length_in_seconds_and_its_level() {
        // A second of a decaying 1 kHz sine at 44.1 kHz, played at 48 kHz.
        let h: Vec<f32> = (0..44_100)
            .map(|n| {
                let t = n as f64 / 44_100.0;
                ((std::f64::consts::TAU * 1000.0 * t).sin() * (-5.0 * t).exp()) as f32
            })
            .collect();
        let impulse = Impulse::new(&[&h], 44_100.0, 48_000.0, false);
        assert_eq!(impulse.taps(), 48_000);
        let at = |n: usize| impulse.head[0][n];
        // A quarter of a cycle in, at 12 samples of 48 kHz, the sine is at its peak.
        assert!((at(12) - 1.0).abs() < 0.01, "{}", at(12));
    }
}

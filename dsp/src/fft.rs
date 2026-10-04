//! Fourier transforms, for turning a wavetable's spectra into waves.
//!
//! Written here rather than taken from a crate so that the arithmetic is plain and in a fixed
//! order, and so gives the same bits on every machine: the usual crates choose among ways of
//! computing by what the processor offers. Nothing here allocates once built.

use std::f64::consts::TAU;
use std::ops::{Add, Mul, Sub};

/// A complex number in single precision.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Complex {
    pub re: f32,
    pub im: f32,
}

impl Complex {
    pub const ZERO: Self = Self { re: 0.0, im: 0.0 };

    pub const fn new(re: f32, im: f32) -> Self {
        Self { re, im }
    }

    pub fn conj(self) -> Self {
        Self::new(self.re, -self.im)
    }

    pub fn scale(self, by: f32) -> Self {
        Self::new(self.re * by, self.im * by)
    }

    /// The number times i.
    pub fn turned(self) -> Self {
        Self::new(-self.im, self.re)
    }

    pub fn abs(self) -> f32 {
        (self.re * self.re + self.im * self.im).sqrt()
    }

    /// The point `share` of the way from `self` to `other`, as a straight line.
    pub fn lerp(self, other: Self, share: f32) -> Self {
        Self::new(
            self.re + (other.re - self.re) * share,
            self.im + (other.im - self.im) * share,
        )
    }

    /// e to the i times `angle`, in double precision and then rounded.
    fn unit(angle: f64) -> Self {
        Self::new(libm::cos(angle) as f32, libm::sin(angle) as f32)
    }
}

impl Add for Complex {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::new(self.re + other.re, self.im + other.im)
    }
}

impl Sub for Complex {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::new(self.re - other.re, self.im - other.im)
    }
}

impl Mul for Complex {
    type Output = Self;
    fn mul(self, other: Self) -> Self {
        Self::new(
            self.re * other.re - self.im * other.im,
            self.re * other.im + self.im * other.re,
        )
    }
}

/// Which way a transform goes: forward, from samples to spectrum, is e to the minus i; inverse is
/// e to the plus i. Neither scales.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Inverse,
}

/// A complex transform of a length that is a power of two, done in place: the samples put in
/// the order of their reversed bits, then halves joined into wholes, a stage for each bit.
pub struct ComplexFft {
    /// e to the sign times 2 pi j / length, for j below half the length.
    twiddles: Box<[Complex]>,
    /// Where each sample goes when its bits are reversed.
    reversed: Box<[u32]>,
}

impl ComplexFft {
    pub fn new(bits: u32, direction: Direction) -> Self {
        let length = 1usize << bits;
        let sign = match direction {
            Direction::Forward => -1.0,
            Direction::Inverse => 1.0,
        };
        let twiddles = (0..length / 2)
            .map(|j| Complex::unit(sign * TAU * j as f64 / length as f64))
            .collect();
        let reversed = (0..length as u32)
            .map(|n| {
                if bits == 0 {
                    0
                } else {
                    n.reverse_bits() >> (32 - bits)
                }
            })
            .collect();
        Self { twiddles, reversed }
    }

    pub fn len(&self) -> usize {
        self.reversed.len()
    }

    pub fn is_empty(&self) -> bool {
        self.reversed.is_empty()
    }

    /// Transforms `data`, which must be as long as the transform, in place.
    pub fn run(&self, data: &mut [Complex]) {
        for pass in 0..self.passes() {
            self.pass(data, pass);
        }
    }

    /// How many passes [`ComplexFft::run`] is made of: putting the samples in the order of their
    /// reversed bits, then a stage for each bit. A transform done a pass at a time, the passes in
    /// order, gives the same bits as one run whole; so its work may be spread over time.
    pub fn passes(&self) -> usize {
        self.len().trailing_zeros() as usize + 1
    }

    /// Pass `pass` of the transform of `data`, which must be as long as the transform.
    pub fn pass(&self, data: &mut [Complex], pass: usize) {
        let length = self.len();
        assert_eq!(data.len(), length, "the data is as long as the transform");
        if pass == 0 {
            for (n, &to) in self.reversed.iter().enumerate() {
                let to = to as usize;
                if n < to {
                    data.swap(n, to);
                }
            }
            return;
        }
        let size = 1usize << pass;
        let half = size / 2;
        let stride = length / size;
        for start in (0..length).step_by(size) {
            for j in 0..half {
                let w = self.twiddles[j * stride];
                let u = data[start + j];
                let v = data[start + j + half] * w;
                data[start + j] = u + v;
                data[start + j + half] = u - v;
            }
        }
    }

    /// Part of pass `pass` of the transform of `data`: of the first pass, the samples from
    /// `from` to `to`, of the length's; of a stage, its butterflies from `from` to `to`, of half
    /// the length. Each sample and each butterfly is worked as in [`ComplexFft::pass`], so a pass
    /// done in parts, every part once, gives the same bits as the pass whole, in any order of its
    /// parts.
    pub fn pass_part(&self, data: &mut [Complex], pass: usize, from: usize, to: usize) {
        let length = self.len();
        assert_eq!(data.len(), length, "the data is as long as the transform");
        if pass == 0 {
            for n in from..to.min(length) {
                let to = self.reversed[n] as usize;
                if n < to {
                    data.swap(n, to);
                }
            }
            return;
        }
        let half = 1usize << (pass - 1);
        let stride = length >> pass;
        for b in from..to.min(length / 2) {
            let (group, j) = (b >> (pass - 1), b & (half - 1));
            let at = (group << pass) + j;
            let w = self.twiddles[j * stride];
            let u = data[at];
            let v = data[at + half] * w;
            data[at] = u + v;
            data[at + half] = u - v;
        }
    }

    /// How many bytes [`ComplexFft::new`] allocates for a transform of `bits`.
    pub const fn memory(bits: u32) -> usize {
        let length = 1usize << bits;
        (length / 2) * size_of::<Complex>() + length * size_of::<u32>()
    }
}

/// The inverse transform of a real signal: from the first half of its spectrum, bins 0 to N/2,
/// to its N samples, divided by N so that it undoes an unscaled forward transform.
///
/// It is done as a complex transform of half the length. The even samples are taken as the real
/// part and the odd as the imaginary; their two spectra, E and O, are found from the real
/// signal's spectrum X, since X[k] = E[k] + w^k O[k] and X[k + N/2] = E[k] - w^k O[k] with
/// w = e^(-2 pi i / N), and X[N/2 + k] is the conjugate of X[N/2 - k]:
///
/// ```text
/// E[k] = (X[k] + conj(X[N/2 - k])) / 2
/// O[k] = (X[k] - conj(X[N/2 - k])) * e^(2 pi i k / N) / 2
/// Z[k] = E[k] + i O[k]
/// ```
///
/// and the inverse transform of Z, divided by N/2, holds sample 2m in the real part of its m-th
/// value and sample 2m + 1 in the imaginary.
///
/// The complex transform keeps its real parts and its imaginary parts in two runs, and each stage
/// its twiddles in a run of their own, so that every stage but the first two, which need no
/// twiddles and are done together, goes four butterflies at a time. Z is written straight into
/// the order of reversed bits the transform wants.
pub struct RealInverse {
    /// For each stage from the third, joining halves of `size / 2` into wholes of `size`, the
    /// real and imaginary parts of e^(2 pi i j / size) for j below `size / 2`, stage after stage.
    twiddles_re: Box<[f32]>,
    twiddles_im: Box<[f32]>,
    /// e^(2 pi i k / N) / 2, for k below N/2, real parts and imaginary.
    unpack_re: Box<[f32]>,
    unpack_im: Box<[f32]>,
    /// Where each of the N/2 values goes when the bits of its place are reversed.
    reversed: Box<[u32]>,
}

impl RealInverse {
    /// A transform of 2 to the `bits` samples. It must be at least 8.
    pub fn new(bits: u32) -> Self {
        assert!(
            bits >= 3,
            "a real transform here has at least eight samples"
        );
        let length = 1usize << bits;
        let half = length / 2;
        let half_bits = bits - 1;
        // Each run is made straight into a box of its own length, so that building allocates
        // what it keeps and nothing else.
        let exactly = |length: usize, part: &dyn Fn(usize) -> f32| -> Box<[f32]> {
            let mut run = Vec::with_capacity(length);
            run.extend((0..length).map(part));
            run.into_boxed_slice()
        };
        let unpack = |k: usize| Complex::unit(TAU * k as f64 / length as f64).scale(0.5);
        // The twiddle at place n of the runs for stages of 8 up: stage by stage, size / 2 each.
        let twiddle = |mut n: usize| {
            let mut size = 8;
            while n >= size / 2 {
                n -= size / 2;
                size *= 2;
            }
            Complex::unit(TAU * n as f64 / size as f64)
        };
        let twiddles = half - 4;
        Self {
            twiddles_re: exactly(twiddles, &|n| twiddle(n).re),
            twiddles_im: exactly(twiddles, &|n| twiddle(n).im),
            unpack_re: exactly(half, &|k| unpack(k).re),
            unpack_im: exactly(half, &|k| unpack(k).im),
            reversed: {
                let mut reversed = Vec::with_capacity(half);
                reversed.extend((0..half as u32).map(|n| n.reverse_bits() >> (32 - half_bits)));
                reversed.into_boxed_slice()
            },
        }
    }

    /// How many samples it makes.
    pub fn len(&self) -> usize {
        2 * self.reversed.len()
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    /// How many bytes [`RealInverse::new`] allocates for so many bits.
    pub const fn memory(bits: u32) -> usize {
        let half = 1usize << (bits - 1);
        // Twiddles for stages of 8 to N/2 come to N/2 - 4 of each part.
        (2 * (half - 4) + 2 * half) * size_of::<f32>() + half * size_of::<u32>()
    }

    /// Makes `samples` from `spectrum`, bins 0 to N/2, using `scratch`, of N values. Of bin 0
    /// and bin N/2 only the real parts are used, as a real signal has no other.
    pub fn run(&self, spectrum: &[Complex], samples: &mut [f32], scratch: &mut [f32]) {
        let half = self.reversed.len();
        assert_eq!(spectrum.len(), half + 1, "the spectrum runs from 0 to N/2");
        assert_eq!(samples.len(), 2 * half, "N samples are made");
        assert_eq!(scratch.len(), 2 * half, "the scratch holds N values");
        let (re, im) = scratch.split_at_mut(half);
        let bin = |k: usize| {
            let x = spectrum[k];
            if k == 0 || k == half {
                Complex::new(x.re, 0.0)
            } else {
                x
            }
        };
        for k in 0..half {
            let a = bin(k);
            let b = bin(half - k).conj();
            let even = (a + b).scale(0.5);
            let w = Complex::new(self.unpack_re[k], self.unpack_im[k]);
            let z = even + ((a - b) * w).turned();
            let to = self.reversed[k] as usize;
            re[to] = z.re;
            im[to] = z.im;
        }

        // The first two stages at once: a transform of four whose twiddles are 1 and i.
        for (re, im) in re.chunks_exact_mut(4).zip(im.chunks_exact_mut(4)) {
            let (a, b) = (Complex::new(re[0], im[0]), Complex::new(re[1], im[1]));
            let (c, d) = (Complex::new(re[2], im[2]), Complex::new(re[3], im[3]));
            let (ab, a_b) = (a + b, a - b);
            let (cd, c_d) = (c + d, c - d);
            let turned = c_d.turned();
            let made = [ab + cd, a_b + turned, ab - cd, a_b - turned];
            for (n, z) in made.into_iter().enumerate() {
                re[n] = z.re;
                im[n] = z.im;
            }
        }

        let mut size = 8;
        let mut twiddles = 0;
        while size <= half {
            let middle = size / 2;
            let w_re = &self.twiddles_re[twiddles..twiddles + middle];
            let w_im = &self.twiddles_im[twiddles..twiddles + middle];
            for (re, im) in re.chunks_exact_mut(size).zip(im.chunks_exact_mut(size)) {
                let (low_re, high_re) = re.split_at_mut(middle);
                let (low_im, high_im) = im.split_at_mut(middle);
                let lows = low_re.iter_mut().zip(low_im.iter_mut());
                let highs = high_re.iter_mut().zip(high_im.iter_mut());
                let ws = w_re.iter().zip(w_im);
                for ((low, high), (&wr, &wi)) in lows.zip(highs).zip(ws) {
                    let vr = *high.0 * wr - *high.1 * wi;
                    let vi = *high.0 * wi + *high.1 * wr;
                    let (ur, ui) = (*low.0, *low.1);
                    *low.0 = ur + vr;
                    *low.1 = ui + vi;
                    *high.0 = ur - vr;
                    *high.1 = ui - vi;
                }
            }
            twiddles += middle;
            size *= 2;
        }

        let scale = 1.0 / half as f32;
        for (pair, (&re, &im)) in samples.chunks_exact_mut(2).zip(re.iter().zip(im.iter())) {
            pair[0] = re * scale;
            pair[1] = im * scale;
        }
    }
}

/// The spectrum of a real signal, bins 0 to N/2, unscaled; for building, not for playing, as it
/// allocates.
pub fn forward_real(samples: &[f32]) -> Vec<Complex> {
    let length = samples.len();
    assert!(length.is_power_of_two() && length >= 2);
    let fft = ComplexFft::new(length.trailing_zeros(), Direction::Forward);
    let mut data: Vec<Complex> = samples.iter().map(|&x| Complex::new(x, 0.0)).collect();
    fft.run(&mut data);
    data.truncate(length / 2 + 1);
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slow_dft(samples: &[f32]) -> Vec<(f64, f64)> {
        let n = samples.len();
        (0..=n / 2)
            .map(|k| {
                let (mut re, mut im) = (0.0, 0.0);
                for (t, &x) in samples.iter().enumerate() {
                    let angle = -TAU * (k * t) as f64 / n as f64;
                    re += f64::from(x) * libm::cos(angle);
                    im += f64::from(x) * libm::sin(angle);
                }
                (re, im)
            })
            .collect()
    }

    fn signal(length: usize) -> Vec<f32> {
        (0..length)
            .map(|n| {
                let n = n as f64;
                (libm::sin(0.37 * n) + 0.5 * libm::cos(1.9 * n + 0.2) + 0.1 * (n % 7.0)) as f32
            })
            .collect()
    }

    #[test]
    fn the_forward_transform_is_the_slow_one() {
        for bits in [1, 2, 4, 8] {
            let samples = signal(1 << bits);
            let fast = forward_real(&samples);
            for (k, (&x, (re, im))) in fast.iter().zip(slow_dft(&samples)).enumerate() {
                let error = (f64::from(x.re) - re).abs() + (f64::from(x.im) - im).abs();
                assert!(
                    error < 1e-3 * (1 << bits) as f64,
                    "bits {bits}, bin {k}: {error}"
                );
            }
        }
    }

    #[test]
    fn the_inverse_undoes_the_forward() {
        for bits in [3, 4, 5, 8, 11] {
            let samples = signal(1 << bits);
            let spectrum = forward_real(&samples);
            let inverse = RealInverse::new(bits);
            let mut made = vec![0.0; 1 << bits];
            let mut scratch = vec![0.0; 1 << bits];
            inverse.run(&spectrum, &mut made, &mut scratch);
            for (n, (&a, &b)) in made.iter().zip(&samples).enumerate() {
                assert!((a - b).abs() < 1e-4, "bits {bits}, sample {n}: {a} and {b}");
            }
        }
    }

    #[test]
    fn one_harmonic_makes_a_cosine() {
        // Bin 3 of 16 samples at N/2 makes a cosine of amplitude 1 at three cycles.
        let mut spectrum = vec![Complex::ZERO; 9];
        spectrum[3] = Complex::new(8.0, 0.0);
        let mut made = vec![0.0; 16];
        let mut scratch = vec![0.0; 16];
        RealInverse::new(4).run(&spectrum, &mut made, &mut scratch);
        for (n, &sample) in made.iter().enumerate() {
            let expected = libm::cos(TAU * 3.0 * n as f64 / 16.0) as f32;
            assert!(
                (sample - expected).abs() < 1e-6,
                "{n}: {sample} and {expected}"
            );
        }
    }
}

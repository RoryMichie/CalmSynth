//! The code module's spectrum: a sound cut into windows, each transformed, its bins handed to
//! code (calmsynth_dsp::code) to change, and transformed back and added up, a short-time Fourier
//! transform.
//!
//! The sound is cut into windows of N samples, a new one every hop of H = N / overlap, each
//! weighed by a periodic Hann window, w[i] = 0.5 - 0.5 cos(2 pi i / N), and transformed. Its bins
//! 0 to N / 2 are handed to the code as its samples, in order, each as its number, its frequency
//! k sr / N, its size, and its phase in radians; the code gives back each bin's size and phase,
//! and the bins above N / 2 are the conjugates of those below, so the sound that comes back is
//! real. A bin's size is read so that a sine of amplitude A reads A at its bin: the transform's
//! size there times 4 / N, a periodic Hann window summing to N / 2. Transformed back, each window
//! is weighed by the window again and added to those before: the square of a periodic Hann
//! window, overlapped four or more times, adds up to 3/8 of the overlap at every sample, so with
//! nothing changed the sound comes out as it went in, N samples late.
//!
//! Before each window's bins, the code's first two arrays are its sizes and its phases, whole,
//! so that a bin may hear those above it as well as those below. A window's work is done at
//! once, in the sample its hop ends; nothing is allocated once a stream is made.

use crate::code::{Code, Memory};
use crate::fft::{Complex, ComplexFft, Direction};
use crate::program::SPAN;

/// The most inputs a spectrum's code has: the module's, and a bin's four.
const MOST_INPUTS: usize = 64;

/// The smallest window, as bits: 256 samples.
pub const LEAST_BITS: u32 = 8;
/// The largest, as bits: 32768 samples.
pub const MOST_BITS: u32 = 15;

/// What every stream of one window and overlap shares: the transforms and the window.
pub struct Transforms {
    length: usize,
    hop: usize,
    forward: ComplexFft,
    inverse: ComplexFft,
    window: Box<[f32]>,
    /// What a window added up is multiplied by: one over the inverse transform's N and over the
    /// windows' squares added up.
    scale: f32,
}

impl Transforms {
    /// Windows of 2 to the `bits` samples, held within [`LEAST_BITS`] and [`MOST_BITS`], a new
    /// one every `overlap`th of them, at least 4.
    pub fn new(bits: u32, overlap: usize) -> Self {
        let bits = bits.clamp(LEAST_BITS, MOST_BITS);
        let length = 1usize << bits;
        let overlap = overlap.clamp(4, length / 4);
        let mut window = Vec::with_capacity(length);
        window
            .extend((0..length).map(|i| (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / length as f64).cos()) as f32));
        Self {
            length,
            hop: length / overlap,
            forward: ComplexFft::new(bits, Direction::Forward),
            inverse: ComplexFft::new(bits, Direction::Inverse),
            window: window.into_boxed_slice(),
            scale: (1.0 / (length as f64 * 3.0 * overlap as f64 / 8.0)) as f32,
        }
    }

    /// How many bytes [`Transforms::new`] allocates.
    pub const fn bytes(bits: u32) -> usize {
        let bits = if bits < LEAST_BITS {
            LEAST_BITS
        } else if bits > MOST_BITS {
            MOST_BITS
        } else {
            bits
        };
        2 * ComplexFft::memory(bits) + (1usize << bits) * size_of::<f32>()
    }

    /// How many samples late the sound comes out: a window.
    pub fn latency(&self) -> usize {
        self.length
    }

    /// How many bins the code is handed each window: N / 2 + 1.
    pub fn bins(&self) -> usize {
        self.length / 2 + 1
    }
}

/// One stream of sound through a spectrum's code: what it has heard of the last window, what is
/// still to be added up, and the code's own memory.
pub struct Stream {
    heard: Box<[f32]>,
    added: Box<[f32]>,
    /// Where the next sample goes in both, and how many have come since the last window.
    at: usize,
    since: usize,
    frame: Box<[Complex]>,
    memory: Memory,
    registers: Box<[f32]>,
    /// The code's inputs for a span of bins, and its two outputs, [`SPAN`] each.
    ins: Box<[f32]>,
    outs: Box<[f32]>,
}

impl Stream {
    /// A stream for `code`, whose inputs are the module's, then a bin's number, frequency, size,
    /// and phase, and whose outputs are its size and phase; its first two arrays are the sizes
    /// and phases of the window, as long as it has bins.
    pub fn new(code: &Code, transforms: &Transforms) -> Self {
        let length = transforms.length;
        Self {
            heard: vec![0.0; length].into(),
            added: vec![0.0; length].into(),
            at: 0,
            since: 0,
            frame: vec![Complex::ZERO; length].into(),
            memory: Memory::new(code),
            registers: vec![0.0; code.registers() * SPAN].into(),
            ins: vec![0.0; code.inputs() * SPAN].into(),
            outs: vec![0.0; 2 * SPAN].into(),
        }
    }

    /// How many bytes [`Stream::new`] allocates.
    pub fn bytes(code: &Code, bits: u32) -> usize {
        let length = 1usize << bits.clamp(LEAST_BITS, MOST_BITS);
        2 * length * size_of::<f32>()
            + length * size_of::<Complex>()
            + Memory::bytes(code)
            + (code.registers() + code.inputs() + 2) * SPAN * size_of::<f32>()
    }

    /// Silence, and the code's memory forgotten.
    pub fn forget(&mut self, code: &Code) {
        self.heard.fill(0.0);
        self.added.fill(0.0);
        self.since = 0;
        self.memory.forget(code);
    }

    /// One sample in, one out, a window late; `held` the module's inputs as the code hears them
    /// for a window that ends here.
    #[inline]
    pub fn next(&mut self, x: f32, code: &Code, transforms: &Transforms, held: &[f32], rate: f32) -> f32 {
        let length = transforms.length;
        let y = self.added[self.at];
        self.added[self.at] = 0.0;
        self.heard[self.at] = x;
        self.at += 1;
        if self.at == length {
            self.at = 0;
        }
        self.since += 1;
        if self.since >= transforms.hop {
            self.since = 0;
            self.window(code, transforms, held, rate);
        }
        y
    }

    /// The window that ends now, through the code and added up.
    fn window(&mut self, code: &Code, transforms: &Transforms, held: &[f32], rate: f32) {
        let length = transforms.length;
        let bins = transforms.bins();
        // `at` is the oldest sample now.
        for i in 0..length {
            let place = (self.at + i) % length;
            self.frame[i] = Complex::new(self.heard[place] * transforms.window[i], 0.0);
        }
        transforms.forward.run(&mut self.frame);
        let norm = 4.0 / length as f32;
        let sizes = self.memory.array_mut(code, 0);
        for (k, size) in sizes.iter_mut().enumerate().take(bins) {
            *size = self.frame[k].abs() * norm;
        }
        let phases = self.memory.array_mut(code, 1);
        for (k, phase) in phases.iter_mut().enumerate().take(bins) {
            *phase = libm::atan2f(self.frame[k].im, self.frame[k].re);
        }
        let held_count = code.inputs() - 4;
        let mut from = 0;
        while from < bins {
            let n = (bins - from).min(SPAN);
            for (input, value) in held.iter().enumerate().take(held_count) {
                self.ins[input * SPAN..input * SPAN + n].fill(*value);
            }
            for j in 0..n {
                let k = from + j;
                let bin = self.frame[k];
                self.ins[held_count * SPAN + j] = k as f32;
                self.ins[(held_count + 1) * SPAN + j] = k as f32 * rate / length as f32;
                self.ins[(held_count + 2) * SPAN + j] = bin.abs() * norm;
                self.ins[(held_count + 3) * SPAN + j] = libm::atan2f(bin.im, bin.re);
            }
            {
                let mut ins: [&[f32]; MOST_INPUTS] = [&[]; MOST_INPUTS];
                for (input, place) in ins.iter_mut().enumerate().take(code.inputs()) {
                    *place = &self.ins[input * SPAN..input * SPAN + n];
                }
                let (size, phase) = self.outs.split_at_mut(SPAN);
                code.run(
                    &ins[..code.inputs()],
                    &mut [&mut size[..n], &mut phase[..n]],
                    n,
                    rate,
                    &mut self.memory,
                    &mut self.registers,
                );
            }
            for j in 0..n {
                let (size, phase) = (self.outs[j] / norm, self.outs[SPAN + j]);
                self.frame[from + j] = Complex::new(size * libm::cosf(phase), size * libm::sinf(phase));
            }
            from += n;
        }
        // The bins above half the window the conjugates of those below; the two at its ends real.
        let half = length / 2;
        self.frame[0].im = 0.0;
        self.frame[half].im = 0.0;
        for k in 1..half {
            self.frame[length - k] = self.frame[k].conj();
        }
        transforms.inverse.run(&mut self.frame);
        for i in 0..length {
            let place = (self.at + i) % length;
            self.added[place] += self.frame[i].re * transforms.window[i] * transforms.scale;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code::{Op, State};

    /// Code that gives each bin back as it came, its inputs a bin's number, frequency, size, and
    /// phase, and its arrays the window's sizes and phases.
    fn untouched(bins: usize) -> Code {
        Code::with_arrays(
            vec![Op::Input(2), Op::Input(3)],
            vec![0, 0, 0, 0],
            vec![State { history: 1, from: 0 }, State { history: 1, from: 1 }],
            vec![0, 1],
            vec![vec![0.0; bins], vec![0.0; bins]],
        )
        .unwrap()
    }

    #[test]
    fn with_nothing_changed_the_sound_comes_out_as_it_went_in_a_window_late() {
        for (bits, overlap) in [(8, 4), (9, 8), (10, 16)] {
            let transforms = Transforms::new(bits, overlap);
            let code = untouched(transforms.bins());
            let mut stream = Stream::new(&code, &transforms);
            let x: Vec<f32> =
                (0..6000).map(|k| libm::sinf(k as f32 * 0.05) * 0.7 + libm::sinf(k as f32 * 0.31) * 0.2).collect();
            let y: Vec<f32> = x.iter().map(|&x| stream.next(x, &code, &transforms, &[], 48_000.0)).collect();
            let late = transforms.latency();
            // Once the first windows have filled in.
            for k in 2 * late..x.len() {
                assert!(
                    (y[k] - x[k - late]).abs() < 1e-4,
                    "{bits} bits, overlap {overlap}, at {k}: {} and {}",
                    y[k],
                    x[k - late]
                );
            }
        }
    }

    /// A survey: what a sample costs through a spectrum giving every bin back, and the longest a
    /// single sample took, the one whose window is done.
    /// `cargo test -p calmsynth-dsp --release survey_spectrum -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn survey_spectrum_cost() {
        use std::time::Instant;
        for (bits, overlap) in [(9, 4), (11, 4), (11, 16), (13, 4), (15, 4)] {
            let transforms = Transforms::new(bits, overlap);
            let code = untouched(transforms.bins());
            let mut stream = Stream::new(&code, &transforms);
            let samples = 1 << 18;
            let (mut sum, mut longest) = (0.0f32, 0u128);
            let started = Instant::now();
            for k in 0..samples {
                let one = Instant::now();
                sum += stream.next(std::hint::black_box((k % 97) as f32 / 97.0), &code, &transforms, &[], 48_000.0);
                longest = longest.max(one.elapsed().as_nanos());
            }
            let each = started.elapsed().as_nanos() as f64 / samples as f64;
            println!(
                "window {} overlap {overlap}: {each:.1} ns a sample, longest {:.3} ms ({sum})",
                1 << bits,
                longest as f64 / 1e6
            );
        }
    }

    #[test]
    fn a_sine_reads_its_amplitude_at_its_bin() {
        let transforms = Transforms::new(10, 4);
        // Give out nothing, but keep the window's sizes: bin 64 of 1024 is a sine of 64 cycles a
        // window.
        let code = Code::with_arrays(
            vec![Op::Number(0.0)],
            vec![0, 0, 0, 0],
            vec![State { history: 1, from: 0 }, State { history: 1, from: 0 }],
            vec![0, 1],
            vec![vec![0.0; transforms.bins()], vec![0.0; transforms.bins()]],
        )
        .unwrap();
        let mut stream = Stream::new(&code, &transforms);
        for k in 0..4096 {
            let x = 0.5 * libm::sinf(std::f32::consts::TAU * 64.0 * k as f32 / 1024.0);
            stream.next(x, &code, &transforms, &[], 48_000.0);
        }
        let sizes = stream.memory.array(&code, 0);
        assert!((sizes[64] - 0.5).abs() < 1e-3, "{}", sizes[64]);
        assert!(sizes[200] < 1e-4);
    }
}

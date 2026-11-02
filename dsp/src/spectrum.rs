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
//! nothing changed the sound comes out as it went in, N + H samples late.
//!
//! Before each window's bins, the code's first two arrays are its sizes and its phases, whole,
//! so that a bin may hear those above it as well as those below. A window's work is spread over
//! the hop after it ([`Stream`]), so the sound comes out N + H samples late; nothing is
//! allocated once a stream is made.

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

    /// How many samples late the sound comes out: a window and a hop.
    pub fn latency(&self) -> usize {
        self.length + self.hop
    }

    /// The same, for a window of 2 to the `bits` samples and an overlap of `overlap`.
    pub fn latency_of(bits: u32, overlap: usize) -> usize {
        let length = 1usize << bits.clamp(LEAST_BITS, MOST_BITS);
        length + length / overlap.clamp(4, length / 4)
    }

    /// How many bins the code is handed each window: N / 2 + 1.
    pub fn bins(&self) -> usize {
        self.length / 2 + 1
    }
}

/// The most butterflies of a transform's stage, or samples of its first pass, bins read, or
/// samples added up, in one share of a window's work.
const A_SHARE: usize = 512;

/// One stream of sound through a spectrum's code: what it has heard of the last window, what is
/// still to be added up, the window being worked on, and the code's own memory.
///
/// When a hop ends, the window is copied out, weighed, and its work begun; the work is then
/// spread over the hop after it, a share at each sample, so that no one sample, and no host
/// block, has all of it: the forward transform a pass at a time, the window's bins read, the
/// code over a span of bins at a time, the bins above half the window made, the inverse
/// transform a pass at a time, and the adding up in pieces. The window lands a hop after it was
/// taken, so the sound comes out a window and a hop late. What it does depends only on how many
/// samples have gone, never on how they were handed to it.
pub struct Stream {
    heard: Box<[f32]>,
    /// What is still to be added up, a window and a hop of it.
    added: Box<[f32]>,
    /// Where the next sample goes in what is heard, where the next comes from in what is added,
    /// and how many have come since the last window.
    heard_at: usize,
    added_at: usize,
    since: usize,
    frame: Box<[Complex]>,
    /// The window being worked on: how many of its shares are done, how many samples since it
    /// was taken, where in what is added it lands, and the module's inputs as they were.
    working: bool,
    done: usize,
    elapsed: usize,
    lands: usize,
    held: Box<[f32]>,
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
    pub fn new(code: &Code, transforms: &Transforms, seed: u64) -> Self {
        let length = transforms.length;
        Self {
            heard: vec![0.0; length].into(),
            added: vec![0.0; length + transforms.hop].into(),
            heard_at: 0,
            added_at: 0,
            since: 0,
            frame: vec![Complex::ZERO; length].into(),
            working: false,
            done: 0,
            elapsed: 0,
            lands: 0,
            held: vec![0.0; code.inputs().saturating_sub(4)].into(),
            memory: Memory::new(code).seeded(seed),
            registers: vec![0.0; code.registers() * SPAN].into(),
            ins: vec![0.0; code.inputs() * SPAN].into(),
            outs: vec![0.0; 2 * SPAN].into(),
        }
    }

    /// How many bytes [`Stream::new`] allocates for a window of 2 to the `bits` samples and an
    /// overlap of `overlap`.
    pub fn bytes(code: &Code, bits: u32, overlap: usize) -> usize {
        let transforms_length = 1usize << bits.clamp(LEAST_BITS, MOST_BITS);
        let hop = transforms_length / overlap.clamp(4, transforms_length / 4);
        (2 * transforms_length + hop) * size_of::<f32>()
            + transforms_length * size_of::<Complex>()
            + code.inputs().saturating_sub(4) * size_of::<f32>()
            + Memory::bytes(code)
            + (code.registers() + code.inputs() + 2) * SPAN * size_of::<f32>()
    }

    /// Silence, and the code's memory forgotten.
    pub fn forget(&mut self, code: &Code) {
        self.heard.fill(0.0);
        self.added.fill(0.0);
        self.since = 0;
        self.working = false;
        self.memory.forget(code);
    }

    /// How many shares a window's work is: each of the forward transform's passes in pieces of
    /// [`A_SHARE`], the bins read in such pieces, a share for each span of bins the code runs
    /// over, the bins made whole, the inverse's passes in pieces, and the adding up in pieces.
    fn shares(code: &Code, transforms: &Transforms) -> usize {
        let _ = code;
        let (passes, pieces) = Self::pieces(transforms);
        2 * passes * pieces + transforms.bins().div_ceil(A_SHARE) + transforms.bins().div_ceil(SPAN) + 1 + pieces
    }

    /// How many passes a transform has, and how many pieces each is done in.
    fn pieces(transforms: &Transforms) -> (usize, usize) {
        (transforms.forward.passes(), (transforms.length / 2).div_ceil(A_SHARE))
    }

    /// One sample in, one out, a window and a hop late; `held` the module's inputs as the code
    /// hears them, kept for a window that ends here.
    #[inline]
    pub fn next(&mut self, x: f32, code: &Code, transforms: &Transforms, held: &[f32], rate: f32) -> f32 {
        let length = transforms.length;
        let y = self.added[self.added_at];
        self.added[self.added_at] = 0.0;
        self.added_at += 1;
        if self.added_at == self.added.len() {
            self.added_at = 0;
        }
        self.heard[self.heard_at] = x;
        self.heard_at += 1;
        if self.heard_at == length {
            self.heard_at = 0;
        }
        // A share of the window being worked on, as many as the samples since it was taken ask.
        if self.working {
            self.elapsed += 1;
            let shares = Self::shares(code, transforms);
            let due = (self.elapsed * shares).div_ceil(transforms.hop).min(shares);
            while self.done < due {
                self.share(self.done, code, transforms, rate);
                self.done += 1;
            }
            self.working = self.done < shares;
        }
        self.since += 1;
        if self.since >= transforms.hop {
            self.since = 0;
            self.take(code, transforms, held);
        }
        y
    }

    /// The window that ends now taken, weighed, and its work begun; one still worked on is
    /// finished first, which a hop always leaves time for.
    fn take(&mut self, code: &Code, transforms: &Transforms, held: &[f32]) {
        if self.working {
            let shares = Self::shares(code, transforms);
            while self.done < shares {
                self.share(self.done, code, transforms, 0.0);
                self.done += 1;
            }
        }
        let length = transforms.length;
        // `heard_at` is the oldest sample now.
        for i in 0..length {
            let place = (self.heard_at + i) % length;
            self.frame[i] = Complex::new(self.heard[place] * transforms.window[i], 0.0);
        }
        let count = self.held.len().min(held.len());
        self.held[..count].copy_from_slice(&held[..count]);
        // It lands a hop after the next sample out.
        self.lands = (self.added_at + transforms.hop) % self.added.len();
        self.working = true;
        self.done = 0;
        self.elapsed = 0;
    }

    /// Share `share` of the window's work.
    fn share(&mut self, share: usize, code: &Code, transforms: &Transforms, rate: f32) {
        let length = transforms.length;
        let bins = transforms.bins();
        let (passes, pieces) = Self::pieces(transforms);
        let spans = bins.div_ceil(SPAN);
        let reads = bins.div_ceil(A_SHARE);
        let norm = 4.0 / length as f32;
        // Piece `piece` of pass `pass`: of the first pass, its share of the samples; of a stage,
        // its share of the butterflies.
        let part = |pass: usize, piece: usize| {
            let whole = if pass == 0 { length } else { length / 2 };
            (piece * whole / pieces, (piece + 1) * whole / pieces)
        };
        if share < passes * pieces {
            let (pass, piece) = (share / pieces, share % pieces);
            let (from, to) = part(pass, piece);
            transforms.forward.pass_part(&mut self.frame, pass, from, to);
            return;
        }
        let share = share - passes * pieces;
        if share < reads {
            let (from, to) = (share * A_SHARE, ((share + 1) * A_SHARE).min(bins));
            let sizes = self.memory.array_mut(code, 0);
            for k in from..to {
                sizes[k] = self.frame[k].abs() * norm;
            }
            let phases = self.memory.array_mut(code, 1);
            for k in from..to {
                phases[k] = libm::atan2f(self.frame[k].im, self.frame[k].re);
            }
            return;
        }
        let share = share - reads;
        if share < spans {
            self.bins(share * SPAN, code, transforms, rate);
            return;
        }
        let share = share - spans;
        if share == 0 {
            // The bins above half the window the conjugates of those below; the two at its ends
            // real.
            let half = length / 2;
            self.frame[0].im = 0.0;
            self.frame[half].im = 0.0;
            for k in 1..half {
                self.frame[length - k] = self.frame[k].conj();
            }
            return;
        }
        let share = share - 1;
        if share < passes * pieces {
            let (pass, piece) = (share / pieces, share % pieces);
            let (from, to) = part(pass, piece);
            transforms.inverse.pass_part(&mut self.frame, pass, from, to);
            return;
        }
        let piece = share - passes * pieces;
        let (from, to) = (piece * length / pieces, (piece + 1) * length / pieces);
        let ring = self.added.len();
        for i in from..to {
            let place = (self.lands + i) % ring;
            self.added[place] += self.frame[i].re * transforms.window[i] * transforms.scale;
        }
    }

    /// The code over the span of bins from `from`.
    fn bins(&mut self, from: usize, code: &Code, transforms: &Transforms, rate: f32) {
        let length = transforms.length;
        let norm = 4.0 / length as f32;
        let n = (transforms.bins() - from).min(SPAN);
        let held_count = code.inputs() - 4;
        for (input, value) in self.held.iter().enumerate().take(held_count) {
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
            let mut stream = Stream::new(&code, &transforms, 0);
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

    /// A survey: what a sample costs through a spectrum giving every bin back, and what a block
    /// of 128 samples, as a host might ask for, takes at its median, at the 99.9th percentile,
    /// and at its longest, the blocks a window is taken in among them.
    /// `cargo test -p calmsynth-dsp --release survey_spectrum -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn survey_spectrum_cost() {
        use std::time::Instant;
        for (bits, overlap) in [(9, 4), (11, 4), (11, 16), (13, 4), (15, 4)] {
            let transforms = Transforms::new(bits, overlap);
            let code = untouched(transforms.bins());
            let mut stream = Stream::new(&code, &transforms, 0);
            let blocks = 4096;
            let mut sum = 0.0f32;
            let mut times = Vec::with_capacity(blocks);
            for block in 0..blocks {
                let started = Instant::now();
                for k in 0..128 {
                    let x = ((block * 128 + k) % 97) as f32 / 97.0;
                    sum += stream.next(std::hint::black_box(x), &code, &transforms, &[], 48_000.0);
                }
                times.push(started.elapsed().as_nanos() as f64);
            }
            let each = times.iter().sum::<f64>() / (blocks * 128) as f64;
            times.sort_by(f64::total_cmp);
            let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize] / 1e3;
            println!(
                "window {} overlap {overlap}: {each:.1} ns a sample; a block of 128 {:.1} us at the median, {:.1} at 99.9 percent, {:.1} at the longest ({sum})",
                1 << bits,
                at(0.5),
                at(0.999),
                at(1.0)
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
        let mut stream = Stream::new(&code, &transforms, 0);
        for k in 0..4096 {
            let x = 0.5 * libm::sinf(std::f32::consts::TAU * 64.0 * k as f32 / 1024.0);
            stream.next(x, &code, &transforms, &[], 48_000.0);
        }
        let sizes = stream.memory.array(&code, 0);
        assert!((sizes[64] - 0.5).abs() < 1e-3, "{}", sizes[64]);
        assert!(sizes[200] < 1e-4);
    }
}

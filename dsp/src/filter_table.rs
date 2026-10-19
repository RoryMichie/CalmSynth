//! The filter table: a wavetable read as a filter (Rory and Claude, 19 October 2026, after
//! Kilohearts' Filter Table). A frame's harmonics are a response: harmonic h is the gain at
//! h * cutoff / H, H the harmonic the cutoff names (24 as Kilohearts have it), amplitude 1 being
//! 0 dB. The response becomes an impulse response of [`KERNEL`] taps, which a partitioned
//! convolution plays.
//!
//! Between frames the response moves in dB, so a notch fills in gradually rather than jumping.
//! The resonance scales the dB, peaks and notches together: 0 flat, 1 as drawn, 2 twice as deep,
//! -1 turned over. How the response becomes taps is the phase:
//!
//! ```text
//! minimum    the cepstrum's: c = IFFT(ln |H|), folded (c[0], 2 c[n], c[N/2], then nothing),
//!            H = exp(FFT(c)); everything as early as it can be, no latency, as analog
//! linear     |H| e^(-i 2 pi f D), D = KERNEL / 2, under a Hann window; symmetric, every
//!            frequency D late, which the host makes up
//! original   as linear, each frequency turned by its harmonic's own phase in the frame
//! raw        the frame's wave itself, one cycle stretched so that harmonic H falls at the
//!            cutoff, 2 / length a sample so a harmonic's amplitude is its gain; cut off past
//!            KERNEL taps; no resonance
//! ```
//!
//! The responses are designed on a transform of [`SIZE`]: bin k at f = k rate / SIZE reads the
//! frame at harmonic f H / cutoff, between harmonics in a straight line in dB, below the first
//! as the first and above the 1023rd as the 1023rd ([`LAST`]). The 1024th is left out: at half
//! the frame it can only be a cosine, so a table drawn in sines, as harmonic formulas are, has
//! nothing there, and a high pass read to it would fall silent above it.
//!
//! The convolution is uniformly partitioned (Wefers 2015): blocks of [`BLOCK`], transforms of
//! twice that, [`KERNEL`] / BLOCK partitions over a frequency-domain delay line, the two sides
//! through one complex transform as dsp/src/convolve.rs does it, each with its own kernel. It is
//! a block late. A new kernel is crossfaded in over [`FADE_BLOCKS`] blocks, both kernels heard
//! together meanwhile, so the response moves without a step; another is taken only once the
//! fade is done.

use crate::fft::{Complex, ComplexFft, Direction};
use crate::wavetable::{BINS, FRAME, MOST_HARMONICS, Wavetable};

/// The impulse response's length.
pub const KERNEL: usize = 2048;
/// The transform the responses are designed on.
pub const SIZE: usize = 4096;
const SIZE_BITS: u32 = 12;
/// The convolution's block, which it is late by.
pub const BLOCK: usize = 32;
const BLOCK_BITS: u32 = 5;
const PARTS: usize = KERNEL / BLOCK;
/// Bins of a block's transform kept, 0 to BLOCK.
const HALF: usize = BLOCK + 1;
/// Blocks a new kernel takes to come in, and so the most often one is taken: 256 samples.
pub const FADE_BLOCKS: usize = 8;
/// The quietest a response goes, in dB.
pub const FLOOR: f32 = -120.0;
/// The highest harmonic a response is read to.
pub const LAST: usize = MOST_HARMONICS - 1;

/// How a response becomes taps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Minimum,
    Linear,
    Original,
    Raw,
}

impl Phase {
    /// Samples the filtered sound is late: a block, and half the kernel where it is symmetric.
    pub fn latency(self) -> usize {
        match self {
            Phase::Minimum | Phase::Raw => BLOCK,
            Phase::Linear | Phase::Original => BLOCK + KERNEL / 2,
        }
    }
}

/// Where a kernel is drawn from: the table, where in it, the cutoff in hertz, the harmonic at
/// the cutoff, and the resonance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asked {
    pub position: f32,
    pub cutoff: f32,
    pub reference: f32,
    pub resonance: f32,
}

impl Asked {
    pub fn bits(&self) -> [u32; 4] {
        [self.position.to_bits(), self.cutoff.to_bits(), self.reference.to_bits(), self.resonance.to_bits()]
    }
}

/// A table's frames as responses, worked out once when the table is set: each harmonic's level
/// in dB and its phase in radians, frame by harmonic, harmonic 0 unused; and each frame's
/// voicing, its DC, the mean of its wave, held from 0 to 1, which an import of a recording writes
/// there and a response does not use.
pub struct Responses {
    frames: usize,
    levels: Box<[f32]>,
    phases: Box<[f32]>,
    voiced: Box<[f32]>,
}

impl std::fmt::Debug for Responses {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Responses of {} frames", self.frames)
    }
}

impl Responses {
    pub fn new(table: &Wavetable) -> Self {
        let frames = table.frames();
        let (mut levels, mut phases) =
            (vec![0.0; frames * (MOST_HARMONICS + 1)], vec![0.0; frames * (MOST_HARMONICS + 1)]);
        for frame in 0..frames {
            let spectrum = table.spectrum(frame);
            for h in 1..=MOST_HARMONICS {
                let bin = spectrum[h];
                levels[frame * (MOST_HARMONICS + 1) + h] =
                    20.0 * libm::log10f((bin.abs() / (FRAME / 2) as f32).max(1e-6));
                // A bin is -i (N / 2) a e^(i 2 pi p): its angle less a quarter turn back is 2 pi p.
                phases[frame * (MOST_HARMONICS + 1) + h] = libm::atan2f(bin.im, bin.re) + core::f32::consts::FRAC_PI_2;
            }
        }
        let voiced = (0..frames).map(|frame| (table.spectrum(frame)[0].re / FRAME as f32).clamp(0.0, 1.0)).collect();
        Self { frames, levels: levels.into_boxed_slice(), phases: phases.into_boxed_slice(), voiced }
    }

    /// The voicing at `position`, from 0 at the first frame to 1 at the last, between frames in
    /// a straight line.
    #[inline]
    pub fn voiced_at(&self, position: f32) -> f32 {
        let last = self.frames - 1;
        let at = if position.is_nan() { 0.0 } else { position.clamp(0.0, 1.0) } * last as f32;
        let below = (at as usize).min(last);
        let above = (below + 1).min(last);
        self.voiced[below] + (self.voiced[above] - self.voiced[below]) * (at - below as f32)
    }

    fn levels(&self, frame: usize) -> &[f32] {
        &self.levels[frame * (MOST_HARMONICS + 1)..(frame + 1) * (MOST_HARMONICS + 1)]
    }

    fn phases(&self, frame: usize) -> &[f32] {
        &self.phases[frame * (MOST_HARMONICS + 1)..(frame + 1) * (MOST_HARMONICS + 1)]
    }
}

/// Bytes a transform of `bits` takes.
fn fft_memory(bits: u32) -> usize {
    let length = 1usize << bits;
    (length / 2) * size_of::<Complex>() + length * size_of::<u32>()
}

/// What makes kernels: transforms and room to work, made once.
pub struct Designer {
    forward: ComplexFft,
    inverse: ComplexFft,
    frame_inverse: ComplexFft,
    work: Box<[Complex]>,
    /// The frame's levels in dB and its phases in radians, by harmonic, 0 unused.
    levels: Box<[f32]>,
    phases: Box<[f32]>,
    spectrum: Box<[Complex]>,
}

impl Default for Designer {
    fn default() -> Self {
        Self::new()
    }
}

impl Designer {
    pub fn new() -> Self {
        Self {
            forward: ComplexFft::new(SIZE_BITS, Direction::Forward),
            inverse: ComplexFft::new(SIZE_BITS, Direction::Inverse),
            frame_inverse: ComplexFft::new(crate::wavetable::FRAME_BITS, Direction::Inverse),
            work: vec![Complex::ZERO; SIZE].into_boxed_slice(),
            levels: vec![0.0; MOST_HARMONICS + 1].into_boxed_slice(),
            phases: vec![0.0; MOST_HARMONICS + 1].into_boxed_slice(),
            spectrum: vec![Complex::ZERO; BINS].into_boxed_slice(),
        }
    }

    /// Bytes one takes.
    pub fn memory() -> usize {
        fft_memory(SIZE_BITS) * 2
            + fft_memory(crate::wavetable::FRAME_BITS)
            + SIZE * size_of::<Complex>()
            + 2 * (MOST_HARMONICS + 1) * size_of::<f32>()
            + BINS * size_of::<Complex>()
    }

    /// The kernel for `asked` of `table`, whose frames as responses are `responses`, by
    /// `phase` at `rate`, into `kernel`, [`KERNEL`] taps.
    pub fn design(
        &mut self,
        table: &Wavetable,
        responses: &Responses,
        asked: Asked,
        phase: Phase,
        rate: f32,
        kernel: &mut [f32],
    ) {
        let position = if asked.position.is_nan() { 0.0 } else { asked.position.clamp(0.0, 1.0) };
        let cutoff = if asked.cutoff.is_nan() { 1000.0 } else { asked.cutoff.clamp(1.0, rate) };
        let reference = if asked.reference.is_nan() { 24.0 } else { asked.reference.clamp(1.0, MOST_HARMONICS as f32) };
        if phase == Phase::Raw {
            self.raw(table, position, cutoff, reference, rate, kernel);
            return;
        }
        let resonance = if asked.resonance.is_nan() { 1.0 } else { asked.resonance.clamp(-4.0, 4.0) };
        self.read_levels(responses, position, resonance);
        // Each bin's level, read from the frame at its harmonic.
        let per_bin = rate / SIZE as f32 * reference / cutoff;
        let level = |levels: &[f32], k: usize| {
            let h = k as f32 * per_bin;
            if h <= 1.0 {
                return levels[1];
            }
            if h >= LAST as f32 {
                return levels[LAST];
            }
            let below = h as usize;
            let t = h - below as f32;
            levels[below] + (levels[below + 1] - levels[below]) * t
        };
        let gain = |db: f32| libm::expf(core::f32::consts::LN_10 / 20.0 * db.max(FLOOR));
        let half = SIZE / 2;
        match phase {
            Phase::Minimum => {
                for k in 0..=half {
                    let ln = core::f32::consts::LN_10 / 20.0 * level(&self.levels, k).max(FLOOR);
                    self.work[k] = Complex::new(ln, 0.0);
                    if k > 0 && k < half {
                        self.work[SIZE - k] = Complex::new(ln, 0.0);
                    }
                }
                self.inverse.run(&mut self.work);
                // The cepstrum, folded onto the causal side.
                let scale = 1.0 / SIZE as f32;
                for n in 0..SIZE {
                    let c = self.work[n].re * scale;
                    self.work[n] = match n {
                        0 => Complex::new(c, 0.0),
                        n if n < half => Complex::new(2.0 * c, 0.0),
                        n if n == half => Complex::new(c, 0.0),
                        _ => Complex::ZERO,
                    };
                }
                self.forward.run(&mut self.work);
                // The kernel is real, so the top half is the bottom's mirror.
                for k in 0..=half {
                    let bin = self.work[k];
                    let magnitude = libm::expf(bin.re);
                    self.work[k] = Complex::new(magnitude * libm::cosf(bin.im), magnitude * libm::sinf(bin.im));
                }
                for k in 1..half {
                    self.work[SIZE - k] = self.work[k].conj();
                }
                self.inverse.run(&mut self.work);
                // Its tail faded over the last eighth, where little is left.
                let fade = KERNEL / 8;
                for (n, tap) in kernel.iter_mut().enumerate().take(KERNEL) {
                    let tail = if n + fade >= KERNEL {
                        let t = (KERNEL - n) as f32 / fade as f32;
                        0.5 - 0.5 * libm::cosf(core::f32::consts::PI * t)
                    } else {
                        1.0
                    };
                    *tap = self.work[n].re * scale * tail;
                }
            }
            Phase::Linear | Phase::Original => {
                // Half the kernel late: e^(-i 2 pi k (KERNEL / 2) / SIZE) is a quarter turn back a
                // bin, 1, -i, -1, i over and over.
                const TURNS: [Complex; 4] =
                    [Complex::new(1.0, 0.0), Complex::new(0.0, -1.0), Complex::new(-1.0, 0.0), Complex::new(0.0, 1.0)];
                const { assert!(SIZE == 2 * KERNEL, "half the kernel is a quarter of the transform") };
                for k in 0..=half {
                    let magnitude = gain(level(&self.levels, k));
                    let late = TURNS[k % 4].scale(magnitude);
                    let mut bin = if phase == Phase::Original {
                        let turned = self.phases[((k as f32 * per_bin).round() as usize).clamp(1, LAST)];
                        late * Complex::new(libm::cosf(turned), libm::sinf(turned))
                    } else {
                        late
                    };
                    if k == 0 || k == half {
                        bin = Complex::new(bin.re, 0.0);
                    }
                    self.work[k] = bin;
                    if k > 0 && k < half {
                        self.work[SIZE - k] = bin.conj();
                    }
                }
                self.inverse.run(&mut self.work);
                let scale = 1.0 / SIZE as f32;
                for (n, tap) in kernel.iter_mut().enumerate().take(KERNEL) {
                    let window = 0.5 - 0.5 * libm::cosf(core::f32::consts::TAU * n as f32 / KERNEL as f32);
                    *tap = self.work[n].re * scale * window;
                }
            }
            Phase::Raw => unreachable!("done above"),
        }
    }

    /// Each harmonic's level in dB at `position`, between the frames either side in a straight
    /// line in dB, times the resonance; and the phases of the nearer frame.
    fn read_levels(&mut self, responses: &Responses, position: f32, resonance: f32) {
        let last = responses.frames - 1;
        let at = position * last as f32;
        let below = (at as usize).min(last);
        let above = (below + 1).min(last);
        let t = at - below as f32;
        let (from, to) = (responses.levels(below), responses.levels(above));
        for h in 1..=MOST_HARMONICS {
            let level = from[h] + (to[h] - from[h]) * t;
            self.levels[h] = (level * resonance).max(FLOOR);
        }
        self.phases.copy_from_slice(responses.phases(if t < 0.5 { below } else { above }));
    }

    /// The raw kernel: the frame's wave at `position`, a cycle of `reference rate / cutoff`
    /// samples.
    fn raw(&mut self, table: &Wavetable, position: f32, cutoff: f32, reference: f32, rate: f32, kernel: &mut [f32]) {
        table.spectrum_at(position, MOST_HARMONICS, &mut self.spectrum);
        // The DC is a frame's voicing, not part of its wave as a filter.
        self.spectrum[0] = Complex::ZERO;
        let wave = &mut self.work[..FRAME];
        for (k, bin) in self.spectrum.iter().enumerate() {
            wave[k] = *bin;
            if k > 0 && k < FRAME / 2 {
                wave[FRAME - k] = bin.conj();
            }
        }
        self.frame_inverse.run(wave);
        let cycle = (reference * rate / cutoff).max(2.0);
        let scale = 2.0 / cycle / FRAME as f32;
        let taps = (cycle as usize).min(KERNEL);
        let fade = 64.min(taps);
        for (n, tap) in kernel.iter_mut().enumerate().take(KERNEL) {
            if n >= taps {
                *tap = 0.0;
                continue;
            }
            let place = n as f32 * FRAME as f32 / cycle;
            let i = (place as usize).min(FRAME - 1);
            let t = place - i as f32;
            let sample = wave[i].re + (wave[(i + 1) % FRAME].re - wave[i].re) * t;
            // Cut off past the kernel: faded over its last 64 taps where the cycle is longer.
            let tail = if cycle as usize > KERNEL && n + fade >= taps { (taps - n) as f32 / fade as f32 } else { 1.0 };
            *tap = sample * scale * tail;
        }
    }
}

/// The convolution, both sides, a block late, crossfading to a new kernel.
pub struct Convolver {
    forward: ComplexFft,
    inverse: ComplexFft,
    work: Box<[Complex]>,
    /// The last two blocks in, a side each.
    input: [[f32; 2 * BLOCK]; 2],
    /// The blocks out, a side each, read as the next block goes in.
    output: [[f32; BLOCK]; 2],
    filled: usize,
    /// The spectra of the blocks in, newest at `head`: side by part by bin.
    delays: Box<[Complex]>,
    head: usize,
    /// Two kernels' partitions, side by part by bin each; `now` the one heard, and the other
    /// coming in while `fading` is above nothing.
    kernels: Box<[Complex]>,
    now: usize,
    fading: usize,
    /// A block's spectrum out of each kernel, a side each.
    sums: Box<[Complex]>,
}

impl Default for Convolver {
    fn default() -> Self {
        Self::new()
    }
}

impl Convolver {
    pub fn new() -> Self {
        Self {
            forward: ComplexFft::new(BLOCK_BITS + 1, Direction::Forward),
            inverse: ComplexFft::new(BLOCK_BITS + 1, Direction::Inverse),
            work: vec![Complex::ZERO; 2 * BLOCK].into_boxed_slice(),
            input: [[0.0; 2 * BLOCK]; 2],
            output: [[0.0; BLOCK]; 2],
            filled: 0,
            delays: vec![Complex::ZERO; 2 * PARTS * HALF].into_boxed_slice(),
            head: 0,
            kernels: vec![Complex::ZERO; 2 * 2 * PARTS * HALF].into_boxed_slice(),
            now: 0,
            fading: 0,
            sums: vec![Complex::ZERO; 2 * HALF].into_boxed_slice(),
        }
    }

    pub fn memory() -> usize {
        2 * fft_memory(BLOCK_BITS + 1)
            + 2 * BLOCK * size_of::<Complex>()
            + 2 * PARTS * HALF * size_of::<Complex>()
            + 4 * PARTS * HALF * size_of::<Complex>()
            + 2 * HALF * size_of::<Complex>()
    }

    /// Silence in and out, the kernels kept.
    pub fn clear(&mut self) {
        self.input = [[0.0; 2 * BLOCK]; 2];
        self.output = [[0.0; BLOCK]; 2];
        self.filled = 0;
        self.delays.fill(Complex::ZERO);
        if self.fading > 0 {
            self.now = 1 - self.now;
            self.fading = 0;
        }
    }

    /// Whether a new kernel can be taken now: between blocks, and no fade going on.
    pub fn ready(&self) -> bool {
        self.filled == 0 && self.fading == 0
    }

    /// Takes a kernel for each side, [`KERNEL`] taps: at once where `at_once`, as when nothing
    /// has been heard yet, or else crossfaded in over [`FADE_BLOCKS`] blocks.
    pub fn take(&mut self, left: &[f32], right: &[f32], at_once: bool) {
        let next = if at_once { self.now } else { 1 - self.now };
        for part in 0..PARTS {
            for n in 0..2 * BLOCK {
                self.work[n] = if n < BLOCK {
                    Complex::new(left[part * BLOCK + n], right[part * BLOCK + n])
                } else {
                    Complex::ZERO
                };
            }
            self.forward.run(&mut self.work);
            for k in 0..HALF {
                let (l, r) = split(&self.work, k);
                self.kernels[Self::kernel(next, 0, part, k)] = l;
                self.kernels[Self::kernel(next, 1, part, k)] = r;
            }
        }
        if !at_once {
            self.fading = FADE_BLOCKS;
        }
    }

    fn kernel(set: usize, side: usize, part: usize, bin: usize) -> usize {
        ((set * 2 + side) * PARTS + part) * HALF + bin
    }

    fn delay(side: usize, slot: usize, bin: usize) -> usize {
        (side * PARTS + slot) * HALF + bin
    }

    /// The next sample out, a block late, for `x` in.
    #[inline]
    pub fn next(&mut self, x: [f32; 2]) -> [f32; 2] {
        let out = [self.output[0][self.filled], self.output[1][self.filled]];
        self.input[0][BLOCK + self.filled] = x[0];
        self.input[1][BLOCK + self.filled] = x[1];
        self.filled += 1;
        if self.filled == BLOCK {
            self.block();
            self.filled = 0;
        }
        out
    }

    fn block(&mut self) {
        // The last two blocks in, both sides as one complex signal, into the newest slot.
        for n in 0..2 * BLOCK {
            self.work[n] = Complex::new(self.input[0][n], self.input[1][n]);
        }
        self.forward.run(&mut self.work);
        self.head = (self.head + PARTS - 1) % PARTS;
        for k in 0..HALF {
            let (l, r) = split(&self.work, k);
            self.delays[Self::delay(0, self.head, k)] = l;
            self.delays[Self::delay(1, self.head, k)] = r;
        }
        for side in 0..2 {
            self.input[side].copy_within(BLOCK.., 0);
        }
        let heard = self.now;
        self.convolve(heard);
        if self.fading == 0 {
            self.output_from_work(None);
            return;
        }
        // Both kernels, the new coming in by a straight line across the fade.
        let mut old = [[0.0f32; BLOCK]; 2];
        self.output_from_work(Some(&mut old));
        self.convolve(1 - heard);
        self.output_from_work(None);
        let done = FADE_BLOCKS - self.fading;
        for (new, old) in self.output.iter_mut().zip(&old) {
            for (n, (new, &old)) in new.iter_mut().zip(old).enumerate() {
                let share = (done * BLOCK + n + 1) as f32 / (FADE_BLOCKS * BLOCK) as f32;
                *new = old + (*new - old) * share;
            }
        }
        self.fading -= 1;
        if self.fading == 0 {
            self.now = 1 - self.now;
        }
    }

    /// The block's spectrum through kernel `set`, both sides as one complex spectrum, into the
    /// work, transformed back.
    fn convolve(&mut self, set: usize) {
        // Part by part over whole rows of bins, so the inner loop runs straight through memory.
        self.sums.fill(Complex::ZERO);
        for side in 0..2 {
            let sums = &mut self.sums[side * HALF..(side + 1) * HALF];
            for part in 0..PARTS {
                let slot = (self.head + part) % PARTS;
                let delays = &self.delays[Self::delay(side, slot, 0)..Self::delay(side, slot, 0) + HALF];
                let kernel = &self.kernels[Self::kernel(set, side, part, 0)..Self::kernel(set, side, part, 0) + HALF];
                for ((sum, &x), &h) in sums.iter_mut().zip(delays).zip(kernel) {
                    *sum = *sum + x * h;
                }
            }
        }
        let size = 2 * BLOCK;
        for k in 0..size {
            let (l, r) = if k < HALF {
                (self.sums[k], self.sums[HALF + k])
            } else {
                (self.sums[size - k].conj(), self.sums[HALF + size - k].conj())
            };
            self.work[k] = l + r.turned();
        }
        self.inverse.run(&mut self.work);
    }

    /// The work's last block, scaled, into `into` or the output.
    fn output_from_work(&mut self, into: Option<&mut [[f32; BLOCK]; 2]>) {
        let scale = 1.0 / (2 * BLOCK) as f32;
        let out = match into {
            Some(into) => into,
            None => &mut self.output,
        };
        let [left, right] = out;
        for ((l, r), z) in left.iter_mut().zip(right.iter_mut()).zip(&self.work[BLOCK..]) {
            (*l, *r) = (z.re * scale, z.im * scale);
        }
    }
}

/// The two real signals' spectra at bin `k` from the transform of one as the real part and the
/// other as the imaginary: L = (Z[k] + conj Z[N - k]) / 2, R = (Z[k] - conj Z[N - k]) / 2i.
#[inline(always)]
fn split(z: &[Complex], k: usize) -> (Complex, Complex) {
    let n = z.len();
    let (a, b) = (z[k], z[(n - k) % n].conj());
    let sum = (a + b).scale(0.5);
    let difference = (a - b).scale(0.5);
    // Divided by i: (x + i y) / i = y - i x.
    (sum, Complex::new(difference.im, -difference.re))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    #[test]
    fn the_convolution_is_the_kernel_a_block_late() {
        let mut convolver = Convolver::new();
        let left: Vec<f32> = (0..KERNEL).map(|n| ((n * 37) % 11) as f32 / 10.0 - 0.5).collect();
        let right: Vec<f32> = (0..KERNEL).map(|n| if n == 5 { 1.0 } else { 0.0 }).collect();
        convolver.take(&left, &right, true);
        let mut heard = Vec::new();
        for n in 0..KERNEL + 2 * BLOCK {
            heard.push(convolver.next(if n == 0 { [1.0, 1.0] } else { [0.0, 0.0] }));
        }
        for n in 0..KERNEL {
            assert!((heard[n + BLOCK][0] - left[n]).abs() < 1e-4, "left at {n}");
            assert!((heard[n + BLOCK][1] - right[n]).abs() < 1e-4, "right at {n}");
        }
    }

    #[test]
    fn a_new_kernel_comes_in_over_the_fade() {
        let mut convolver = Convolver::new();
        let mut one = vec![0.0; KERNEL];
        one[0] = 1.0;
        let mut two = vec![0.0; KERNEL];
        two[0] = 2.0;
        convolver.take(&one, &one, true);
        convolver.take(&two, &two, false);
        let heard: Vec<f32> = (0..(FADE_BLOCKS + 3) * BLOCK).map(|_| convolver.next([1.0, 1.0])[0]).collect();
        // A steady 1 through a gain going from 1 to 2 in a straight line, a block late.
        assert!((heard[BLOCK] - 1.0).abs() < 0.01, "{}", heard[BLOCK]);
        let middle = BLOCK + FADE_BLOCKS * BLOCK / 2;
        assert!((heard[middle] - 1.5).abs() < 0.01, "{}", heard[middle]);
        assert!((heard[heard.len() - 1] - 2.0).abs() < 1e-4, "{}", heard[heard.len() - 1]);
        assert!(convolver.ready());
    }

    /// A table of one frame, harmonic h at `amplitude(h)`.
    fn table(amplitude: impl Fn(usize) -> f32) -> Wavetable {
        Wavetable::from_harmonics(1, |_, h| amplitude(h))
    }

    /// The kernel's gain at `hertz`, in dB.
    fn gain_at(kernel: &[f32], hertz: f32) -> f32 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (n, &tap) in kernel.iter().enumerate() {
            let angle = -std::f64::consts::TAU * f64::from(hertz) * n as f64 / f64::from(RATE);
            re += f64::from(tap) * angle.cos();
            im += f64::from(tap) * angle.sin();
        }
        (10.0 * (re * re + im * im).log10()) as f32
    }

    fn low_pass() -> Wavetable {
        // A 24 dB Butterworth low pass at harmonic 24.
        table(|h| 1.0 / (1.0 + (h as f32 / 24.0).powi(8)).sqrt())
    }

    #[test]
    fn every_phase_but_raw_is_the_frame_at_its_harmonics() {
        let table = low_pass();
        let asked = Asked { position: 0.0, cutoff: 1000.0, reference: 24.0, resonance: 1.0 };
        for phase in [Phase::Minimum, Phase::Linear, Phase::Original] {
            let (mut designer, mut kernel) = (Designer::new(), vec![0.0; KERNEL]);
            designer.design(&table, &Responses::new(&table), asked, phase, RATE, &mut kernel);
            let pass = gain_at(&kernel, 250.0);
            let cut = gain_at(&kernel, 1000.0);
            let octave = gain_at(&kernel, 2000.0);
            assert!(pass.abs() < 0.5, "{phase:?} passes {pass}");
            assert!((cut + 3.0).abs() < 0.7, "{phase:?} at the cutoff {cut}");
            assert!((octave + 24.0).abs() < 1.5, "{phase:?} an octave up {octave}");
        }
    }

    #[test]
    fn the_resonance_scales_the_db() {
        let table = table(|h| if h > 20 && h < 28 { 4.0 } else { 1.0 });
        let (mut designer, mut kernel) = (Designer::new(), vec![0.0; KERNEL]);
        let asked = Asked { position: 0.0, cutoff: 1000.0, reference: 24.0, resonance: 2.0 };
        designer.design(&table, &Responses::new(&table), asked, Phase::Linear, RATE, &mut kernel);
        let peak = gain_at(&kernel, 1000.0);
        assert!((peak - 24.08).abs() < 1.0, "{peak}");
        designer.design(
            &table,
            &Responses::new(&table),
            Asked { resonance: -1.0, ..asked },
            Phase::Linear,
            RATE,
            &mut kernel,
        );
        let notch = gain_at(&kernel, 1000.0);
        assert!((notch + 12.04).abs() < 1.0, "{notch}");
        designer.design(
            &table,
            &Responses::new(&table),
            Asked { resonance: 0.0, ..asked },
            Phase::Linear,
            RATE,
            &mut kernel,
        );
        assert!(gain_at(&kernel, 1000.0).abs() < 0.1);
    }

    #[test]
    fn the_minimum_phase_comes_first_and_the_linear_in_the_middle() {
        let table = low_pass();
        let asked = Asked { position: 0.0, cutoff: 2000.0, reference: 24.0, resonance: 1.0 };
        let mut designer = Designer::new();
        let centre = |kernel: &[f32]| {
            let energy: f32 = kernel.iter().map(|t| t * t).sum();
            kernel.iter().enumerate().map(|(n, t)| n as f32 * t * t).sum::<f32>() / energy
        };
        let mut kernel = vec![0.0; KERNEL];
        designer.design(&table, &Responses::new(&table), asked, Phase::Minimum, RATE, &mut kernel);
        assert!(centre(&kernel) < 20.0, "{}", centre(&kernel));
        designer.design(&table, &Responses::new(&table), asked, Phase::Linear, RATE, &mut kernel);
        assert!((centre(&kernel) - 1024.0).abs() < 2.0, "{}", centre(&kernel));
    }

    #[test]
    fn the_voicing_is_each_frames_dc_between_frames_in_a_straight_line() {
        let frames: Vec<Vec<f32>> = [0.0f32, 1.0, 0.25].iter().map(|&dc| vec![dc; FRAME]).collect();
        let responses = Responses::new(&Wavetable::from_frames(&frames));
        assert!((responses.voiced_at(0.0) - 0.0).abs() < 1e-5);
        assert!((responses.voiced_at(0.25) - 0.5).abs() < 1e-5);
        assert!((responses.voiced_at(0.5) - 1.0).abs() < 1e-5);
        assert!((responses.voiced_at(1.0) - 0.25).abs() < 1e-5);
    }

    #[test]
    fn a_high_pass_at_a_low_cutoff_keeps_the_top() {
        // Harmonic 1024 is silent in a table drawn in sines; above it is the 1023rd.
        let table = table(|h| if h >= 24 { 1.0 } else { 0.001 });
        let (mut designer, mut kernel) = (Designer::new(), vec![0.0; KERNEL]);
        let asked = Asked { position: 0.0, cutoff: 200.0, reference: 24.0, resonance: 1.0 };
        designer.design(&table, &Responses::new(&table), asked, Phase::Linear, RATE, &mut kernel);
        let top = gain_at(&kernel, 15_000.0);
        assert!(top.abs() < 0.5, "{top}");
    }

    #[test]
    fn raw_plays_the_frame_stretched_to_the_cutoff() {
        // A sine at harmonic 24: a cycle of 24 rate / cutoff samples, peaking at its gain there.
        let table = table(|h| if h == 24 { 0.5 } else { 0.0 });
        let (mut designer, mut kernel) = (Designer::new(), vec![0.0; KERNEL]);
        let asked = Asked { position: 0.0, cutoff: 1000.0, reference: 24.0, resonance: 1.0 };
        designer.design(&table, &Responses::new(&table), asked, Phase::Raw, RATE, &mut kernel);
        let at = gain_at(&kernel, 1000.0);
        assert!((at - 20.0 * 0.5f32.log10()).abs() < 0.5, "{at}");
        assert!(kernel[1152..].iter().all(|&t| t == 0.0));
    }
}

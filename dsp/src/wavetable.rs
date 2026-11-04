//! Wavetables: frames of one cycle each, kept as spectra, from which a wave limited to so many
//! harmonics is built for playing.

use std::fmt;
use std::sync::{Arc, OnceLock};

use crate::fft::{Complex, RealInverse, forward_real};
use crate::oscillator::Phase;

/// How many samples a frame has, as a power of two.
pub const FRAME_BITS: u32 = 11;
/// How many samples a frame has: 2048, as in Vital and Serum.
pub const FRAME: usize = 1 << FRAME_BITS;
/// How many bins a frame's spectrum has, from nothing to half the frame: 1025.
pub const BINS: usize = FRAME / 2 + 1;
/// The most harmonics a wave can have.
pub const MOST_HARMONICS: usize = FRAME / 2;

/// A wavetable: one or more frames, each one cycle of a wave, kept as the spectrum of the cycle.
/// It is built once and never changes, and is shared by every module that plays it.
pub struct Wavetable {
    /// Frame by frame, bins 0 to [`MOST_HARMONICS`], as an unscaled forward transform gives them.
    spectra: Box<[Complex]>,
    frames: usize,
    /// Its mipmaps, made the first time something asks for them.
    mipmaps: OnceLock<Arc<Mipmaps>>,
    /// The length of the frames in the file it was read from, where it was read from one: what
    /// Surge's wavetable oscillator plays it at (calmsynth_dsp::surge::table).
    source_frame: Option<u32>,
}

impl fmt::Debug for Wavetable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Wavetable of {} frames", self.frames)
    }
}

impl Wavetable {
    /// A wavetable of the given frames, each [`FRAME`] samples of one cycle. There must be at
    /// least one.
    pub fn from_frames(frames: &[Vec<f32>]) -> Self {
        assert!(!frames.is_empty(), "a wavetable has at least one frame");
        let mut spectra = Vec::with_capacity(frames.len() * BINS);
        for frame in frames {
            assert_eq!(frame.len(), FRAME, "a frame is {FRAME} samples");
            spectra.extend(forward_real(frame));
        }
        Self { spectra: spectra.into_boxed_slice(), frames: frames.len(), mipmaps: OnceLock::new(), source_frame: None }
    }

    /// A wavetable of the given spectra, one to a frame, each [`BINS`] bins as an unscaled
    /// forward transform of [`FRAME`] samples gives them. There must be at least one.
    pub fn from_spectra(spectra: &[Vec<Complex>]) -> Self {
        assert!(!spectra.is_empty(), "a wavetable has at least one frame");
        let mut all = Vec::with_capacity(spectra.len() * BINS);
        for spectrum in spectra {
            assert_eq!(spectrum.len(), BINS, "a spectrum has {BINS} bins");
            all.extend_from_slice(spectrum);
        }
        Self { spectra: all.into_boxed_slice(), frames: spectra.len(), mipmaps: OnceLock::new(), source_frame: None }
    }

    /// A wavetable made of harmonics: frame f has, for each harmonic h from 1, the amplitude
    /// `amplitude(f, h)`, as a sine starting at its cycle's start.
    pub fn from_harmonics(frames: usize, amplitude: impl Fn(usize, usize) -> f32) -> Self {
        let made: Vec<Vec<f32>> = (0..frames)
            .map(|frame| {
                let mut spectrum = vec![Complex::ZERO; BINS];
                for (harmonic, bin) in spectrum.iter_mut().enumerate().skip(1) {
                    // A sine of amplitude a is the bin -i a N / 2.
                    let a = amplitude(frame, harmonic);
                    *bin = Complex::new(0.0, -a * FRAME as f32 / 2.0);
                }
                let mut samples = vec![0.0; FRAME];
                let mut scratch = vec![0.0; FRAME];
                RealInverse::new(FRAME_BITS).run(&spectrum, &mut samples, &mut scratch);
                samples
            })
            .collect();
        Self::from_frames(&made)
    }

    /// The table exactly as it is kept, for a patch to carry: the four bytes "cswt", the number
    /// of frames and of bins to a frame as unsigned 32-bit numbers, and then each bin's real and
    /// imaginary parts as 32-bit floats, all little-endian; then, where it was read from a file,
    /// the four bytes "srcf" and the file's frame length as an unsigned 32-bit number, which a
    /// reader from before 4 November 2026 passes over. [`Wavetable::from_saved`] reads it back to
    /// the bit.
    pub fn to_saved(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(20 + self.spectra.len() * 8);
        bytes.extend_from_slice(b"cswt");
        bytes.extend_from_slice(&(self.frames as u32).to_le_bytes());
        bytes.extend_from_slice(&(BINS as u32).to_le_bytes());
        for bin in &self.spectra {
            bytes.extend_from_slice(&bin.re.to_le_bytes());
            bytes.extend_from_slice(&bin.im.to_le_bytes());
        }
        if let Some(length) = self.source_frame {
            bytes.extend_from_slice(b"srcf");
            bytes.extend_from_slice(&length.to_le_bytes());
        }
        bytes
    }

    /// The length of the frames in the file it was read from, where it was read from one.
    pub fn source_frame(&self) -> Option<usize> {
        self.source_frame.map(|length| length as usize)
    }

    /// The same table, said to have been read from frames of `length` samples.
    pub fn with_source_frame(mut self, length: usize) -> Self {
        self.source_frame = Some(length as u32);
        self
    }

    /// A table as [`Wavetable::to_saved`] wrote it.
    pub fn from_saved(bytes: &[u8]) -> Result<Self, crate::files::LoadError> {
        use crate::files::LoadError;
        if bytes.get(..4) != Some(b"cswt") {
            return Err(LoadError::NotAWavetable);
        }
        let word = |at: usize| -> Result<usize, LoadError> {
            let b = bytes.get(at..at + 4).ok_or(LoadError::Truncated)?;
            Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        };
        let (frames, bins) = (word(4)?, word(8)?);
        if frames == 0 {
            return Err(LoadError::Empty);
        }
        if frames > crate::files::MOST_FRAMES {
            return Err(LoadError::TooManyFrames(frames));
        }
        if bins != BINS {
            return Err(LoadError::FrameLength(2 * (bins.max(1) - 1)));
        }
        let body = bytes.get(12..12 + frames * BINS * 8).ok_or(LoadError::Truncated)?;
        let float = |b: &[u8]| {
            let value = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            if value.is_finite() { value } else { 0.0 }
        };
        let spectra: Box<[Complex]> =
            body.chunks_exact(8).map(|b| Complex { re: float(&b[..4]), im: float(&b[4..]) }).collect();
        let after = 12 + frames * BINS * 8;
        let source_frame = match bytes.get(after..after + 8) {
            Some(tail) if &tail[..4] == b"srcf" => Some(u32::from_le_bytes([tail[4], tail[5], tail[6], tail[7]])),
            _ => None,
        };
        Ok(Self { spectra, frames, mipmaps: OnceLock::new(), source_frame })
    }

    pub fn frames(&self) -> usize {
        self.frames
    }

    /// How many bytes it takes, its mipmaps not counted.
    pub fn memory(&self) -> usize {
        size_of::<Self>() + self.spectra.len() * size_of::<Complex>()
    }

    /// Its mipmaps, made now if they have not been: off the audio thread, as making them
    /// allocates and takes an inverse transform for every frame and every level.
    pub fn mipmaps(&self) -> &Arc<Mipmaps> {
        self.mipmaps.get_or_init(|| Arc::new(Mipmaps::new(self)))
    }

    fn frame(&self, frame: usize) -> &[Complex] {
        &self.spectra[frame * BINS..(frame + 1) * BINS]
    }

    /// One frame's spectrum as it is kept, [`BINS`] bins as an unscaled forward transform of
    /// [`FRAME`] samples gives them, for whatever makes a new table from this one.
    pub fn spectrum(&self, frame: usize) -> &[Complex] {
        self.frame(frame)
    }

    /// One bin of the spectrum at `position`, as [`Wavetable::spectrum_at`] has it.
    pub fn bin_at(&self, position: f32, bin: usize) -> Complex {
        self.bin_by(position, bin, Interpolation::Crossfade)
    }

    /// One bin of the spectrum at `position`, as [`Wavetable::spectrum_by`] has it.
    pub fn bin_by(&self, position: f32, bin: usize, how: Interpolation) -> Complex {
        let (below, above, share) = self.either_side(position, how);
        how.between(self.frame(below)[bin], self.frame(above)[bin], share, bin)
    }

    /// The spectrum at `position`, from 0 at the first frame to 1 at the last, put in `into`:
    /// between two frames, each bin is that share of the way from one to the other in a straight
    /// line. Harmonics above `harmonics` are left out.
    pub fn spectrum_at(&self, position: f32, harmonics: usize, into: &mut [Complex]) {
        self.spectrum_by(position, harmonics, Interpolation::Crossfade, into);
    }

    /// The spectrum at `position`, from 0 at the first frame to 1 at the last, put in `into`,
    /// each bin between two frames as `how` has it. Harmonics above `harmonics` are left out.
    pub fn spectrum_by(&self, position: f32, harmonics: usize, how: Interpolation, into: &mut [Complex]) {
        assert_eq!(into.len(), BINS, "a spectrum has {BINS} bins");
        let (below, above, share) = self.either_side(position, how);
        let (from, to) = (self.frame(below), self.frame(above));
        let kept = harmonics.min(MOST_HARMONICS) + 1;
        for (bin, ((into, &from), &to)) in into.iter_mut().zip(from).zip(to).enumerate() {
            *into = if bin < kept { how.between(from, to, share, bin) } else { Complex::ZERO };
        }
    }

    /// The frames either side of `position`, and the share of the way from the one to the
    /// other; for a step, the nearer frame on both sides.
    fn either_side(&self, position: f32, how: Interpolation) -> (usize, usize, f32) {
        let last = (self.frames - 1) as f32;
        let along = position.clamp(0.0, 1.0) * last;
        if how == Interpolation::Step {
            let nearest = (along.round() as usize).min(self.frames - 1);
            return (nearest, nearest, 0.0);
        }
        let below = (along as usize).min(self.frames - 1);
        let above = (below + 1).min(self.frames - 1);
        (below, above, along - below as f32)
    }
}

/// How the wave between two frames is made from them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Interpolation {
    /// Each harmonic in a straight line from one frame's to the other's, which is the two waves
    /// crossfaded, as the transform is linear. A harmonic whose phase is opposite in the two
    /// frames passes through nothing halfway.
    Crossfade,
    /// The nearer frame, whole.
    Step,
    /// Each harmonic's size in a straight line, and its phase turned from the one frame's to
    /// the other's the shorter way round: no harmonic dips between two frames that both have it.
    /// The first and last bins, which are real, are crossfaded.
    Spectral,
    /// Each harmonic crossfaded over its own stretch of the way, by its octave: with an amount
    /// a above 0, harmonic k starts at a log2(k) / 10 of the way and takes 1 - a of it, so the
    /// low harmonics go over first and the highest last, as a filter opening from one frame into
    /// the next; below 0, the highest first. At 0 it is a crossfade, and at 1 or -1 each
    /// harmonic steps over at its own point.
    Sweep(f32),
}

impl Interpolation {
    /// Bin `bin` a `share` of the way from `from` to `to`.
    #[inline]
    pub fn between(self, from: Complex, to: Complex, share: f32, bin: usize) -> Complex {
        match self {
            Self::Crossfade | Self::Step => from.lerp(to, share),
            Self::Spectral if bin == 0 || bin == MOST_HARMONICS => from.lerp(to, share),
            Self::Spectral => {
                let (a, b) = (from.abs(), to.abs());
                if a < 1e-12 {
                    return to.scale(share);
                }
                if b < 1e-12 {
                    return from.scale(1.0 - share);
                }
                // The angle from `from` to `to`, from -pi to pi.
                let turn = libm::atan2f(from.re * to.im - from.im * to.re, from.re * to.re + from.im * to.im) * share;
                let size = a + (b - a) * share;
                from.scale(size / a) * Complex::new(libm::cosf(turn), libm::sinf(turn))
            }
            Self::Sweep(amount) => {
                let a = amount.clamp(-1.0, 1.0);
                let octave = if bin <= 1 { 0.0 } else { libm::log2f(bin as f32) / 10.0 };
                let starts = a.abs() * if a >= 0.0 { octave } else { 1.0 - octave };
                let across = (1.0 - a.abs()).max(1e-6);
                from.lerp(to, ((share - starts) / across).clamp(0.0, 1.0))
            }
        }
    }
}

/// One cycle of a wave ready to be played, kept as the cubic between each sample and the next,
/// by Catmull-Rom's rule as Vital reads its waves: through the two samples, with the slope at
/// each the half-difference of its neighbours. With the four coefficients of every piece worked
/// out when the wave is built, a read is one load of 16 bytes and three steps of Horner's rule,
/// where working from the four samples each time took four times the arithmetic.
#[derive(Clone)]
pub struct Wave {
    /// For each sample of the cycle, the coefficients of t^0 to t^3 of the cubic from it to the
    /// next.
    pieces: Box<[[f32; 4]]>,
}

impl Default for Wave {
    fn default() -> Self {
        Self::new()
    }
}

impl Wave {
    /// Silence. It allocates.
    pub fn new() -> Self {
        Self { pieces: vec![[0.0; 4]; FRAME].into_boxed_slice() }
    }

    /// How many bytes a wave takes, beyond the struct.
    pub const MEMORY: usize = FRAME * size_of::<[f32; 4]>();

    /// How many values of scratch [`Wave::build`] needs.
    pub const SCRATCH: usize = 2 * FRAME;

    /// Makes the wave from a spectrum by `inverse`, which must be of [`FRAME`] samples, using
    /// `scratch` of [`Wave::SCRATCH`] values.
    pub fn build(&mut self, spectrum: &[Complex], inverse: &RealInverse, scratch: &mut [f32]) {
        let (cycle, room) = scratch[..Self::SCRATCH].split_at_mut(FRAME);
        inverse.run(spectrum, cycle, room);
        for (n, piece) in self.pieces.iter_mut().enumerate() {
            let a = cycle[(n + FRAME - 1) % FRAME];
            let b = cycle[n];
            let c = cycle[(n + 1) % FRAME];
            let d = cycle[(n + 2) % FRAME];
            *piece = [b, 0.5 * (c - a), a - 2.5 * b + 2.0 * c - 0.5 * d, 0.5 * (d - a) + 1.5 * (b - c)];
        }
    }

    /// The piece a phase falls in, and how far through it, from 0 up to 1.
    #[inline(always)]
    fn place(phase: Phase) -> (usize, f32) {
        let index = (phase >> (64 - FRAME_BITS)) as usize;
        let t = ((phase >> (64 - FRAME_BITS - 24)) & 0xFF_FFFF) as f32 * (1.0 / 16_777_216.0);
        (index, t)
    }

    /// The wave at `phase`.
    #[inline(always)]
    pub fn read(&self, phase: Phase) -> f32 {
        let (index, t) = Self::place(phase);
        let [c0, c1, c2, c3] = self.pieces[index];
        ((c3 * t + c2) * t + c1) * t + c0
    }

    /// The wave at each of `N` phases, each exactly as [`Wave::read`] gives it. The pieces are
    /// gathered first and the cubics worked after, side by side, so that the compiler can do the
    /// arithmetic of several phases in one instruction.
    #[inline(always)]
    pub fn read_many<const N: usize>(&self, phases: &[Phase; N]) -> [f32; N] {
        let mut pieces = [[0.0f32; N]; 4];
        let mut t = [0.0f32; N];
        for (n, &phase) in phases.iter().enumerate() {
            let (index, along) = Self::place(phase);
            t[n] = along;
            for (column, &value) in pieces.iter_mut().zip(&self.pieces[index]) {
                column[n] = value;
            }
        }
        let [c0, c1, c2, c3] = pieces;
        std::array::from_fn(|n| ((c3[n] * t[n] + c2[n]) * t[n] + c1[n]) * t[n] + c0[n])
    }
}

/// Every frame of a table made ready to be read sample by sample, so that the frame can move as
/// fast as the sound: for each frame, a copy of its cycle limited to each of a ladder of harmonic
/// counts, its levels. Between two frames, the two copies at one level are read and mixed, which
/// is the crossfade of their spectra, as the inverse transform is linear.
///
/// The levels are 0 harmonics and then floor(2^(k / 8)) for k from 0 to 80, eighth-octave
/// steps, as the oscillator's quality has them, 64 levels in all. A level of h harmonics is kept
/// in N = 16 h samples, rounded up to a power of two from 16 to [`FRAME`]: a Catmull-Rom read of
/// the highest harmonic, a sixteenth of N, is out by at most about a thousandth of that
/// harmonic's level (-60 dB), and each lower harmonic by less. The highest levels are cut off
/// at [`FRAME`], as a built [`Wave`] is. Each copy is kept padded round, its last sample before
/// it and its first two after, so a read never wraps: [x(N-1), x(0) .. x(N-1), x(0), x(1)].
///
/// That is about 314 KB a frame: 79 MB for a table of 256 frames.
pub struct Mipmaps {
    layout: Layout,
    frames: usize,
    samples: Box<[f32]>,
}

/// How the levels of one frame lie in its run.
struct Layout {
    /// Each level's harmonics, rising, the first 0.
    harmonics: Box<[u16]>,
    /// The bits of each level's length.
    bits: Box<[u32]>,
    /// Where each level's padded copy begins within a frame's run.
    starts: Box<[usize]>,
    /// The length of one frame's run.
    run: usize,
}

impl Layout {
    fn new() -> Self {
        let mut harmonics = vec![0u16];
        let steps = Mipmaps::STEPS_AN_OCTAVE;
        for k in 0..=10 * steps {
            // By our own exp2, so that every machine has the same steps; 2^10 is exact.
            let count = crate::pitch::semitones_from(1.0, 12.0 * f64::from(k) / f64::from(steps)).floor();
            let count = count as u16;
            if harmonics.last() != Some(&count) {
                harmonics.push(count);
            }
        }
        let bits: Vec<u32> = harmonics
            .iter()
            .map(|&h| {
                let wanted = (Mipmaps::SAMPLES_A_HARMONIC * usize::from(h)).max(16);
                wanted.next_power_of_two().min(FRAME).trailing_zeros()
            })
            .collect();
        let mut starts = Vec::with_capacity(bits.len());
        let mut run = 0;
        for &b in &bits {
            starts.push(run);
            run += (1 << b) + 3;
        }
        Self {
            harmonics: harmonics.into_boxed_slice(),
            bits: bits.into_boxed_slice(),
            starts: starts.into_boxed_slice(),
            run,
        }
    }
}

impl Mipmaps {
    /// How many levels an octave.
    pub const STEPS_AN_OCTAVE: u32 = 8;
    /// How many samples a level has for each of its harmonics, at least.
    const SAMPLES_A_HARMONIC: usize = 16;

    /// The mipmaps of `table`. It allocates, and takes an inverse transform for each frame and
    /// level.
    pub fn new(table: &Wavetable) -> Self {
        let layout = Layout::new();
        let mut samples = vec![0.0f32; table.frames * layout.run].into_boxed_slice();
        let inverses: Vec<RealInverse> = (0..=FRAME_BITS).map(|bits| RealInverse::new(bits.max(3))).collect();
        let mut spectrum = vec![Complex::ZERO; BINS];
        let mut cycle = vec![0.0f32; FRAME];
        let mut scratch = vec![0.0f32; FRAME];
        for frame in 0..table.frames {
            let source = table.frame(frame);
            let run = &mut samples[frame * layout.run..(frame + 1) * layout.run];
            for level in 0..layout.harmonics.len() {
                let bits = layout.bits[level];
                let length = 1usize << bits;
                let kept = usize::from(layout.harmonics[level]);
                // The table's bins are of an unscaled transform of FRAME samples, and the
                // inverse divides by its own length, so each is scaled by length / FRAME, a
                // power of two, exactly.
                let scale = length as f32 / FRAME as f32;
                let bins = &mut spectrum[..length / 2 + 1];
                for (bin, into) in bins.iter_mut().enumerate() {
                    *into = if bin <= kept { source[bin].scale(scale) } else { Complex::ZERO };
                }
                let made = &mut cycle[..length];
                inverses[bits as usize].run(bins, made, &mut scratch[..length]);
                let padded = &mut run[layout.starts[level]..layout.starts[level] + length + 3];
                padded[0] = made[length - 1];
                padded[1..=length].copy_from_slice(made);
                padded[length + 1] = made[0];
                padded[length + 2] = made[1];
            }
        }
        Self { layout, frames: table.frames, samples }
    }

    /// How many bytes the mipmaps of a table of so many frames take.
    pub fn memory(frames: usize) -> usize {
        let layout = Layout::new();
        size_of::<Self>()
            + layout.harmonics.len() * (size_of::<u16>() + size_of::<u32>() + size_of::<usize>())
            + frames * layout.run * size_of::<f32>()
    }

    pub fn frames(&self) -> usize {
        self.frames
    }

    /// The level with the most harmonics that is not more than `harmonics`.
    pub fn level_for(&self, harmonics: usize) -> usize {
        let levels = &self.layout.harmonics;
        levels.partition_point(|&h| usize::from(h) <= harmonics).max(1) - 1
    }

    /// The highest level, of every harmonic.
    pub fn top(&self) -> usize {
        self.layout.harmonics.len() - 1
    }

    /// How many harmonics a level has.
    pub fn harmonics(&self, level: usize) -> usize {
        usize::from(self.layout.harmonics[level])
    }

    /// Where a level of a frame begins, and its bits.
    #[inline(always)]
    fn copy(&self, frame: usize, level: usize) -> (usize, u32) {
        (frame * self.layout.run + self.layout.starts[level], self.layout.bits[level])
    }

    /// Where a phase falls in a copy of `bits`: the index of the first of its four samples from
    /// the copy's start, padding and all, and how far through the piece between the middle two,
    /// from 0 up to 1. The same for every frame at one level.
    #[inline(always)]
    fn place(bits: u32, phase: Phase) -> (usize, f32) {
        let index = (phase >> (64 - bits)) as usize;
        let t = ((phase >> (64 - bits - 24)) & 0xFF_FFFF) as f32 * (1.0 / 16_777_216.0);
        (index, t)
    }

    #[inline(always)]
    fn four(&self, at: usize) -> [f32; 4] {
        let s = &self.samples[at..at + 4];
        [s[0], s[1], s[2], s[3]]
    }

    /// The wave between frames `below` and `above`, `share` of the way, at `level`, at `phase`.
    /// The cubic is linear in its samples, and both frames' copies at one level are as long, so
    /// the two frames' four samples are mixed first and one cubic is worked from the mix, which
    /// is the mix of the two frames' cubics but for rounding: Catmull-Rom's, as [`Wave::read`]
    /// reads.
    #[inline(always)]
    pub fn read(&self, below: usize, above: usize, share: f32, level: usize, phase: Phase) -> f32 {
        let (from, bits) = self.copy(below, level);
        let (index, t) = Self::place(bits, phase);
        let a = self.four(from + index);
        if share == 0.0 {
            return catmull_rom(a, t);
        }
        let b = self.four(self.copy(above, level).0 + index);
        catmull_rom(std::array::from_fn(|k| a[k] + (b[k] - a[k]) * share), t)
    }

    /// The same at each of `N` phases, each exactly as [`Mipmaps::read`] gives it, the samples
    /// gathered and mixed first and the cubics worked side by side.
    #[inline(always)]
    pub fn read_many<const N: usize>(
        &self,
        below: usize,
        above: usize,
        share: f32,
        level: usize,
        phases: &[Phase; N],
    ) -> [f32; N] {
        let (from, bits) = self.copy(below, level);
        let to = self.copy(above, level).0;
        let mut fours = [[0.0f32; N]; 4];
        let mut t = [0.0f32; N];
        for (n, &phase) in phases.iter().enumerate() {
            let (index, along) = Self::place(bits, phase);
            t[n] = along;
            let a = self.four(from + index);
            let mixed = if share == 0.0 {
                a
            } else {
                let b = self.four(to + index);
                std::array::from_fn(|k| a[k] + (b[k] - a[k]) * share)
            };
            for (column, value) in fours.iter_mut().zip(mixed) {
                column[n] = value;
            }
        }
        let [a, b, c, d] = fours;
        std::array::from_fn(|n| catmull_rom([a[n], b[n], c[n], d[n]], t[n]))
    }
}

/// Catmull-Rom's cubic through `b` and `c`, `t` of the way from one to the other, with the
/// slope at each the half-difference of its neighbours: the arithmetic of [`Wave::build`]'s
/// coefficients and [`Wave::read`], so that the same four samples read the same.
#[inline(always)]
fn catmull_rom([a, b, c, d]: [f32; 4], t: f32) -> f32 {
    let c1 = 0.5 * (c - a);
    let c2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
    let c3 = 0.5 * (d - a) + 1.5 * (b - c);
    ((c3 * t + c2) * t + c1) * t + b
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_saved_table_reads_back_to_the_bit() {
        let table = Wavetable::from_harmonics(3, |frame, harmonic| 1.0 / (harmonic as f32 + frame as f32));
        let saved = table.to_saved();
        let read = Wavetable::from_saved(&saved).unwrap();
        assert_eq!(read.frames(), 3);
        assert!(
            read.spectra
                .iter()
                .zip(table.spectra.iter())
                .all(|(a, b)| a.re.to_bits() == b.re.to_bits() && a.im.to_bits() == b.im.to_bits())
        );
        assert_eq!(read.to_saved(), saved);
        assert!(Wavetable::from_saved(&saved[..saved.len() - 1]).is_err());
        assert!(Wavetable::from_saved(b"vawt").is_err());
    }

    use std::f64::consts::TAU;

    use super::*;
    use crate::oscillator::phase_of_cycles;

    fn wave(table: &Wavetable, position: f32, harmonics: usize) -> Wave {
        let mut spectrum = vec![Complex::ZERO; BINS];
        table.spectrum_at(position, harmonics, &mut spectrum);
        let mut wave = Wave::new();
        let mut scratch = vec![0.0; Wave::SCRATCH];
        wave.build(&spectrum, &RealInverse::new(FRAME_BITS), &mut scratch);
        wave
    }

    #[test]
    fn a_table_of_one_sine_plays_a_sine() {
        let table = Wavetable::from_harmonics(1, |_, h| if h == 1 { 1.0 } else { 0.0 });
        let played = wave(&table, 0.0, MOST_HARMONICS);
        for n in 0..1000 {
            let x = n as f64 / 1000.0 + 0.000_123;
            let expected = libm::sin(TAU * x) as f32;
            let read = played.read(phase_of_cycles(x));
            assert!((read - expected).abs() < 1e-5, "at {x}: {read} and {expected}");
        }
    }

    #[test]
    fn harmonics_above_the_limit_are_left_out() {
        // A saw's first 1024 harmonics, limited to 3: the sum of the first three alone.
        let table = Wavetable::from_harmonics(1, |_, h| 1.0 / h as f32);
        let played = wave(&table, 0.0, 3);
        for n in 0..500 {
            let x = n as f64 / 500.0;
            let expected: f64 = (1..=3).map(|h| libm::sin(TAU * h as f64 * x) / h as f64).sum();
            let read = f64::from(played.read(phase_of_cycles(x)));
            assert!((read - expected).abs() < 1e-5, "at {x}: {read} and {expected}");
        }
    }

    #[test]
    fn between_two_frames_is_the_mix_of_them() {
        // Frame 0 a sine, frame 1 its second harmonic; a quarter of the way is three quarters of
        // one and a quarter of the other.
        let table = Wavetable::from_harmonics(2, |frame, h| if h == frame + 1 { 1.0 } else { 0.0 });
        let played = wave(&table, 0.25, MOST_HARMONICS);
        for n in 0..500 {
            let x = n as f64 / 500.0;
            let expected = 0.75 * libm::sin(TAU * x) + 0.25 * libm::sin(2.0 * TAU * x);
            let read = f64::from(played.read(phase_of_cycles(x)));
            assert!((read - expected).abs() < 1e-5, "at {x}: {read} and {expected}");
        }
    }

    #[test]
    fn the_top_mipmap_reads_as_the_wave_built_whole_to_the_bit() {
        // At every harmonic, the copy is the same inverse transform of the same bins, and read
        // by the same arithmetic.
        let table = Wavetable::from_harmonics(2, |frame, h| 1.0 / (h + frame) as f32);
        let mipmaps = table.mipmaps();
        assert_eq!(mipmaps.harmonics(mipmaps.top()), MOST_HARMONICS);
        for frame in 0..2 {
            let built = wave(&table, frame as f32, MOST_HARMONICS);
            for n in 0..3000u64 {
                let phase = n.wrapping_mul(0x9E37_79B9_7F4A_7C15);
                let read = mipmaps.read(frame, frame, 0.0, mipmaps.top(), phase);
                assert_eq!(read.to_bits(), built.read(phase).to_bits(), "frame {frame} at {n}");
            }
        }
    }

    #[test]
    fn each_mipmap_is_the_saw_to_its_harmonics() {
        let table = Wavetable::from_harmonics(1, |_, h| 1.0 / h as f32);
        let mipmaps = table.mipmaps();
        for level in 0..=mipmaps.top() {
            let kept = mipmaps.harmonics(level);
            for n in 0..400 {
                let x = n as f64 / 400.0 + 0.000_37;
                let expected: f64 = (1..=kept).map(|h| libm::sin(TAU * h as f64 * x) / h as f64).sum();
                let read = f64::from(mipmaps.read(0, 0, 0.0, level, phase_of_cycles(x)));
                // The cubic's error at a harmonic r of the way to its copy's sample rate is
                // about 1.2e-3 (16 r)^3 of its level, r = h / N, where N is 16 times the
                // harmonics but at most a frame; summed over the harmonics, and rounding.
                let length = (16 * kept).max(16).next_power_of_two().min(FRAME) as f64;
                let bound =
                    (1..=kept).map(|h| 1.2e-3 * (16.0 * h as f64 / length).powi(3) / h as f64).sum::<f64>() + 2e-5;
                assert!((read - expected).abs() < bound, "{kept} harmonics at {x}: {read} and {expected}");
            }
        }
    }

    #[test]
    fn between_two_frames_the_mipmaps_mix_them() {
        let table = Wavetable::from_harmonics(2, |frame, h| if h == frame + 1 { 1.0 } else { 0.0 });
        let mipmaps = table.mipmaps();
        let level = mipmaps.level_for(8);
        let phases: [Phase; 8] = std::array::from_fn(|k| phase_of_cycles(k as f64 / 8.0 + 0.01));
        let many = mipmaps.read_many(0, 1, 0.25, level, &phases);
        for (k, &phase) in phases.iter().enumerate() {
            let x = k as f64 / 8.0 + 0.01;
            let expected = 0.75 * libm::sin(TAU * x) + 0.25 * libm::sin(2.0 * TAU * x);
            let read = mipmaps.read(0, 1, 0.25, level, phase);
            assert_eq!(read.to_bits(), many[k].to_bits(), "read and read_many at {x}");
            assert!((f64::from(read) - expected).abs() < 1e-4, "at {x}: {read} and {expected}");
        }
    }

    #[test]
    fn the_mipmap_levels_are_the_eighth_octave_steps() {
        let mipmaps = Wavetable::from_harmonics(1, |_, _| 0.0).mipmaps().clone();
        // As the quality's steps: below 1 harmonic, none; floor(2^(53/8)) = 98, and the next 107.
        assert_eq!(mipmaps.harmonics(mipmaps.level_for(0)), 0);
        assert_eq!(mipmaps.harmonics(mipmaps.level_for(1)), 1);
        assert_eq!(mipmaps.harmonics(mipmaps.level_for(101)), 98);
        assert_eq!(mipmaps.harmonics(mipmaps.level_for(107)), 107);
        assert_eq!(mipmaps.level_for(100_000), mipmaps.top());
        assert_eq!(mipmaps.top(), 63, "64 levels");
        let per_frame = Mipmaps::memory(1001) - Mipmaps::memory(1);
        assert_eq!(per_frame / 1000, 314 * 1024 + 512, "bytes a frame");
    }

    #[test]
    fn the_read_wraps_round_the_cycle() {
        let table = Wavetable::from_harmonics(1, |_, h| 1.0 / h as f32);
        let played = wave(&table, 0.0, 40);
        // Just before the end of the cycle and just after its start are near neighbours.
        let before = played.read(u64::MAX - (1 << 40));
        let after = played.read(1 << 40);
        assert!((before - after).abs() < 1e-3, "{before} and {after}");
    }
}

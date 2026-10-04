//! Wavetables: frames of one cycle each, kept as spectra, from which a wave limited to so many
//! harmonics is built for playing.

use std::fmt;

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
        Self {
            spectra: spectra.into_boxed_slice(),
            frames: frames.len(),
        }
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
        Self {
            spectra: all.into_boxed_slice(),
            frames: spectra.len(),
        }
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
    /// imaginary parts as 32-bit floats, all little-endian. [`Wavetable::from_saved`] reads it
    /// back to the bit.
    pub fn to_saved(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(12 + self.spectra.len() * 8);
        bytes.extend_from_slice(b"cswt");
        bytes.extend_from_slice(&(self.frames as u32).to_le_bytes());
        bytes.extend_from_slice(&(BINS as u32).to_le_bytes());
        for bin in &self.spectra {
            bytes.extend_from_slice(&bin.re.to_le_bytes());
            bytes.extend_from_slice(&bin.im.to_le_bytes());
        }
        bytes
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
        let spectra: Box<[Complex]> = body
            .chunks_exact(8)
            .map(|b| Complex {
                re: float(&b[..4]),
                im: float(&b[4..]),
            })
            .collect();
        Ok(Self { spectra, frames })
    }

    pub fn frames(&self) -> usize {
        self.frames
    }

    /// How many bytes it takes.
    pub fn memory(&self) -> usize {
        size_of::<Self>() + self.spectra.len() * size_of::<Complex>()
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
    pub fn spectrum_by(
        &self,
        position: f32,
        harmonics: usize,
        how: Interpolation,
        into: &mut [Complex],
    ) {
        assert_eq!(into.len(), BINS, "a spectrum has {BINS} bins");
        let (below, above, share) = self.either_side(position, how);
        let (from, to) = (self.frame(below), self.frame(above));
        let kept = harmonics.min(MOST_HARMONICS) + 1;
        for (bin, ((into, &from), &to)) in into.iter_mut().zip(from).zip(to).enumerate() {
            *into = if bin < kept {
                how.between(from, to, share, bin)
            } else {
                Complex::ZERO
            };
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
                let turn = libm::atan2f(
                    from.re * to.im - from.im * to.re,
                    from.re * to.re + from.im * to.im,
                ) * share;
                let size = a + (b - a) * share;
                from.scale(size / a) * Complex::new(libm::cosf(turn), libm::sinf(turn))
            }
            Self::Sweep(amount) => {
                let a = amount.clamp(-1.0, 1.0);
                let octave = if bin <= 1 {
                    0.0
                } else {
                    libm::log2f(bin as f32) / 10.0
                };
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
        Self {
            pieces: vec![[0.0; 4]; FRAME].into_boxed_slice(),
        }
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
            *piece = [
                b,
                0.5 * (c - a),
                a - 2.5 * b + 2.0 * c - 0.5 * d,
                0.5 * (d - a) + 1.5 * (b - c),
            ];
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

#[cfg(test)]
mod tests {
    #[test]
    fn a_saved_table_reads_back_to_the_bit() {
        let table = Wavetable::from_harmonics(3, |frame, harmonic| {
            1.0 / (harmonic as f32 + frame as f32)
        });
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
            assert!(
                (read - expected).abs() < 1e-5,
                "at {x}: {read} and {expected}"
            );
        }
    }

    #[test]
    fn harmonics_above_the_limit_are_left_out() {
        // A saw's first 1024 harmonics, limited to 3: the sum of the first three alone.
        let table = Wavetable::from_harmonics(1, |_, h| 1.0 / h as f32);
        let played = wave(&table, 0.0, 3);
        for n in 0..500 {
            let x = n as f64 / 500.0;
            let expected: f64 = (1..=3)
                .map(|h| libm::sin(TAU * h as f64 * x) / h as f64)
                .sum();
            let read = f64::from(played.read(phase_of_cycles(x)));
            assert!(
                (read - expected).abs() < 1e-5,
                "at {x}: {read} and {expected}"
            );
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
            assert!(
                (read - expected).abs() < 1e-5,
                "at {x}: {read} and {expected}"
            );
        }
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

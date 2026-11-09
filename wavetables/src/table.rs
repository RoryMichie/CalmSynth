//! A wavetable that can be changed: its frames as spectra, and what an editor does to them.
//!
//! Frames are numbered from 0 here, as slices are; a formula's `frame` counts from 1, as a
//! player does.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::fmt;

use calmsynth_dsp::fft::{Complex, RealInverse, forward_real};
use calmsynth_dsp::files::MOST_FRAMES;
use calmsynth_dsp::wavetable::{BINS, FRAME, FRAME_BITS, MOST_HARMONICS, Wavetable};

use crate::formula::{Formula, Scope, Variable};

/// Why a table could not be changed, in words to be spoken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableError(pub String);

impl fmt::Display for TableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TableError {}

fn refused<T>(why: impl Into<String>) -> Result<T, TableError> {
    Err(TableError(why.into()))
}

/// What one frame measures.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measure {
    /// The furthest its wave goes from nothing.
    pub peak: f64,
    /// The root of its mean square.
    pub rms: f64,
    /// How far its wave sits from nothing on the whole.
    pub dc: f64,
    /// Where its power lies among its harmonics: the mean of their numbers, each counted by its
    /// power. 1 for a sine; nothing for silence.
    pub brightness: f64,
    /// How many harmonics are within 60 dB of its loudest.
    pub harmonics: usize,
    /// The highest of those.
    pub highest: usize,
    /// The share of its power in odd harmonics, from 0 to 1.
    pub odd: f64,
}

impl Measure {
    /// The peak over the RMS: 1.41 for a sine, more the more a wave keeps to its middle.
    pub fn crest(&self) -> f64 {
        if self.rms > 0.0 { self.peak / self.rms } else { 0.0 }
    }
}

/// Half a frame, which a harmonic of amplitude 1 is in a spectrum: 1024.
const HALF: f64 = (FRAME / 2) as f64;

/// The amplitude below which a harmonic has no phase: a millionth of full scale, 120 dB down.
pub const SILENT: f64 = 1e-6;

/// A harmonic's amplitude and its phase in cycles, from 0 up to 1, from its bin. A sine of
/// amplitude a and phase p, a sin(2 pi (h x + p)), is the bin -i (N / 2) a e^(2 pi i p). The
/// highest harmonic, at half the frame, has only its cosine, as its sine is nothing at every
/// sample: it reads as a phase of a quarter or three quarters.
fn harmonic_of(bin: Complex, harmonic: usize) -> (f64, f64) {
    if harmonic == MOST_HARMONICS {
        let amplitude = f64::from(bin.re) / (2.0 * HALF);
        return (amplitude.abs(), if amplitude >= 0.0 { 0.25 } else { 0.75 });
    }
    let (re, im) = (f64::from(bin.re), f64::from(bin.im));
    let amplitude = libm::sqrt(re * re + im * im) / HALF;
    // What a transform's rounding leaves in a harmonic a wave has not is a millionth of full
    // scale at most, at any phase: it has no phase to keep, or a formula that gives such a
    // harmonic an amplitude and leaves its phase as it was would be giving it that one.
    if amplitude < SILENT {
        return (amplitude, 0.0);
    }
    // i times the bin is (N / 2) a e^(2 pi i p).
    let cycles = libm::atan2(re, -im) / TAU;
    (amplitude, cycles - libm::floor(cycles))
}

/// The bin of a harmonic of the given amplitude and phase, as [`harmonic_of`] reads it.
fn bin_of(amplitude: f64, phase: f64, harmonic: usize) -> Complex {
    let angle = TAU * phase;
    if harmonic == MOST_HARMONICS {
        return Complex::new((2.0 * HALF * amplitude * libm::sin(angle)) as f32, 0.0);
    }
    Complex::new((HALF * amplitude * libm::sin(angle)) as f32, (-HALF * amplitude * libm::cos(angle)) as f32)
}

fn draw(state: &Cell<u64>) -> f64 {
    let mut x = state.get();
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    state.set(x);
    (x >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
}

/// Where the draws of a frame start, the same for the same frame every time, so that a formula
/// with `rand` makes the same table on every machine and every run.
fn seed(frame: usize, salt: u64) -> u64 {
    let mut z = (frame as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ salt;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (z ^ (z >> 31)) | 1
}

/// A wavetable being changed: frames, each the spectrum of one cycle, [`BINS`] bins as an
/// unscaled forward transform of [`FRAME`] samples gives them.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    frames: Vec<Vec<Complex>>,
}

impl Table {
    /// So many frames of silence; at least one.
    pub fn silent(frames: usize) -> Self {
        Self { frames: vec![vec![Complex::ZERO; BINS]; frames.max(1)] }
    }

    /// The table a wavetable holds.
    pub fn from_wavetable(table: &Wavetable) -> Self {
        Self { frames: (0..table.frames()).map(|frame| table.spectrum(frame).to_vec()).collect() }
    }

    /// A table of the spectra given, one to a frame, each of [`BINS`] bins. There must be at
    /// least one.
    pub fn from_spectra(frames: Vec<Vec<Complex>>) -> Self {
        assert!(!frames.is_empty(), "a table has at least one frame");
        assert!(frames.iter().all(|frame| frame.len() == BINS));
        Self { frames }
    }

    /// The wavetable to be played.
    pub fn to_wavetable(&self) -> Wavetable {
        Wavetable::from_spectra(&self.frames)
    }

    pub fn frames(&self) -> usize {
        self.frames.len()
    }

    /// A harmonic's amplitude, where 1 is a sine of full scale, and its phase in cycles, where 0
    /// is a sine and a quarter a cosine. Harmonics are numbered from 1 to [`MOST_HARMONICS`].
    pub fn harmonic(&self, frame: usize, harmonic: usize) -> (f64, f64) {
        harmonic_of(self.frames[frame][harmonic], harmonic)
    }

    pub fn set_harmonic(&mut self, frame: usize, harmonic: usize, amplitude: f64, phase: f64) {
        self.frames[frame][harmonic] = bin_of(amplitude, phase, harmonic);
    }

    /// One cycle of a frame's wave, [`FRAME`] samples.
    pub fn samples(&self, frame: usize) -> Vec<f32> {
        let mut samples = vec![0.0; FRAME];
        let mut scratch = vec![0.0; FRAME];
        RealInverse::new(FRAME_BITS).run(&self.frames[frame], &mut samples, &mut scratch);
        samples
    }

    pub fn measure(&self, frame: usize) -> Measure {
        let spectrum = &self.frames[frame];
        let dc = f64::from(spectrum[0].re) / (2.0 * HALF);
        let amplitudes: Vec<f64> =
            (1..=MOST_HARMONICS).map(|harmonic| harmonic_of(spectrum[harmonic], harmonic).0).collect();
        let loudest = amplitudes.iter().copied().fold(0.0, f64::max);
        let heard = (loudest * 1e-3).max(1e-9);
        let (mut power, mut weighted, mut odd) = (0.0, 0.0, 0.0);
        let (mut count, mut highest) = (0, 0);
        for (index, &amplitude) in amplitudes.iter().enumerate() {
            let harmonic = index + 1;
            // A sine's mean square is half the square of its amplitude; the highest harmonic is
            // the same sample over and over with its sign turned, so all of it.
            let square = if harmonic == MOST_HARMONICS { amplitude * amplitude } else { amplitude * amplitude / 2.0 };
            power += square;
            weighted += square * harmonic as f64;
            if harmonic % 2 == 1 {
                odd += square;
            }
            if amplitude >= heard {
                count += 1;
                highest = harmonic;
            }
        }
        let peak = self.samples(frame).iter().fold(0.0f64, |peak, &sample| peak.max(f64::from(sample).abs()));
        Measure {
            peak,
            rms: libm::sqrt(dc * dc + power),
            dc,
            brightness: if power > 0.0 { weighted / power } else { 0.0 },
            harmonics: count,
            highest,
            odd: if power > 0.0 { odd / power } else { 0.0 },
        }
    }

    fn check_range(&self, first: usize, last: usize, growing: bool) -> Result<(), TableError> {
        if first > last {
            return refused("the first frame is after the last");
        }
        if growing {
            if last >= MOST_FRAMES {
                return refused(format!("a table has at most {MOST_FRAMES} frames"));
            }
        } else if last >= self.frames.len() {
            return refused(format!(
                "the table has {} frame{}",
                self.frames.len(),
                if self.frames.len() == 1 { "" } else { "s" }
            ));
        }
        Ok(())
    }

    /// Makes frames `first` to `last` from a wave formula, each sample of each from what the
    /// formula gives at its `x`. Frames past the table's end are made, and any between its end
    /// and `first` are silent. Nothing changes where the formula gives what is not a number.
    pub fn wave_formula(&mut self, first: usize, last: usize, formula: &Formula) -> Result<(), TableError> {
        self.wave_formula_with(first, last, formula, None)
    }

    /// As [`Table::wave_formula`], with a second table for the formula to read (`wave2`, `w2`).
    pub fn wave_formula_with(
        &mut self,
        first: usize,
        last: usize,
        formula: &Formula,
        second: Option<&Table>,
    ) -> Result<(), TableError> {
        self.check_range(first, last, true)?;
        check_second(&[formula], second)?;
        let frames = self.frames.len().max(last + 1);
        let made = {
            let waves = Waves::new(self);
            let second_waves = second.map(Waves::new);
            let second = second.zip(second_waves.as_ref());
            let mut made = Vec::with_capacity(last - first + 1);
            for frame in first..=last {
                let was = formula.reads_wave().then(|| waves.of(frame));
                let scope = Standing {
                    table: self,
                    waves: &waves,
                    second,
                    frame,
                    frames,
                    z: along(frame, first, last),
                    x: Cell::new(0.0),
                    w: Cell::new(0.0),
                    harmonic: Cell::new(0),
                    random: Cell::new(seed(frame, 0x5741_5645)),
                };
                let mut samples = vec![0.0f32; FRAME];
                for (n, sample) in samples.iter_mut().enumerate() {
                    let x = n as f64 / FRAME as f64;
                    scope.x.set(x);
                    if let Some(was) = &was {
                        scope.w.set(f64::from(was[n]));
                    }
                    let value = formula.value(&scope);
                    if !value.is_finite() {
                        return refused(format!("the formula is not a number at x {x}, in frame {}", frame + 1));
                    }
                    *sample = value as f32;
                }
                made.push(forward_real(&samples));
            }
            made
        };
        self.put(first, made);
        Ok(())
    }

    /// Makes frames `first` to `last` from formulas of the harmonic: each harmonic's amplitude
    /// from `amplitude`, and its phase, in cycles, from `phase`, or as it was where there is
    /// none. What sits under the harmonics, the wave's distance from nothing, stays as it was.
    pub fn harmonic_formula(
        &mut self,
        first: usize,
        last: usize,
        amplitude: &Formula,
        phase: Option<&Formula>,
    ) -> Result<(), TableError> {
        self.harmonic_formula_with(first, last, amplitude, phase, None)
    }

    /// As [`Table::harmonic_formula`], with a second table for the formulas to read (`amp2`,
    /// `phase2`, `a2`, `p2`).
    pub fn harmonic_formula_with(
        &mut self,
        first: usize,
        last: usize,
        amplitude: &Formula,
        phase: Option<&Formula>,
        second: Option<&Table>,
    ) -> Result<(), TableError> {
        self.check_range(first, last, true)?;
        check_second(&[Some(amplitude), phase].into_iter().flatten().collect::<Vec<_>>(), second)?;
        let frames = self.frames.len().max(last + 1);
        let made = {
            let waves = Waves::new(self);
            let second_waves = second.map(Waves::new);
            let second = second.zip(second_waves.as_ref());
            let mut made = Vec::with_capacity(last - first + 1);
            for frame in first..=last {
                let scope = Standing {
                    table: self,
                    waves: &waves,
                    second,
                    frame,
                    frames,
                    z: along(frame, first, last),
                    x: Cell::new(0.0),
                    w: Cell::new(0.0),
                    harmonic: Cell::new(0),
                    random: Cell::new(seed(frame, 0x4841_524D)),
                };
                let mut spectrum = vec![Complex::ZERO; BINS];
                spectrum[0] = self.frames.get(frame).map_or(Complex::ZERO, |was| was[0]);
                for harmonic in 1..=MOST_HARMONICS {
                    scope.harmonic.set(harmonic);
                    let loud = amplitude.value(&scope);
                    let turned = match phase {
                        Some(phase) => phase.value(&scope),
                        None => scope.variable(Variable::P),
                    };
                    if !loud.is_finite() || !turned.is_finite() {
                        return refused(format!(
                            "the formula is not a number at harmonic {harmonic}, in frame {}",
                            frame + 1
                        ));
                    }
                    spectrum[harmonic] = bin_of(loud, turned, harmonic);
                }
                made.push(spectrum);
            }
            made
        };
        self.put(first, made);
        Ok(())
    }

    /// Puts frames made in from `first`, making the table longer where they pass its end.
    fn put(&mut self, first: usize, made: Vec<Vec<Complex>>) {
        let last = first + made.len() - 1;
        while self.frames.len() <= last {
            self.frames.push(vec![Complex::ZERO; BINS]);
        }
        for (frame, spectrum) in made.into_iter().enumerate() {
            self.frames[first + frame] = spectrum;
        }
    }

    /// Puts frames `first` to `last` in the order of what `key`, a formula about a frame, gives
    /// for each, the least first, or the greatest where `descending`; frames it gives the same
    /// for stay in the order they were in.
    pub fn sort(&mut self, first: usize, last: usize, key: &Formula, descending: bool) -> Result<(), TableError> {
        self.check_range(first, last, false)?;
        let mut keyed = {
            let waves = Waves::new(self);
            let mut keyed = Vec::with_capacity(last - first + 1);
            for frame in first..=last {
                let scope = Measured {
                    standing: Standing {
                        table: self,
                        waves: &waves,
                        second: None,
                        frame,
                        frames: self.frames.len(),
                        z: along(frame, first, last),
                        x: Cell::new(0.0),
                        w: Cell::new(0.0),
                        harmonic: Cell::new(0),
                        random: Cell::new(seed(frame, 0x534F_5254)),
                    },
                    measure: self.measure(frame),
                };
                let value = key.value(&scope);
                if !value.is_finite() {
                    return refused(format!("the formula is not a number for frame {}", frame + 1));
                }
                keyed.push((value, frame));
            }
            keyed
        };
        if descending {
            keyed.sort_by(|a, b| b.0.total_cmp(&a.0));
        } else {
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        let sorted: Vec<Vec<Complex>> = keyed.into_iter().map(|(_, frame)| self.frames[frame].clone()).collect();
        self.put(first, sorted);
        Ok(())
    }

    /// A copy of a frame, put after it.
    pub fn duplicate(&mut self, frame: usize) -> Result<(), TableError> {
        self.check_range(frame, frame, false)?;
        if self.frames.len() >= MOST_FRAMES {
            return refused(format!("a table has at most {MOST_FRAMES} frames"));
        }
        let copy = self.frames[frame].clone();
        self.frames.insert(frame + 1, copy);
        Ok(())
    }

    /// Takes frames `first` to `last` away; a table keeps at least one.
    pub fn remove(&mut self, first: usize, last: usize) -> Result<(), TableError> {
        self.check_range(first, last, false)?;
        if last - first + 1 >= self.frames.len() {
            return refused("a table keeps at least one frame");
        }
        self.frames.drain(first..=last);
        Ok(())
    }

    /// Moves a frame to another place among the frames, the rest closing up behind it.
    pub fn move_frame(&mut self, from: usize, to: usize) -> Result<(), TableError> {
        self.check_range(from, from, false)?;
        self.check_range(to, to, false)?;
        let frame = self.frames.remove(from);
        self.frames.insert(to, frame);
        Ok(())
    }

    /// Makes the table so many frames, read from the table as it was at as many places evenly
    /// spaced from its first frame to its last, as an oscillator reads between frames: each bin
    /// a straight line from one frame to the next. What is played with the frame moved by hand
    /// stays the same; what changes is how many frames there are to edit.
    pub fn resize(&mut self, frames: usize) -> Result<(), TableError> {
        if frames == 0 {
            return refused("a table keeps at least one frame");
        }
        if frames > MOST_FRAMES {
            return refused(format!("a table has at most {MOST_FRAMES} frames"));
        }
        let was = self.frames.len();
        let resized: Vec<Vec<Complex>> = (0..frames)
            .map(|frame| {
                let along = if frames == 1 { 0.0 } else { frame as f64 / (frames - 1) as f64 * (was - 1) as f64 };
                let below = (along as usize).min(was - 1);
                let above = (below + 1).min(was - 1);
                let share = (along - below as f64) as f32;
                self.frames[below].iter().zip(&self.frames[above]).map(|(&from, &to)| from.lerp(to, share)).collect()
            })
            .collect();
        self.frames = resized;
        Ok(())
    }

    /// Brings the table's highest peak to 1, every frame by the same gain; or, with `each`,
    /// every frame's own peak to 1. Silence stays silence, and a table of nothing else is
    /// refused.
    pub fn normalize(&mut self, each: bool) -> Result<(), TableError> {
        let peaks: Vec<f64> = (0..self.frames.len()).map(|frame| self.measure(frame).peak).collect();
        let highest = peaks.iter().copied().fold(0.0, f64::max);
        if highest < 1e-9 {
            return refused("the table is silent");
        }
        for (frame, &peak) in self.frames.iter_mut().zip(&peaks) {
            let gain = if each { if peak < 1e-9 { 1.0 } else { 1.0 / peak } } else { 1.0 / highest };
            for bin in frame.iter_mut() {
                *bin = bin.scale(gain as f32);
            }
        }
        Ok(())
    }

    /// Brings the spectrum of frames `first` to `last` toward a slope of `slope` dB an octave,
    /// -6.02 a saw's, 0 every harmonic alike: each harmonic's amplitude over the slope's, its
    /// level against the slope, is measured as the root mean square of those within `width`
    /// octaves about it, from 0 for itself alone, and the harmonic is moved `amount` of the way
    /// there in dB, from 0, nothing, to 1, all the way. So a tilt that came in, as by resampling
    /// over and over, is taken out, and what is finer than the width, a comb's holes and peaks,
    /// is kept. Each frame keeps its power, the sum of its harmonics' squares; phases and the
    /// wave's distance from nothing stay. A harmonic at [`SILENT`] or below is a transform's
    /// rounding and is neither measured nor moved, and a frame with nothing louder is left.
    pub fn flatten(
        &mut self,
        first: usize,
        last: usize,
        slope: f64,
        amount: f64,
        width: f64,
    ) -> Result<(), TableError> {
        self.check_range(first, last, false)?;
        if !(-48.0..=48.0).contains(&slope) {
            return refused("the slope is from -48 to 48 dB an octave");
        }
        if !(0.0..=1.0).contains(&amount) {
            return refused("the amount is from 0 to 1");
        }
        if !(0.0..=4.0).contains(&width) {
            return refused("the width is from 0 to 4 octaves");
        }
        // dB an octave in powers of the harmonic's number: 20 log10(2) dB is a factor of 2.
        let power = slope / (20.0 * std::f64::consts::LOG10_2);
        let half_width = libm::exp2(width / 2.0);
        for frame in &mut self.frames[first..=last] {
            // Each harmonic's square over the slope's, and their running sums, from harmonic 1.
            let mut squares = vec![0.0f64; MOST_HARMONICS + 1];
            let mut power_before = 0.0;
            for harmonic in 1..=MOST_HARMONICS {
                let amplitude = harmonic_of(frame[harmonic], harmonic).0;
                if amplitude > SILENT {
                    let over = amplitude / libm::pow(harmonic as f64, power);
                    squares[harmonic] = over * over;
                    power_before += amplitude * amplitude;
                }
            }
            if power_before == 0.0 {
                continue;
            }
            // And how many are heard up to each, so that the mean is over those heard: the
            // silent ones in a window are not counted.
            let (mut sums, mut heard) = (vec![0.0f64; MOST_HARMONICS + 1], vec![0usize; MOST_HARMONICS + 1]);
            for harmonic in 1..=MOST_HARMONICS {
                sums[harmonic] = sums[harmonic - 1] + squares[harmonic];
                heard[harmonic] = heard[harmonic - 1] + usize::from(squares[harmonic] > 0.0);
            }
            let mut gains = vec![1.0f64; MOST_HARMONICS + 1];
            let mut power_after = 0.0;
            for harmonic in 1..=MOST_HARMONICS {
                if squares[harmonic] == 0.0 {
                    continue;
                }
                let h = harmonic as f64;
                let low = (libm::ceil(h / half_width - 1e-9) as usize).clamp(1, harmonic);
                let high = (libm::floor(h * half_width + 1e-9) as usize).clamp(harmonic, MOST_HARMONICS);
                let count = (heard[high] - heard[low - 1]) as f64;
                let level = libm::sqrt((sums[high] - sums[low - 1]) / count);
                gains[harmonic] = libm::pow(level, -amount);
                let amplitude = harmonic_of(frame[harmonic], harmonic).0 * gains[harmonic];
                power_after += amplitude * amplitude;
            }
            let keep = libm::sqrt(power_before / power_after);
            for harmonic in 1..=MOST_HARMONICS {
                if squares[harmonic] > 0.0 {
                    frame[harmonic] = frame[harmonic].scale((gains[harmonic] * keep) as f32);
                }
            }
        }
        Ok(())
    }
}

/// How far `frame` is through the frames from `first` to `last`, from 0 to 1.
/// A formula that reads a second table, with none given, is refused.
fn check_second(formulas: &[&Formula], second: Option<&Table>) -> Result<(), TableError> {
    if second.is_none() && formulas.iter().any(|formula| formula.reads_second()) {
        return refused("the formula reads a second table, and none was chosen");
    }
    Ok(())
}

fn along(frame: usize, first: usize, last: usize) -> f64 {
    if last == first { 0.0 } else { (frame - first) as f64 / (last - first) as f64 }
}

/// The waves of a table's frames, each made when first asked for.
struct Waves<'a> {
    table: &'a Table,
    made: RefCell<HashMap<usize, std::rc::Rc<Vec<f32>>>>,
}

impl<'a> Waves<'a> {
    fn new(table: &'a Table) -> Self {
        Self { table, made: RefCell::new(HashMap::new()) }
    }

    /// A frame's wave; silence for a frame the table has not.
    fn of(&self, frame: usize) -> std::rc::Rc<Vec<f32>> {
        std::rc::Rc::clone(self.made.borrow_mut().entry(frame).or_insert_with(|| {
            std::rc::Rc::new(if frame < self.table.frames() { self.table.samples(frame) } else { vec![0.0; FRAME] })
        }))
    }
}

/// What a formula is worked out against while a frame is made: the table as it was, and where
/// in the frame the working-out stands.
struct Standing<'a> {
    table: &'a Table,
    waves: &'a Waves<'a>,
    /// The second table a formula may read, and its waves.
    second: Option<(&'a Table, &'a Waves<'a>)>,
    frame: usize,
    /// How many frames the table will have.
    frames: usize,
    z: f64,
    x: Cell<f64>,
    w: Cell<f64>,
    harmonic: Cell<usize>,
    random: Cell<u64>,
}

impl Standing<'_> {
    /// The frame a formula numbers, from 1, or this one; none where the table has no such frame.
    fn frame_named(&self, frame: Option<f64>) -> Option<usize> {
        let frame = match frame {
            None => self.frame,
            Some(number) => {
                let number = libm::round(number);
                if number < 1.0 || !number.is_finite() {
                    return None;
                }
                number as usize - 1
            }
        };
        (frame < self.table.frames()).then_some(frame)
    }

    fn harmonic_named(&self, harmonic: f64, frame: Option<f64>) -> (f64, f64) {
        let harmonic = libm::round(harmonic);
        if !(1.0..=MOST_HARMONICS as f64).contains(&harmonic) {
            return (0.0, 0.0);
        }
        match self.frame_named(frame) {
            Some(frame) => self.table.harmonic(frame, harmonic as usize),
            None => (0.0, 0.0),
        }
    }

    /// The second table's frame a formula numbers, from 1, or the one as far through its frames
    /// as this one is through those being made; none where there is no such frame, or no
    /// second table.
    fn second_named(&self, frame: Option<f64>) -> Option<(&Table, &Waves<'_>, usize)> {
        let (table, waves) = self.second?;
        let frame = match frame {
            None => libm::round(self.z * (table.frames() - 1) as f64) as usize,
            Some(number) => {
                let number = libm::round(number);
                if number < 1.0 || !number.is_finite() {
                    return None;
                }
                number as usize - 1
            }
        };
        (frame < table.frames()).then_some((table, waves, frame))
    }

    fn second_harmonic(&self, harmonic: f64, frame: Option<f64>) -> (f64, f64) {
        let harmonic = libm::round(harmonic);
        if !(1.0..=MOST_HARMONICS as f64).contains(&harmonic) {
            return (0.0, 0.0);
        }
        match self.second_named(frame) {
            Some((table, _, frame)) => table.harmonic(frame, harmonic as usize),
            None => (0.0, 0.0),
        }
    }
}

/// A wave read at `phase`, in cycles, between its samples by the cubic through the two either
/// side with the slope at each the half-difference of its neighbours, as the oscillator reads it.
fn cubic(wave: &[f32], phase: f64) -> f64 {
    if !phase.is_finite() {
        return f64::NAN;
    }
    let place = (phase - libm::floor(phase)) * FRAME as f64;
    let index = (place as usize).min(FRAME - 1);
    let t = place - index as f64;
    let at = |offset: usize| f64::from(wave[(index + FRAME - 1 + offset) % FRAME]);
    let (a, b, c, d) = (at(0), at(1), at(2), at(3));
    b + t * (0.5 * (c - a) + t * ((a - 2.5 * b + 2.0 * c - 0.5 * d) + t * (0.5 * (d - a) + 1.5 * (b - c))))
}

impl Scope for Standing<'_> {
    fn variable(&self, variable: Variable) -> f64 {
        match variable {
            Variable::X => self.x.get(),
            Variable::U => 2.0 * self.x.get() - 1.0,
            Variable::W => self.w.get(),
            Variable::H => self.harmonic.get() as f64,
            Variable::R => self.harmonic.get() as f64 / 24.0,
            Variable::A => self.harmonic_named(self.harmonic.get() as f64, None).0,
            Variable::P => self.harmonic_named(self.harmonic.get() as f64, None).1,
            Variable::Frame => (self.frame + 1) as f64,
            Variable::Frames => self.frames as f64,
            Variable::Z => self.z,
            Variable::W2 => self.second_wave(self.x.get(), None),
            Variable::A2 => self.second_harmonic(self.harmonic.get() as f64, None).0,
            Variable::P2 => self.second_harmonic(self.harmonic.get() as f64, None).1,
            _ => 0.0,
        }
    }

    /// Between samples, the cubic through the two either side with the slope at each the
    /// half-difference of its neighbours, as the oscillator reads a wave.
    fn wave(&self, phase: f64, frame: Option<f64>) -> f64 {
        let Some(frame) = self.frame_named(frame) else {
            return 0.0;
        };
        cubic(&self.waves.of(frame), phase)
    }

    fn second_wave(&self, phase: f64, frame: Option<f64>) -> f64 {
        match self.second_named(frame) {
            Some((_, waves, frame)) => cubic(&waves.of(frame), phase),
            None => 0.0,
        }
    }

    fn second_amplitude(&self, harmonic: f64, frame: Option<f64>) -> f64 {
        self.second_harmonic(harmonic, frame).0
    }

    fn second_phase(&self, harmonic: f64, frame: Option<f64>) -> f64 {
        self.second_harmonic(harmonic, frame).1
    }

    fn amplitude(&self, harmonic: f64, frame: Option<f64>) -> f64 {
        self.harmonic_named(harmonic, frame).0
    }

    fn phase(&self, harmonic: f64, frame: Option<f64>) -> f64 {
        self.harmonic_named(harmonic, frame).1
    }

    fn random(&self) -> f64 {
        draw(&self.random)
    }
}

/// A frame and its measures, for a formula about frames.
struct Measured<'a> {
    standing: Standing<'a>,
    measure: Measure,
}

impl Scope for Measured<'_> {
    fn variable(&self, variable: Variable) -> f64 {
        match variable {
            Variable::Peak => self.measure.peak,
            Variable::Rms => self.measure.rms,
            Variable::Crest => self.measure.crest(),
            Variable::Brightness => self.measure.brightness,
            Variable::Harmonics => self.measure.harmonics as f64,
            Variable::Highest => self.measure.highest as f64,
            Variable::Dc => self.measure.dc,
            Variable::Odd => self.measure.odd,
            other => self.standing.variable(other),
        }
    }

    fn wave(&self, phase: f64, frame: Option<f64>) -> f64 {
        self.standing.wave(phase, frame)
    }

    fn amplitude(&self, harmonic: f64, frame: Option<f64>) -> f64 {
        self.standing.amplitude(harmonic, frame)
    }

    fn phase(&self, harmonic: f64, frame: Option<f64>) -> f64 {
        self.standing.phase(harmonic, frame)
    }

    fn random(&self) -> f64 {
        self.standing.random()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::About;

    fn wave(text: &str) -> Formula {
        Formula::parse(text, About::Wave).unwrap()
    }

    fn harmonics(text: &str) -> Formula {
        Formula::parse(text, About::Harmonics).unwrap()
    }

    fn about_frames(text: &str) -> Formula {
        Formula::parse(text, About::Frame).unwrap()
    }

    fn close(a: f64, b: f64, within: f64) -> bool {
        (a - b).abs() <= within
    }

    #[test]
    fn a_sine_written_as_a_wave_is_one_harmonic_at_no_phase() {
        let mut table = Table::silent(1);
        table.wave_formula(0, 0, &wave("sin(tau * x)")).unwrap();
        let (amplitude, phase) = table.harmonic(0, 1);
        assert!(close(amplitude, 1.0, 1e-5) && (phase < 1e-5 || phase > 1.0 - 1e-5));
        for harmonic in 2..=MOST_HARMONICS {
            assert!(table.harmonic(0, harmonic).0 < 1e-5, "harmonic {harmonic}");
        }
        // A cosine is the same harmonic a quarter of a cycle on.
        table.wave_formula(0, 0, &wave("0.5 * cos(tau * x)")).unwrap();
        let (amplitude, phase) = table.harmonic(0, 1);
        assert!(close(amplitude, 0.5, 1e-5) && close(phase, 0.25, 1e-5));
    }

    #[test]
    fn harmonics_written_by_formula_are_the_wave_of_the_mathematics() {
        // A square from its odd harmonics, each one over its number: pi / 4 where it is high.
        let mut table = Table::silent(1);
        table.harmonic_formula(0, 0, &harmonics("if(h % 2 == 1, 1 / h, 0)"), None).unwrap();
        assert!(close(table.harmonic(0, 3).0, 1.0 / 3.0, 1e-6));
        assert_eq!(table.harmonic(0, 2).0, 0.0);
        let samples = table.samples(0);
        let quarter = f64::from(samples[FRAME / 4]);
        assert!(close(quarter, std::f64::consts::FRAC_PI_4, 2e-3), "{quarter}");
        assert!(close(f64::from(samples[3 * FRAME / 4]), -std::f64::consts::FRAC_PI_4, 2e-3));
        let measure = table.measure(0);
        assert!(close(measure.odd, 1.0, 1e-9));
        // Within 60 dB of the first: one over 999 is, and one over 1001 is not.
        assert_eq!((measure.harmonics, measure.highest), (500, 999));
    }

    #[test]
    fn a_formula_reads_a_second_table_its_frames_matched_by_how_far_through() {
        // The second table: two frames, a square, then a saw.
        let mut second = Table::silent(2);
        second.harmonic_formula(0, 0, &harmonics("if(h % 2 == 1, 1 / h, 0)"), None).unwrap();
        second.harmonic_formula(1, 1, &harmonics("1 / h"), None).unwrap();

        // A saw masked by it: the harmonics the second has, and no others. Over four frames,
        // the first two meet its square, the last two its saw.
        let mut table = Table::silent(1);
        table.harmonic_formula(0, 0, &harmonics("1 / h"), None).unwrap();
        let mask = harmonics("if(a2 > 0.001, amp(h, 1), 0)");
        table.harmonic_formula_with(0, 3, &mask, None, Some(&second)).unwrap();
        assert_eq!(table.harmonic(0, 2).0, 0.0);
        assert_eq!(table.harmonic(1, 2).0, 0.0);
        assert!(close(table.harmonic(2, 2).0, 0.5, 1e-6));
        assert!(close(table.harmonic(3, 3).0, 1.0 / 3.0, 1e-6));

        // Its frames by number, and its phases.
        table
            .harmonic_formula_with(0, 0, &harmonics("amp2(h, 2)"), Some(&harmonics("phase2(h, 2)")), Some(&second))
            .unwrap();
        assert!(close(table.harmonic(0, 2).0, 0.5, 1e-6));
        assert_eq!(table.harmonic(0, 2).1, second.harmonic(1, 2).1);

        // Its wave: this one is the second's, read where it is and upside down.
        table.wave_formula_with(0, 0, &wave("-w2"), Some(&second)).unwrap();
        let (mine, theirs) = (table.samples(0), second.samples(0));
        assert!(mine.iter().zip(&theirs).all(|(a, b)| close(f64::from(*a), -f64::from(*b), 1e-4)));
        table.wave_formula_with(0, 0, &wave("wave2(x + 0.5, 1)"), Some(&second)).unwrap();
        assert!(close(f64::from(table.samples(0)[0]), f64::from(theirs[FRAME / 2]), 1e-4));

        // A geometric mean of the two: between them in decibels.
        let mut table = Table::silent(1);
        table.harmonic_formula(0, 0, &harmonics("1 / h ^ 2"), None).unwrap();
        table.harmonic_formula_with(0, 0, &harmonics("sqrt(a * a2)"), None, Some(&second)).unwrap();
        assert!(close(table.harmonic(0, 3).0, (1.0f64 / 9.0 / 3.0).sqrt(), 1e-6));
    }

    #[test]
    fn a_formula_that_reads_a_second_table_without_one_is_refused() {
        let mut table = Table::silent(1);
        let refusal = refused("the formula reads a second table, and none was chosen");
        assert_eq!(table.harmonic_formula(0, 0, &harmonics("a2"), None), refusal);
        assert_eq!(table.harmonic_formula(0, 0, &harmonics("a"), Some(&harmonics("phase2(h)"))), refusal);
        assert_eq!(table.wave_formula(0, 0, &wave("wave2(x)")), refusal);
        // And the language has it only where a table is made from it.
        assert!(Formula::parse("amp2(1)", About::Frame).is_err());
        assert!(Formula::parse("wave2(x)", About::Harmonics).is_err());
        assert!(Formula::parse("w2", About::Harmonics).is_err());
        assert!(Formula::parse("amp2(1)", About::Function).is_err());
    }

    #[test]
    fn a_harmonic_set_reads_back_and_plays() {
        let mut table = Table::silent(2);
        table.set_harmonic(1, 3, 0.5, 0.25);
        let (amplitude, phase) = table.harmonic(1, 3);
        assert!(close(amplitude, 0.5, 1e-6) && close(phase, 0.25, 1e-6));
        // A negative amplitude is the same harmonic half a cycle on.
        table.set_harmonic(1, 3, -0.5, 0.25);
        let (amplitude, phase) = table.harmonic(1, 3);
        assert!(close(amplitude, 0.5, 1e-6) && close(phase, 0.75, 1e-6));
        // Through the wavetable and back, as an edit goes.
        let played = Table::from_wavetable(&table.to_wavetable());
        assert_eq!(played, table);
        let sample = f64::from(table.samples(1)[0]);
        assert!(close(sample, -0.5, 1e-5), "minus a cosine starts at {sample}");
    }

    #[test]
    fn a_range_is_made_with_the_frame_in_the_formula_and_the_table_grows() {
        let mut table = Table::silent(1);
        // Frame n has harmonic n alone, and z runs from 0 to 1 across the frames made.
        table.harmonic_formula(0, 3, &harmonics("if(h == frame, 1 - z / 2, 0)"), None).unwrap();
        assert_eq!(table.frames(), 4);
        for frame in 0..4 {
            let expected = 1.0 - frame as f64 / 6.0;
            assert!(close(table.harmonic(frame, frame + 1).0, expected, 1e-6));
            assert_eq!(table.measure(frame).harmonics, 1);
        }
        // A frame made past the end leaves the ones between silent.
        table.wave_formula(6, 6, &wave("sin(tau * x) * frames / 7")).unwrap();
        assert_eq!(table.frames(), 7);
        assert_eq!(table.measure(5).peak, 0.0);
        assert!(close(table.harmonic(6, 1).0, 1.0, 1e-5));
        assert_eq!(table.wave_formula(0, MOST_FRAMES, &wave("0")), refused("a table has at most 1024 frames"));
    }

    #[test]
    fn a_formula_reads_the_table_as_it_was() {
        let mut table = Table::silent(2);
        table.harmonic_formula(0, 0, &harmonics("1 / h"), None).unwrap();
        // Every harmonic moved up three places: none feeds on a harmonic already moved.
        table.harmonic_formula(0, 0, &harmonics("amp(h - 3)"), Some(&harmonics("phase(h - 3)"))).unwrap();
        assert_eq!(table.harmonic(0, 3).0, 0.0);
        assert!(close(table.harmonic(0, 4).0, 1.0, 1e-6));
        assert!(close(table.harmonic(0, 7).0, 0.25, 1e-6));
        // The second frame from the first, an octave up and halved; then the first inverted.
        table.wave_formula(1, 1, &wave("wave(2 * x, 1) / 2")).unwrap();
        assert!(close(table.harmonic(1, 8).0, 0.5, 5e-3));
        let before = table.samples(0);
        table.wave_formula(0, 0, &wave("-w")).unwrap();
        let after = table.samples(0);
        assert!(before.iter().zip(&after).all(|(a, b)| (a + b).abs() < 1e-3));
        // With no phase formula, the phases stay.
        table.set_harmonic(0, 5, 0.3, 0.4);
        table.harmonic_formula(0, 0, &harmonics("a * 2"), None).unwrap();
        let (amplitude, phase) = table.harmonic(0, 5);
        assert!(close(amplitude, 0.6, 1e-6) && close(phase, 0.4, 1e-6));
    }

    #[test]
    fn a_harmonic_that_is_only_rounding_has_no_phase_to_keep() {
        // A sine written as a wave leaves a ten-millionth or so in every other harmonic, at
        // whatever phase the rounding fell. A saw then written over it, its phases left as
        // they were, is a saw of sines, 1 - 2x, and not harmonics at those phases.
        let mut table = Table::silent(1);
        table.wave_formula(0, 0, &wave("sin(tau * x)")).unwrap();
        table.harmonic_formula(0, 0, &harmonics("2 / (pi * h)"), None).unwrap();
        // The first, which the sine had, keeps the phase it had, nothing to a rounding.
        for harmonic in 1..MOST_HARMONICS {
            let phase = table.harmonic(0, harmonic).1;
            assert!(phase < 1e-6 || phase > 1.0 - 1e-6, "harmonic {harmonic}: {phase}");
        }
        let samples = table.samples(0);
        for n in [256, 512, 1024, 1536, 1792] {
            let expected = 1.0 - 2.0 * n as f64 / FRAME as f64;
            assert!(close(f64::from(samples[n]), expected, 2e-3), "sample {n}: {}", samples[n]);
        }
    }

    #[test]
    fn what_is_not_a_number_is_refused_and_nothing_changes() {
        let mut table = Table::silent(1);
        table.wave_formula(0, 0, &wave("sin(tau * x)")).unwrap();
        let before = table.clone();
        assert_eq!(table.wave_formula(0, 0, &wave("1 / x")), refused("the formula is not a number at x 0, in frame 1"));
        assert_eq!(
            table.harmonic_formula(0, 1, &harmonics("1 / (h - 2)"), None),
            refused("the formula is not a number at harmonic 2, in frame 1")
        );
        assert_eq!(
            table.harmonic_formula(0, 0, &harmonics("1"), Some(&harmonics("ln(0 - h)"))),
            refused("the formula is not a number at harmonic 1, in frame 1")
        );
        assert_eq!(table, before);
    }

    #[test]
    fn rand_gives_the_same_table_every_time_and_another_for_every_frame() {
        let formula = harmonics("if(h <= 8, rand, 0)");
        let (mut once, mut again) = (Table::silent(1), Table::silent(1));
        once.harmonic_formula(0, 1, &formula, None).unwrap();
        again.harmonic_formula(0, 1, &formula, None).unwrap();
        assert_eq!(once, again);
        assert_ne!(once.harmonic(0, 1), once.harmonic(1, 1));
        assert_ne!(once.harmonic(0, 1), once.harmonic(0, 2));
    }

    #[test]
    fn frames_are_measured() {
        let mut table = Table::silent(1);
        table.wave_formula(0, 0, &wave("0.5 * sin(tau * x)")).unwrap();
        let sine = table.measure(0);
        assert!(close(sine.peak, 0.5, 1e-5));
        assert!(close(sine.rms, 0.5 / std::f64::consts::SQRT_2, 1e-5));
        assert!(close(sine.crest(), std::f64::consts::SQRT_2, 1e-4));
        assert!(close(sine.brightness, 1.0, 1e-6));
        assert_eq!((sine.harmonics, sine.highest), (1, 1));
        // Two harmonics of equal power: the brightness is the mean of their numbers.
        table.harmonic_formula(0, 0, &harmonics("if(h == 2 or h == 6, 0.25, 0)"), None).unwrap();
        let two = table.measure(0);
        assert!(close(two.brightness, 4.0, 1e-6) && close(two.odd, 0.0, 1e-9));
        assert_eq!((two.harmonics, two.highest), (2, 6));
        // A wave that sits above nothing.
        table.wave_formula(0, 0, &wave("0.25")).unwrap();
        let offset = table.measure(0);
        assert!(close(offset.dc, 0.25, 1e-6) && close(offset.rms, 0.25, 1e-6));
        assert_eq!(Table::silent(1).measure(0), Measure::default());
    }

    #[test]
    fn frames_are_sorted_by_a_formula_of_their_measures() {
        let mut table = Table::silent(1);
        // Frames of one harmonic each: 5, 2, 9, 2 (louder), 7.
        for (frame, (harmonic, loud)) in [(5, 1.0), (2, 0.5), (9, 1.0), (2, 1.0), (7, 1.0)].into_iter().enumerate() {
            table.harmonic_formula(frame, frame, &harmonics(&format!("if(h == {harmonic}, {loud}, 0)")), None).unwrap();
        }
        let order =
            |table: &Table| -> Vec<usize> { (0..table.frames()).map(|frame| table.measure(frame).highest).collect() };
        let mut sorted = table.clone();
        sorted.sort(0, 4, &about_frames("brightness"), false).unwrap();
        assert_eq!(order(&sorted), [2, 2, 5, 7, 9]);
        // Alike by the key, they keep their order: the quieter 2 was first.
        assert!(close(sorted.measure(0).peak, 0.5, 1e-5));
        sorted.sort(0, 4, &about_frames("brightness"), true).unwrap();
        assert_eq!(order(&sorted), [9, 7, 5, 2, 2]);
        // Part of the table, by a harmonic's amplitude, and the frames turned round.
        let mut part = table.clone();
        part.sort(1, 3, &about_frames("amp(2)"), false).unwrap();
        assert_eq!(order(&part), [5, 9, 2, 2, 7]);
        let mut turned = table.clone();
        turned.sort(0, 4, &about_frames("-frame"), false).unwrap();
        assert_eq!(order(&turned), [7, 2, 9, 2, 5]);
        assert_eq!(table.sort(0, 5, &about_frames("peak"), false), refused("the table has 5 frames"));
        assert_eq!(
            table.sort(0, 4, &about_frames("1 / (frame - 2)"), false),
            refused("the formula is not a number for frame 2")
        );
    }

    #[test]
    fn frames_are_copied_moved_and_taken_away() {
        let mut table = Table::silent(1);
        table.harmonic_formula(0, 2, &harmonics("if(h == frame, 1, 0)"), None).unwrap();
        let order =
            |table: &Table| -> Vec<usize> { (0..table.frames()).map(|frame| table.measure(frame).highest).collect() };
        table.duplicate(1).unwrap();
        assert_eq!(order(&table), [1, 2, 2, 3]);
        table.move_frame(0, 3).unwrap();
        assert_eq!(order(&table), [2, 2, 3, 1]);
        table.move_frame(3, 1).unwrap();
        assert_eq!(order(&table), [2, 1, 2, 3]);
        table.remove(0, 1).unwrap();
        assert_eq!(order(&table), [2, 3]);
        assert_eq!(table.remove(0, 1), refused("a table keeps at least one frame"));
        assert_eq!(table.remove(1, 2), refused("the table has 2 frames"));
        assert_eq!(table.duplicate(2), refused("the table has 2 frames"));
    }

    #[test]
    fn a_table_resized_is_read_where_an_oscillator_would_read_it() {
        let mut table = Table::silent(1);
        table.harmonic_formula(0, 1, &harmonics("if(h == frame, 1, 0)"), None).unwrap();
        let played = table.to_wavetable();
        table.resize(5).unwrap();
        assert_eq!(table.frames(), 5);
        for frame in 0..5 {
            let position = frame as f32 / 4.0;
            for bin in [1, 2] {
                assert_eq!(table.frames[frame][bin], played.bin_at(position, bin));
            }
        }
        table.resize(1).unwrap();
        assert!(close(table.harmonic(0, 1).0, 1.0, 1e-6));
        assert_eq!(table.resize(0), refused("a table keeps at least one frame"));
        assert_eq!(table.resize(1025), refused("a table has at most 1024 frames"));
    }

    #[test]
    fn a_table_is_brought_to_full_scale_whole_or_frame_by_frame() {
        let mut table = Table::silent(3);
        table.wave_formula(0, 0, &wave("0.5 * sin(tau * x)")).unwrap();
        table.wave_formula(1, 1, &wave("0.25 * sin(tau * x)")).unwrap();
        let mut whole = table.clone();
        whole.normalize(false).unwrap();
        assert!(close(whole.measure(0).peak, 1.0, 1e-5));
        assert!(close(whole.measure(1).peak, 0.5, 1e-5));
        assert_eq!(whole.measure(2).peak, 0.0);
        table.normalize(true).unwrap();
        assert!(close(table.measure(0).peak, 1.0, 1e-5));
        assert!(close(table.measure(1).peak, 1.0, 1e-5));
        assert_eq!(table.measure(2).peak, 0.0);
        assert_eq!(Table::silent(2).normalize(false), refused("the table is silent"));
    }

    #[test]
    fn the_highest_harmonic_has_only_its_cosine() {
        let mut table = Table::silent(1);
        table.set_harmonic(0, MOST_HARMONICS, 0.5, 0.25);
        let (amplitude, phase) = table.harmonic(0, MOST_HARMONICS);
        assert!(close(amplitude, 0.5, 1e-6) && phase == 0.25);
        let samples = table.samples(0);
        assert!(close(f64::from(samples[0]), 0.5, 1e-5) && close(f64::from(samples[1]), -0.5, 1e-5));
        // As a sine it is nothing at every sample, and so nothing.
        table.set_harmonic(0, MOST_HARMONICS, 0.5, 0.0);
        assert_eq!(table.harmonic(0, MOST_HARMONICS).0, 0.0);
    }

    /// Every harmonic's amplitude in dB against the slope, relative to the first's.
    fn against_slope(table: &Table, frame: usize, slope: f64) -> Vec<f64> {
        let power = slope / (20.0 * std::f64::consts::LOG10_2);
        let first = table.harmonic(frame, 1).0;
        (1..MOST_HARMONICS)
            .map(|h| 20.0 * (table.harmonic(frame, h).0 / first / (h as f64).powf(power)).log10())
            .collect()
    }

    fn power(table: &Table, frame: usize) -> f64 {
        (1..=MOST_HARMONICS).map(|h| table.harmonic(frame, h).0.powi(2)).sum()
    }

    #[test]
    fn flattening_brings_a_tilted_saw_to_the_slope_and_keeps_its_power_and_phases() {
        // A saw tilted 3 dB an octave brighter, every harmonic at a phase of its own.
        let mut table = Table::silent(2);
        let tilted = "h ^ -0.5";
        table.harmonic_formula(0, 1, &harmonics(tilted), Some(&harmonics("frac(h * 0.618)"))).unwrap();
        let before = table.clone();
        // At a width of nothing each harmonic is its own measure, and the slope is met exactly.
        table.flatten(0, 0, -6.0206, 1.0, 0.0).unwrap();
        assert!(against_slope(&table, 0, -6.0206).iter().all(|db| db.abs() < 1e-3));
        assert!(close(power(&table, 0), power(&before, 0), 1e-6 * power(&before, 0)));
        for h in [1, 2, 7, 300] {
            assert!(close(table.harmonic(0, h).1, before.harmonic(0, h).1, 1e-5), "harmonic {h}");
        }
        // The frame not flattened is as it was.
        assert_eq!(table.frames[1], before.frames[1]);
        // At a half octave the slope is met to a fraction of a dB, the window's own tilt.
        let mut wide = before.clone();
        wide.flatten(0, 0, -6.0206, 1.0, 0.5).unwrap();
        let worst = against_slope(&wide, 0, -6.0206).iter().fold(0.0f64, |w, db| w.max(db.abs()));
        assert!(worst < 0.5, "{worst} dB");
        // Half the amount is half the way, in dB.
        let mut half = before.clone();
        half.flatten(0, 0, -6.0206, 0.5, 0.0).unwrap();
        let tilt = |t: &Table| 20.0 * (t.harmonic(0, 512).0 / t.harmonic(0, 1).0).log10();
        let (from, to) = (tilt(&before), tilt(&table));
        assert!(close(tilt(&half), (from + to) / 2.0, 1e-3), "{} {from} {to}", tilt(&half));
    }

    #[test]
    fn flattening_keeps_what_is_finer_than_its_width_and_does_nothing_at_no_amount() {
        // A saw with every third harmonic gone, and the rest every other one 6 dB down.
        let mut table = Table::silent(1);
        let comb = "if(h % 3 == 0, 0, if(h % 2 == 0, 0.5, 1) / h)";
        table.harmonic_formula(0, 0, &harmonics(comb), None).unwrap();
        let before = table.clone();
        table.flatten(0, 0, -6.0206, 0.0, 1.0).unwrap();
        assert_eq!(table, before);
        // Already on the slope, taken over an octave: the holes stay holes and the pattern stays.
        table.flatten(0, 0, -6.0206, 1.0, 1.0).unwrap();
        for h in (3..300).step_by(3) {
            assert!(table.harmonic(0, h).0 <= SILENT, "harmonic {h}");
        }
        for h in [100usize, 103, 199, 202] {
            let ratio = table.harmonic(0, h + 1).0 / table.harmonic(0, h).0;
            let was = before.harmonic(0, h + 1).0 / before.harmonic(0, h).0;
            assert!(close(ratio, was, 0.02 * was), "{h}: {ratio} not {was}");
        }
    }

    #[test]
    fn flattening_refuses_what_it_cannot_do() {
        let mut table = Table::silent(2);
        assert!(table.flatten(0, 2, -6.0, 1.0, 0.5).is_err());
        assert!(table.flatten(1, 0, -6.0, 1.0, 0.5).is_err());
        assert!(table.flatten(0, 1, -60.0, 1.0, 0.5).is_err());
        assert!(table.flatten(0, 1, -6.0, 1.5, 0.5).is_err());
        assert!(table.flatten(0, 1, -6.0, 1.0, f64::NAN).is_err());
        // Silence stays silence.
        table.flatten(0, 1, -6.0, 1.0, 0.5).unwrap();
        assert_eq!(table, Table::silent(2));
    }
}

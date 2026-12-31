//! An Electra X preset made into a CalmSynth patch: the steps that build it on the saw patch
//! (calmsynth_steps::Step, each one of the command line's own edits), and a report of what was made
//! of each part and what was left out. docs/cli/import-electra.md says what is made; docs/electra.md
//! the plan.
//!
//! Each layer that is on is made in the patch, its oscillators summed into the layer's amp, a gain
//! the volume envelope moves, and the layers into the voice sum, at the master volume. The
//! oscillators' wavetables are Electra's own, read from the player's Electra folder (`Places`) and
//! written as plain WAVs of 2048-sample frames for the patch to load and keep.
//!
//! A control from 0 to 1 that Electra shows as one of a list is the list's entry `round(v * 128)`
//! for a type, and its own steps for the rest (`steps`), as its display shows them.

use crate::Preset;
use calmsynth_dsp::electra::noise::Colour;
use calmsynth_steps::{Import, Maker, Step};
use std::path::{Path, PathBuf};

/// Electra's wavetables, in the order its WTWave control has them.
pub const TABLES: [&str; 36] = [
    "VA_Triangle_Saw",
    "VA_Square_Impulse",
    "FM_Waveforms",
    "PD_Sine_Saw",
    "PD_Sine_Square",
    "PD_Parabol_Double",
    "PD_RES_Asym",
    "PD_RES_Sym",
    "RES_Analogfilter",
    "RES_Laser",
    "SNC_Saw",
    "SNC_Square",
    "WT_Sine",
    "WT_NSquare",
    "WT_Organ",
    "WT_Bell",
    "WT_Combsaw",
    "FX_Bitnoise",
    "EL_DoubleSaw",
    "EL_SquareSaw",
    "EL_Alpha1",
    "EL_Alpha2",
    "NO_NoisySquare",
    "NO_NoisySaw",
    "FM_SawAdd",
    "FM_SquareAdd",
    "FM_ImpulseAdd",
    "FM_PrimePairs",
    "WT_Waves1",
    "WT_Waves2",
    "WT_Waves3",
    "WT_Waves4",
    "WT_Waves5",
    "WT_Waves6",
    "WT_Waves7",
    "WT_Waves8",
];

/// The oscillator types, as SynType has them.
pub const TYPES: [&str; 6] = ["wavetable", "hypersaw", "noise", "sample", "custom wave", "analog"];

/// Electra's ratios for its intervals, as Interv has them: 1, 6/5, 5/4, 4/3, 3/2, 5/3, 7/4.
pub const INTERVALS: [f64; 7] = [1.0, 1.2, 1.25, 4.0 / 3.0, 1.5, 5.0 / 3.0, 1.75];

/// The level Electra plays a table at, against the table's own: a sine of WT_Sine, whose peak is
/// 0.531, plays at 0.4595 with its oscillator, layer, and master at full, 50, and 50.
pub const LEVEL: f64 = 0.8655;

/// Where Electra's data is, and a folder for the files an import writes.
pub struct Places {
    /// Folders holding ElectraX_data, in order.
    pub roots: Vec<PathBuf>,
    pub scratch: PathBuf,
}

impl Places {
    /// The folders above the preset that hold ElectraX_data, as the factory sounds sit beside it;
    /// beside the plugin that ELECTRA_X names; and a scratch folder.
    pub fn usual(preset: &Path, scratch: PathBuf) -> Places {
        let mut roots = Vec::new();
        let mut at = preset.parent();
        while let Some(folder) = at {
            if folder.join("ElectraX_data").is_dir() {
                roots.push(folder.to_path_buf());
            }
            at = folder.parent();
        }
        if let Some(plugin) = std::env::var_os("ELECTRA_X") {
            if let Some(folder) = Path::new(&plugin).parent() {
                roots.push(folder.to_path_buf());
            }
        }
        Places { roots, scratch }
    }

    /// A file of ElectraX_data by its name, where it is found.
    pub fn data(&self, file: &str) -> Option<PathBuf> {
        self.roots.iter().map(|root| root.join("ElectraX_data").join(file)).find(|path| path.is_file())
    }
}

/// The entry of a list a type control picks: `round(v * 128)`.
pub fn pick(v: f32) -> usize {
    (v * 128.0).round().max(0.0) as usize
}

/// A control's step of `count`, as Electra's display divides its range: `floor(v * count)`.
pub fn steps(v: f32, count: usize) -> usize {
    ((v * count as f32).floor().max(0.0) as usize).min(count - 1)
}

/// Electra's octave, -4 to 4.
pub fn octave(v: f32) -> i32 {
    steps(v, 9) as i32 - 4
}

/// Electra's semitone, 0 to 12.
pub fn semitone(v: f32) -> i32 {
    steps(v, 13) as i32
}

/// Electra's detune in cents, -100 to 100.
pub fn cents(v: f32) -> f64 {
    200.0 * v as f64 - 100.0
}

/// Electra's key follow as a key tracking: Key -12 to Key 11 are n/12, Fixed nothing, Keyfol. all.
/// Its display steps are uneven; these are where each begins.
pub fn tracking(v: f32) -> f64 {
    const STARTS: [f32; 25] = [
        0.0, 0.0234, 0.0625, 0.1055, 0.1484, 0.1914, 0.2305, 0.2734, 0.3125, 0.3555, 0.3984, 0.4414, 0.4609, 0.5469,
        0.5625, 0.6055, 0.6484, 0.6914, 0.7305, 0.7734, 0.8125, 0.8555, 0.8984, 0.9414, 0.9805,
    ];
    let k = STARTS.iter().rposition(|&s| v + 1e-4 >= s).unwrap_or(0);
    match k {
        0..=11 => (k as f64 - 12.0) / 12.0,
        12 => 0.0,
        24 => 1.0,
        _ => (k as f64 - 12.0) / 12.0,
    }
}

/// The top of a volume the matrix moves, in amplitude, where Electra stops its control at 100:
/// an oscillator's 1; none for other modules. A filter's volume goes past its ends (measured).
fn limited(module: &str) -> Option<f64> {
    let words: Vec<&str> = module.split(' ').collect();
    match words.as_slice() {
        [layer, "osc", _, "volume"] if layer.starts_with('L') => Some(1.0),
        _ => None,
    }
}

/// Electra's levels: an oscillator's volume is its amplitude; a layer's, and the master volume,
/// are 1 at 50 and four times that at 100, (2 v)^2.
pub fn squared(v: f32) -> f64 {
    let x = 2.0 * v as f64;
    x * x
}

/// The table a WTWave control picks, its first band's frames as a WAV of 2048-sample frames, as
/// the patch loads it. Electra's .va keeps each table as 8 bands, each its frames in turn, the
/// first with every harmonic.
pub fn table_wav(va: &Path) -> Result<Vec<u8>, String> {
    let mut reader = hound::WavReader::open(va).map_err(|e| format!("{}: {e}", va.display()))?;
    let samples: Vec<i16> = reader.samples::<i16>().collect::<Result<_, _>>().map_err(|e| e.to_string())?;
    let frames = samples.len() / crate::WAVE;
    if frames < 8 || frames % 8 != 0 {
        return Err(format!("{} holds {frames} frames, not 8 bands of them", va.display()));
    }
    let first = &samples[..frames / 8 * crate::WAVE];
    let mut bytes = std::io::Cursor::new(Vec::new());
    {
        let spec = hound::WavSpec { channels: 1, sample_rate: 44_100, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut writer = hound::WavWriter::new(&mut bytes, spec).map_err(|e| e.to_string())?;
        for &s in first {
            writer.write_sample(s).map_err(|e| e.to_string())?;
        }
        writer.finalize().map_err(|e| e.to_string())?;
    }
    Ok(bytes.into_inner())
}

/// How far the ring modulator multiplies at full: the product of the two filters' outputs times
/// this, times the ring control squared, its DC blocked, at a layer volume of 0.5 and the volume
/// envelope at 1 (measured, work/electra rg1.py).
const RING_DEPTH: f64 = 14.1;
/// Below this layer volume the matrix's volume slots count from REFERENCE_VOLUME, so that a layer
/// silent at rest can be raised by them.
const VOLUME_FLOOR: f64 = 0.05;
const REFERENCE_VOLUME: f64 = 0.5;
/// The ring modulator's depth with the filters in series, as a share of its depth in parallel:
/// 0.75 dB under, once the product's DC is blocked.
const RING_SERIES: f64 = 0.92;

/// What Electra's output is of a table's value, as measured: VA_Triangle_Saw's first and last
/// frames play at 0.8645 of the table's level. The generated waves are made to that.
const ELECTRA_GAIN: f32 = 0.8645;

/// What Electra's output is of a sample's value, against a table's.
const SAMPLE_GAIN: f32 = 1.0;
/// Electra's FM onto a sample, in cycles of the note a unit of the modulator (as the import makes
/// it) at full amount: how far the sample is read ahead or behind. Measured from C4 to C6 as a
/// slow sine moves a looped tone's phase, 0.77 to 0.87 cycles of the note at full amount, the
/// same share of it at any pitch and any rate of the sine (work/electra fms12.py, fms13.py).
const SAMPLE_FM: f32 = 2.98;

/// The frames a custom wave's or a pulse's Pw is made over.
const WARPS: usize = 64;

/// A hypersaw's wave: each voice's.
#[derive(Clone, Copy, PartialEq)]
enum Voice {
    Saw,
    Square,
    /// A saw with its first eight harmonics stronger, falling as n to the -0.6, as the noise
    /// kinds and the supersaws measure.
    Bright,
}

impl Voice {
    /// One cycle of it at `rms`.
    fn frame(self, rms: f32) -> Vec<f32> {
        let w = crate::WAVE;
        let mut x: Vec<f32> = match self {
            Voice::Saw => (0..w).map(|i| 1.0 - 2.0 * i as f32 / w as f32).collect(),
            Voice::Square => (0..w).map(|i| if i < w / 2 { 1.0 } else { -1.0 }).collect(),
            Voice::Bright => (0..w)
                .map(|i| {
                    let t = std::f32::consts::TAU * i as f32 / w as f32;
                    (1..=300).map(|h| (h as f32 * t).sin() * if h <= 8 { (h as f32).powf(-0.6) } else { 8f32.powf(0.4) / h as f32 }).sum()
                })
                .collect(),
        };
        let now = (x.iter().map(|v| v * v).sum::<f32>() / w as f32).sqrt().max(1e-9);
        x.iter_mut().for_each(|v| *v *= rms / now);
        x
    }
}

/// A hypersaw wave as SSWave has it: its voices, the cents its outermost voices are at Pw 100,
/// each voice's wave, and Electra's level in dB with Pw at 100.
struct Hyper {
    index: usize,
    name: &'static str,
    voices: usize,
    cents: f64,
    wave: Voice,
    level: f32,
}

/// Electra's hypersaw waves as measured on a C3 (docs/electra.md, section 5.2). Multinoise and
/// the noise kinds' noise is left out; their voices are kept.
const HYPERSAWS: [Hyper; 12] = [
    Hyper { index: 0, name: "Saw 3x", voices: 3, cents: 53.0, wave: Voice::Saw, level: -16.6 },
    Hyper { index: 1, name: "Multinoise", voices: 7, cents: 163.0, wave: Voice::Saw, level: -18.8 },
    Hyper { index: 2, name: "Pulse 6x", voices: 6, cents: 163.0, wave: Voice::Saw, level: -17.6 },
    Hyper { index: 3, name: "Hypersaw", voices: 3, cents: 87.0, wave: Voice::Saw, level: -16.7 },
    Hyper { index: 4, name: "Hypersaw", voices: 5, cents: 87.0, wave: Voice::Saw, level: -16.1 },
    Hyper { index: 5, name: "Hypersaw", voices: 7, cents: 87.0, wave: Voice::Saw, level: -17.1 },
    Hyper { index: 6, name: "Hypersaw", voices: 9, cents: 87.0, wave: Voice::Saw, level: -17.9 },
    Hyper { index: 7, name: "Hypersquare", voices: 9, cents: 87.0, wave: Voice::Square, level: -19.1 },
    Hyper { index: 8, name: "Hypernoise", voices: 9, cents: 87.0, wave: Voice::Bright, level: -19.4 },
    Hyper { index: 9, name: "Supersaw", voices: 5, cents: 108.0, wave: Voice::Bright, level: -18.7 },
    Hyper { index: 10, name: "Supersaw", voices: 5, cents: 108.0, wave: Voice::Bright, level: -18.2 },
    Hyper { index: 11, name: "Supernoise", voices: 5, cents: 108.0, wave: Voice::Bright, level: -17.8 },
];

/// What one of Electra's noises is: noise of a colour, or, for five that measure as tones, a
/// wave of harmonics (each its number and dB) this many semitones from the pitch.
#[derive(Clone, Copy)]
enum Sound {
    Colour(Colour),
    Wave(f64, &'static [(usize, f32)]),
}

/// A noise as NoiWave has it: what it is, as fitted, and Electra's level in dB.
struct Noise {
    name: &'static str,
    sound: Sound,
    level: f32,
}

/// Fractal 1: the odd harmonics of half the pitch, falling away.
const FRACTAL_1: [(usize, f32); 21] = [(1, -0.0), (3, -0.4), (5, -1.1), (7, -2.1), (9, -3.5), (11, -5.2), (13, -7.3), (15, -9.7), (17, -12.4), (19, -15.6), (21, -19.0), (23, -22.8), (25, -26.9), (27, -31.4), (29, -36.2), (31, -41.4), (33, -46.9), (35, -52.8), (37, -59.0), (39, -65.5), (41, -72.4)];

/// Electra's noises by index, fitted to their spectra at C2, C3, and C4: the noises to their
/// colours, and the tones to their waves on a C3 (docs/electra.md, section 5.2).
const NOISES: [Noise; 14] = [
    Noise { name: "White", sound: Sound::Colour(Colour::White), level: -13.7 },
    Noise { name: "Lowpass", sound: Sound::Colour(Colour::Resonant(1.0, 1.1)), level: -14.5 },
    Noise { name: "Bandpass", sound: Sound::Colour(Colour::Band(1.0, 1.1)), level: -14.2 },
    Noise { name: "Random", sound: Sound::Colour(Colour::Soft(0.5)), level: -15.6 },
    Noise { name: "Random R", sound: Sound::Colour(Colour::Low(0.5)), level: -14.8 },
    Noise { name: "Digital", sound: Sound::Colour(Colour::Soft(0.5)), level: -14.5 },
    Noise { name: "Bandlimited", sound: Sound::Colour(Colour::Square(0.0)), level: -13.5 },
    Noise { name: "Synced", sound: Sound::Colour(Colour::White), level: -19.1 },
    Noise { name: "Fractal 1", sound: Sound::Wave(-12.0, &FRACTAL_1), level: -19.7 },
    Noise { name: "Fractal 2", sound: Sound::Wave(11.65, &[(1, 0.0)]), level: -15.6 },
    Noise { name: "Fractal 3", sound: Sound::Wave(24.0, &[(1, 0.0), (2, -14.0)]), level: -11.6 },
    Noise { name: "Fractal 4", sound: Sound::Wave(0.0, &[(1, 0.0), (3, -19.1), (5, -27.96), (7, -33.8), (9, -38.2), (11, -41.7), (13, -44.6), (15, -47.0)]), level: -16.4 },
    Noise { name: "Pink", sound: Sound::Colour(Colour::Pink), level: -13.8 },
    Noise { name: "8Bit", sound: Sound::Colour(Colour::Soft(0.5)), level: -16.9 },
];

/// One cycle of harmonics, each its number and dB, in sine phase, at `rms`.
fn harmonics_frame(harmonics: &[(usize, f32)], rms: f32) -> Vec<f32> {
    let w = crate::WAVE;
    let mut x: Vec<f32> = (0..w)
        .map(|i| {
            let t = std::f32::consts::TAU * i as f32 / w as f32;
            harmonics.iter().map(|&(n, db)| (n as f32 * t).sin() * 10f32.powf(db / 20.0)).sum()
        })
        .collect();
    let now = (x.iter().map(|v| v * v).sum::<f32>() / w as f32).sqrt().max(1e-9);
    x.iter_mut().for_each(|v| *v *= rms / now);
    x
}

/// An analog wave's shape.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Saw,
    SawUp,
    Square,
    Triangle,
    Sine,
    HalfSine,
    /// A pulse this share of the cycle high.
    Pulse(f32),
    /// A pulse its Pw narrows from a square at 0 to nothing at 100.
    PulseWidth,
    /// This one of the measured waves in analog_waves.bin.
    Measured(usize),
}

/// Electra's analog waves 5, 9, 10, 13, 16 (unused), 17, 18 and 19 as measured (work/electra anaw2.py):
/// for each, its first 512 harmonics on a held low note, each a level and a phase as f32s, the
/// level against the saw's first harmonic and the phase against the saw's own at that harmonic,
/// so that what Electra's DC blocker takes from the low ones drops out.
const ANALOG_WAVES: &[u8] = include_bytes!("analog_waves.bin");
const MEASURED_HARMONICS: usize = 512;

/// A measured wave's harmonic `k` (from 1): its level and phase.
fn measured_harmonic(slot: usize, k: usize) -> (f32, f32) {
    let at = ((slot * MEASURED_HARMONICS + k - 1) * 2) * 4;
    let f = |i: usize| f32::from_le_bytes(ANALOG_WAVES[i..i + 4].try_into().unwrap());
    (f(at), f(at + 4))
}

impl Shape {
    /// One cycle of it, its first harmonic `h1` high.
    /// For a measured wave, `h1` is the saw's first harmonic, which its levels are against.
    fn frame_with_h1(self, h1: f32) -> Vec<f32> {
        let w = crate::WAVE;
        let t = |i: usize| i as f32 / w as f32;
        if let Shape::Measured(slot) = self {
            let parts: Vec<(f32, f32)> = (1..=MEASURED_HARMONICS.min(w / 2 - 1)).map(|k| measured_harmonic(slot, k)).collect();
            return (0..w)
                .map(|i| {
                    let a = std::f32::consts::TAU * t(i);
                    h1 * parts.iter().enumerate().map(|(j, &(level, phase))| level * ((j + 1) as f32 * a + phase).sin()).sum::<f32>()
                })
                .collect();
        }
        let mut x: Vec<f32> = (0..w)
            .map(|i| match self {
                Shape::Saw => 1.0 - 2.0 * t(i),
                Shape::SawUp => 2.0 * t(i) - 1.0,
                Shape::Square | Shape::PulseWidth => if t(i) < 0.5 { 1.0 } else { -1.0 },
                Shape::Triangle => 1.0 - 4.0 * (t(i) - 0.5).abs(),
                // Electra's is a little bent: its third harmonic at -34 dB, its fifth at -48.
                Shape::Sine => {
                    let a = std::f32::consts::TAU * t(i);
                    a.sin() + 0.02 * (3.0 * a).sin() + 0.004 * (5.0 * a).sin()
                }
                Shape::HalfSine => (std::f32::consts::TAU * t(i)).sin().max(0.0),
                Shape::Pulse(width) => if t(i) < width { 1.0 } else { 0.0 },
                Shape::Measured(_) => unreachable!(),
            })
            .collect();
        let mean = x.iter().sum::<f32>() / w as f32;
        x.iter_mut().for_each(|v| *v -= mean);
        let (s, c) = x.iter().enumerate().fold((0.0, 0.0), |(s, c), (i, &v)| {
            let a = std::f32::consts::TAU * t(i);
            (s + v * a.sin(), c + v * a.cos())
        });
        let now = (2.0 / w as f32 * (s * s + c * c).sqrt()).max(1e-9);
        x.iter_mut().for_each(|v| *v *= h1 / now);
        x
    }
}

/// A pulse `width` of the cycle high, without its mean, `amplitude` either way of a square.
fn pulse(width: f32, amplitude: f32) -> Vec<f32> {
    let w = crate::WAVE;
    let high = (width * w as f32).round() as usize;
    let mean = (2.0 * high as f32 / w as f32 - 1.0) * amplitude;
    (0..w).map(|i| if i < high { amplitude } else { -amplitude } - mean).collect()
}

/// An analog wave as AnaWave has it: its shape and Electra's first harmonic on a C3 (for the
/// pulse its Pw narrows, its height either way).
struct Analog {
    index: usize,
    name: &'static str,
    shape: Shape,
    level: f32,
}

/// Electra's analog waves as measured; the rest, which no factory preset uses, are not made: 12
/// and 14 swell and fade as they are held, 16's measure falls 12 dB short above 6 kHz, and 20 is
/// empty.
const ANALOGS: [Analog; 17] = [
    Analog { index: 0, name: "Saw", shape: Shape::Saw, level: 0.287 },
    Analog { index: 1, name: "Square", shape: Shape::Square, level: 0.293 },
    Analog { index: 2, name: "Triangle", shape: Shape::Triangle, level: 0.363 },
    Analog { index: 3, name: "Sine", shape: Shape::Sine, level: 0.434 },
    Analog { index: 4, name: "Half Sine", shape: Shape::HalfSine, level: 0.215 },
    Analog { index: 6, name: "Pulse 25%", shape: Shape::Pulse(0.25), level: 0.205 },
    Analog { index: 7, name: "Pulse PW", shape: Shape::PulseWidth, level: 0.222 },
    Analog { index: 11, name: "Pulse 1/4", shape: Shape::Pulse(0.25), level: 0.2 },
    Analog { index: 15, name: "Saw Inverse", shape: Shape::SawUp, level: 0.285 },
    // Measured the same as the square, harmonic for harmonic and in level.
    Analog { index: 8, name: "Pulse 1/2", shape: Shape::Square, level: 0.293 },
    Analog { index: 5, name: "Comb", shape: Shape::Measured(0), level: 0.287 },
    Analog { index: 9, name: "9", shape: Shape::Measured(1), level: 0.287 },
    Analog { index: 10, name: "10", shape: Shape::Measured(2), level: 0.287 },
    Analog { index: 13, name: "13", shape: Shape::Measured(3), level: 0.287 },
    Analog { index: 17, name: "Comb 2", shape: Shape::Measured(5), level: 0.287 },
    Analog { index: 18, name: "Comb 3", shape: Shape::Measured(6), level: 0.287 },
    Analog { index: 19, name: "Impulse", shape: Shape::Measured(7), level: 0.287 },
];

/// A custom wave bent by Pw, as measured: the wave's first half squeezed into the first
/// (1 - Pw) / 2 of the cycle and its second half spread over the rest.
fn warped(wave: &[f32], pw: f32) -> Vec<f32> {
    let n = wave.len().max(1);
    let middle = (0.5 * (1.0 - pw)).max(0.01);
    (0..crate::WAVE)
        .map(|i| {
            let t = i as f32 / crate::WAVE as f32;
            let from = if t < middle { 0.5 * t / middle } else { 0.5 + 0.5 * (t - middle) / (1.0 - middle) };
            let at = from * n as f32;
            let k = at.floor() as usize % n;
            let f = at - at.floor();
            wave[k] * (1.0 - f) + wave[(k + 1) % n] * f
        })
        .collect()
}

/// Frames of one cycle each as a WAV of 16-bit frames, as the patch loads a table.
fn frames_wav(frames: &[Vec<f32>]) -> Result<Vec<u8>, String> {
    let samples: Vec<i16> = frames.iter().flatten().map(|v| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16).collect();
    wav16(&samples, 44_100)
}

/// A preset's sample as a WAV at its rate.
fn sample_wav(sample: &crate::Sample) -> Result<Vec<u8>, String> {
    wav16(&sample.frames, sample.rate.max(1))
}

fn wav16(samples: &[i16], rate: u32) -> Result<Vec<u8>, String> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    {
        let spec = hound::WavSpec { channels: 1, sample_rate: rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut writer = hound::WavWriter::new(&mut bytes, spec).map_err(|e| e.to_string())?;
        for &s in samples {
            writer.write_sample(s).map_err(|e| e.to_string())?;
        }
        writer.finalize().map_err(|e| e.to_string())?;
    }
    Ok(bytes.into_inner())
}

/// The seconds of Electra's time law.
fn time(v: f32) -> f64 {
    f64::from(calmsynth_dsp::electra::envelope::seconds(v))
}

/// Electra's matrix sources by index: a module's output, and the source's value at the ends of
/// that output's range, as Electra's matrix hears it.
#[derive(Clone)]
enum Source {
    Output { module: String, output: &'static str, lo: f64, hi: f64 },
    /// Static: always 1.
    Static,
}

/// The arp's beat multiples, as ArpSpeed has them.
const ARP_SPEEDS: [f64; 13] =
    [0.25, 1.0 / 3.0, 0.5, 2.0 / 3.0, 1.0, 4.0 / 3.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0, 16.0];

/// An arp chord by ArpChord's index: its numbers, whether they count steps of C major rather
/// than semitones, and Electra's name for it; none for Key and the empty places.
fn arp_chord(index: usize) -> Option<(&'static str, bool, &'static str)> {
    Some(match index {
        2 => ("0 2 4", true, "Triad"),
        3 => ("0 2 4 7", true, "Chord B"),
        4 => ("0 2 4 7 9 11", true, "Chord C"),
        5 => ("0 7 9 11", true, "Chord D"),
        6 => ("0 4 7 9 11 14 16 18", true, "Chord E"),
        8 => ("0 4", true, "Fifth 2"),
        9 => ("0 4 7", true, "Fifth 3"),
        10 => ("0 4 7 11", true, "Fifth 4"),
        12 => ("0 2", true, "Third 2"),
        13 => ("0 2 7", true, "Third 3"),
        14 => ("0 7 9", true, "Third Oc"),
        15 => ("0 2 7 9", true, "Third 4"),
        17 => ("0 3", false, "Minor 2"),
        18 => ("0 3 7", false, "Minor 3"),
        19 => ("0 3 7 12", false, "Minor 4"),
        21 => ("0 4", false, "Major 2"),
        22 => ("0 4 7", false, "Major 3"),
        23 => ("0 4 7 12", false, "Major 4"),
        _ => return None,
    })
}

/// An arp step's transpose, as ArpStp has them by index, and whether Electra slides to it.
fn arp_semitones(index: usize) -> (f64, bool) {
    const UP: [i32; 17] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 16, 17, 19, 24];
    const DOWN: [i32; 16] = [-24, -19, -17, -16, -12, -11, -10, -9, -8, -7, -6, -5, -4, -3, -2, -1];
    const SLIDES: [i32; 18] = [-24, -12, -7, -6, -5, -4, -3, -2, -1, 1, 2, 3, 4, 5, 6, 7, 12, 24];
    const HIGH: [i32; 20] = [13, 14, 15, 18, 20, 21, 22, 23, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36];
    const LOW: [i32; 20] = [-36, -35, -34, -33, -32, -31, -30, -29, -28, -27, -26, -25, -23, -22, -21, -20, -18, -15, -14, -13];
    match index {
        0..=16 => (f64::from(UP[index]), false),
        17..=32 => (f64::from(DOWN[index - 17]), false),
        34..=51 => (f64::from(SLIDES[index - 34]), true),
        53..=72 => (f64::from(HIGH[index - 53]), false),
        73..=92 => (f64::from(LOW[index - 73]), false),
        _ => (0.0, false),
    }
}

struct Builder<'a> {
    preset: &'a Preset,
    places: &'a Places,
    m: Maker,
    written: usize,
    /// Each oscillator made and its type, as SynType has them.
    kinds: Vec<(String, usize)>,
    /// Each hypersaw and the cents its detune moves for one unit of Pw, where it rests.
    hypersaws: Vec<(String, f64)>,
    /// Semitones an oscillator plays from its controls' pitch, as Electra's tonal noises do.
    pitch_offsets: Vec<(String, f64)>,
    /// Each matrix slot made of a layer: its number, source, and what it moves, and how far a
    /// unit.
    resolved: Vec<(usize, Source, Vec<(String, &'static str, f64)>)>,
    /// The slots that move another slot: number, source, amount, and the slot.
    later: Vec<(usize, Source, f64, usize)>,
    /// The layer's slots that are not made though they move something in Electra.
    unmade: Vec<usize>,
    /// How the layer's insert effect's inputs move with its mix and controls (0 the mix, 1 to 4
    /// the controls): the input, and its change for a whole unit of the control.
    fx_slopes: Vec<(usize, String, &'static str, f64)>,
    /// Each sample oscillator's length in seconds.
    sample_lengths: Vec<(String, f64)>,
    /// The distortions made.
    distortions: Vec<String>,
    /// The oscillators another FMs.
    fm_carriers: Vec<String>,
    /// The samplers FM'd whose amount a matrix slot moves, through a function's x.
    sample_fm: Vec<String>,
    /// Each sample oscillator's tone module.
    tones: Vec<(String, String)>,
    /// The fixed level gains made, after the oscillators that need them.
    levels: Vec<String>,
    /// Rests set at the end of a layer, after the matrix's Static has added to them.
    rests: Vec<(String, String, f64)>,
    /// The flow the layers being made go into, with voices of its own, and their note: none and
    /// the patch's, but for layers Electra arpeggiates otherwise than the first that arpeggiates.
    flow: Option<String>,
    note: String,
    /// The matrix slots moving the volume of the layer being made, so far.
    volume_slots: usize,
    /// The layers' amps made.
    amps: Vec<String>,
    /// The volumes the matrix moves through a function that stops them at their ends.
    limits: Vec<String>,
}

impl Builder<'_> {
    /// Everything of a layer's arp, as bits: two layers play alike where theirs are the same.
    fn arp_settings(&self, layer: usize) -> Vec<u32> {
        crate::NAMES[crate::GLOBALS..crate::GLOBALS + crate::LAYER]
            .iter()
            .filter(|n| n.starts_with("Arp"))
            .map(|n| self.p(layer, n).to_bits())
            .collect()
    }

    /// A module into the flow of the layers being made.
    fn add(&mut self, kind: &str, name: &str) {
        let flow = self.flow.clone();
        self.m.add(kind, name, flow.as_deref());
    }

    /// A function into the flow of the layers being made.
    fn function(&mut self, name: &str, formula: &str) {
        let flow = self.flow.clone();
        self.m.function(name, formula, flow.as_deref());
    }

    fn p(&self, layer: usize, name: &str) -> f32 {
        self.preset.layer_named(layer, name)
    }

    fn rest(&mut self, module: &str, input: &str, v: f64) {
        match self.rests.iter_mut().find(|(m, i, _)| m == module && i == input) {
            Some(r) => r.2 = v,
            None => self.rests.push((module.into(), input.into(), v)),
        }
    }

    fn add_to_rest(&mut self, module: &str, input: &str, v: f64) {
        match self.rests.iter_mut().find(|(m, i, _)| m == module && i == input) {
            Some(r) => r.2 += v,
            None => self.rests.push((module.into(), input.into(), v)),
        }
    }

    /// Envelope `k` (1 volume, 2 filter, 3 and 4 aux) of a layer, named `name`.
    fn envelope(&mut self, layer: usize, k: usize, name: &str) {
        self.add("envelope (Electra X)", name);
        let q = |s: &str| format!("{s}{k}");
        let (a, h, d, s, r, shape) = (
            self.p(layer, &q("EnvA")),
            self.p(layer, &q("EnvH")),
            self.p(layer, &q("EnvD")),
            self.p(layer, &q("EnvS")),
            self.p(layer, &q("EnvR")),
            self.p(layer, &q("EnvShap")),
        );
        // Rests, so the matrix can add to them.
        self.rest(name, "attack", time(a));
        self.rest(name, "hold", time(h));
        self.rest(name, "decay", time(d));
        self.rest(name, "sustain", f64::from(s));
        self.rest(name, "release", time(r));
        self.m.set(name, "shape", f64::from(shape));
    }

    /// LFO `k` (1 to 3) of a layer, named `name`.
    fn lfo(&mut self, layer: usize, k: usize, name: &str) {
        use calmsynth_dsp::electra::lfo::{beats, hertz};
        self.add("LFO (Electra X)", name);
        let wave = pick(self.p(layer, &format!("LfoWave{k}")));
        let (chosen, made) = match wave {
            0 => ("off", true),
            2 => ("sine", true),
            3 => ("triangle", true),
            4 => ("saw up", true),
            5 => ("saw down", true),
            6 => ("square", true),
            8 => ("random", true),
            9 => ("smooth random", true),
            13 => ("fade out", true),
            14 => ("fade in", true),
            15 => ("fade in and out", true),
            16 => ("fade step", true),
            1 | 7 | 12 | 18 | 26 => ("off", true),
            10 => ("digital", true),
            11 => ("band-limited random", true),
            17 => ("fade step 2", true),
            19 => ("square 1/8", true),
            20 => ("square 1/4", true),
            21 => ("square 1/3", true),
            22 => ("square 1/2", true),
            23 => ("square 2/3", true),
            24 => ("square 3/4", true),
            25 => ("square 7/8", true),
            27 => ("stairs 4 up", true),
            28 => ("stairs 8 up", true),
            29 => ("stairs 4 down", true),
            30 => ("stairs 8 down", true),
            31 => ("stairs 4 up and down", true),
            32 => ("stairs 8 up and down", true),
            _ => ("sine", false),
        };
        self.m.setting(name, "wave", chosen);
        if !made {
            self.m.say(format!("{name}: Electra's wave {wave} is not made yet; it is a sine."));
        }
        let mode = pick(self.p(layer, &format!("LfoMode{k}")));
        let speed = self.p(layer, &format!("LfoSpd{k}"));
        if matches!(mode, 1 | 2 | 9) {
            self.m.setting(name, "tempo sync", "on");
            self.rest(name, "rate", f64::from(beats(speed)) * 2.0);
        } else {
            self.rest(name, "rate", f64::from(hertz(speed)));
        }
        if matches!(mode, 2..=7) {
            self.m.setting(name, "retrigger", "on");
        }
        if (4..=7).contains(&mode) {
            self.m.setting(name, "key follow", &number(0.25 * (mode - 3) as f64));
        }
        self.m.setting(name, "start", &number(f64::from(self.p(layer, &format!("LfoPhas{k}")))));
        let fade = self.p(layer, &format!("LfoFade{k}"));
        self.m.set(name, "fade", if fade > 0.0 { time(fade) } else { 0.0 });
    }

    fn layer(&mut self, layer: usize) {
        let l = layer + 1;
        self.rests.clear();
        self.volume_slots = 0;
        let amp = format!("L{l} amp");
        self.add("gain", &amp);
        self.amps.push(amp.clone());
        let env = format!("L{l} volume envelope");
        self.envelope(layer, 1, &env);
        let layer_volume = self.p(layer, "LayerVol");
        // The master volume comes after the effects (section on the master, below).
        let volume = squared(layer_volume) * LEVEL;
        // The amp rests at the layer's volume, multiplied by the envelope.
        self.m.set(&amp, "amplitude", volume);
        let name = self.m.fresh(&format!("L{l} volume envelope to amp"));
        self.m.modulate(&env, "level", &amp, "amplitude", 0.0, 1.0, &name);
        self.m.combines(&name, true);
        // Split and VelRange, the keys and velocities the layer plays (measured, MIDI numbers):
        // 2 and 3 the halves, 5 to 8 the octaves below C4, C4, C5, and from C6 up, or the
        // quarters; any other, all.
        for (setting, output, what, ranges) in [
            ("Split", "key", "keys", [(0.0, 59.0), (60.0, 127.0), (0.0, 47.0), (48.0, 59.0), (60.0, 71.0), (72.0, 127.0)]),
            ("VelRange", "velocity", "velocities", [(0.0, 63.0), (64.0, 127.0), (0.0, 31.0), (32.0, 63.0), (64.0, 95.0), (96.0, 127.0)]),
        ] {
            let (low, high) = match pick(self.p(layer, setting)) {
                2 => ranges[0],
                3 => ranges[1],
                k @ 5..=8 => ranges[k - 3],
                _ => continue,
            };
            let gate = format!("L{l} {what}");
            let formula = format!("if(x * 127 >= {}, if(x * 127 <= {}, 1, 0), 0)", low - 0.5, high + 0.5);
            self.function(&gate, &formula);
            let name = self.m.fresh(&format!("{gate} in"));
            self.m.modulate(&self.note, output, &gate, "x", 0.0, 1.0, &name);
            let name = self.m.fresh(&format!("{gate} out"));
            self.m.modulate(&gate, "out", &amp, "amplitude", 0.0, 1.0, &name);
            self.m.combines(&name, true);
            self.m.say(format!("Layer {l}: {what} {low} to {high} only."));
        }
        let values = ["FxInType", "FxInMix", "FxInPar1", "FxInPar2", "FxInPar3", "FxInPar4"].map(|n| self.p(layer, n));
        // A flow's layers go out summed to the global mix of the layers; the patch's own, to the
        // voice sum, which goes there too.
        let out = if self.flow.is_some() { LAYERS } else { "voice sum" };
        self.fx_slopes.clear();
        let moved = (1..=10).any(|s| {
            pick(self.p(layer, &format!("MatSrc{s}"))) != 0 && (88..=92).contains(&pick(self.p(layer, &format!("MatDst{s}"))))
        });
        if moved {
            self.fx_slopes = self.effect_slopes(&format!("L{l} insert effect"), values);
        }
        match self.effect(&format!("L{l} insert effect"), values) {
            Some(fx) => {
                self.m.connect(&amp, "audio", &fx, "audio");
                self.m.connect(&fx, "audio", out, "audio");
            }
            None => self.m.connect(&amp, "audio", out, "audio"),
        }

        // The filters, each into its volume and pan, into the amp.
        let serial = self.p(layer, "FilSeria") >= 0.5;
        let mut filters: [Option<String>; 2] = [None, None];
        let mut filter_in: [String; 2] = [String::new(), String::new()];
        let mut uses_filter_env = false;
        let ring = f64::from(self.p(layer, "Ringmod"));
        let ring_moved = (1..=10).any(|s| {
            pick(self.p(layer, &format!("MatSrc{s}"))) != 0 && pick(self.p(layer, &format!("MatDst{s}"))) == 43
        });
        let mut taps: [String; 2] = [String::new(), String::new()];
        for f in 0..2 {
            let n = f + 1;
            let vol = format!("L{l} filter {n} volume");
            self.add("gain", &vol);
            // Electra's pan, measured: the near side (1 + p)(3 - p)/3 of the middle and the far
            // side (1 - p)(3 + p)/3, p how far from the middle, not stopped at the ends.
            let place = 2.0 * f64::from(self.p(layer, &format!("FilPan{n}"))) - 1.0;
            self.rest(&vol, "amplitude", 2.0 * f64::from(self.p(layer, &format!("FilVol{n}"))));
            let pan = format!("L{l} filter {n} pan");
            self.add("pan (Electra X)", &pan);
            self.rest(&pan, "pan", place);
            self.m.connect(&vol, "audio", &pan, "audio");
            self.m.connect(&pan, "audio", &amp, "audio");
            // The distortion after the filter, where it has a type; its drive does nothing
            // without one.
            let dist = calmsynth_dsp::electra::drive::Kind::of(pick(self.p(layer, &format!("DisType{n}"))));
            let mut into = vol.clone();
            if ring > 1e-3 || ring_moved || serial {
                // The ring modulator and, in series, filter 2 hear each filter's output before
                // its volume: a gain of 1 to hear it at.
                let tap = format!("L{l} filter {n} out");
                self.add("gain", &tap);
                self.m.set(&tap, "amplitude", 1.0);
                self.m.connect(&tap, "audio", &vol, "audio");
                into = tap.clone();
                taps[f] = tap;
            }
            if dist != calmsynth_dsp::electra::drive::Kind::Off {
                let d = format!("L{l} distortion {n}");
                self.add("distortion (Electra X)", &d);
                self.m.setting(&d, "type", dist.name());
                let drive = f64::from(self.p(layer, &format!("Drive{n}")));
                self.rest(&d, "drive", drive);
                self.m.connect(&d, "audio", &into, "audio");
                self.distortions.push(d.clone());
                self.m.say(format!("Layer {l} filter {n}: {} distortion, drive {:.0}.", dist.name(), drive * 100.0));
                into = d;
            } else {
                if !matches!(pick(self.p(layer, &format!("DisType{n}"))), 0 | 1) {
                    self.m.say(format!(
                        "Layer {l} filter {n}: its distortion (type {}) is not made yet.",
                        pick(self.p(layer, &format!("DisType{n}")))
                    ));
                }
                // Measured: Electra blocks DC after the filter whether it distorts or not, which
                // takes away the offset an FM'd sample can make (work/electra fms22.py).
                let d = format!("L{l} filter {n} DC block");
                self.add("distortion (Electra X)", &d);
                self.m.setting(&d, "type", "off");
                self.m.connect(&d, "audio", &into, "audio");
                into = d;
            }
            let kind = pick(self.p(layer, &format!("FilType{n}")));
            let made = |k: usize| {
                calmsynth_dsp::electra::filter::ported(k)
                    .map(|t| calmsynth_dsp::electra::filter::TYPES[t].1)
                    .or_else(|| calmsynth_dsp::electra::special::special(k).map(|t| calmsynth_dsp::electra::special::SPECIAL[t].1))
            };
            let stood_in = stand_in(kind);
            let ported = made(kind).or_else(|| stood_in.and_then(|(k, _)| made(k)));
            filter_in[f] = into.clone();
            // Measured: the blank places in Electra's list of types pass the sound as Bypass does.
            if !matches!(kind, 0 | 1 | 6 | 11 | 16 | 22 | 29 | 33 | 40 | 46 | 49) {
                match ported {
                    Some(type_name) => {
                        let filter = format!("L{l} filter {n}");
                        self.add("filter (Electra X)", &filter);
                        self.m.setting(&filter, "type", type_name);
                        self.rest(&filter, "cutoff", f64::from(self.p(layer, &format!("Cutoff{n}"))));
                        self.rest(&filter, "resonance", f64::from(self.p(layer, &format!("Reso{n}"))));
                        self.m.connect(&filter, "audio", &into, "audio");
                        // Key tracking: FilKey 100 is an octave an octave, from key 64; Phys Str's
                        // and Phys Flu's own octave is 8.573 of its cutoff, and it tracks 1.0031
                        // (measured).
                        let follow = 2.0 * f64::from(self.p(layer, &format!("FilKey{n}"))) - 1.0;
                        let string = matches!(kind, 47 | 48);
                        if string {
                            let analog = f64::from(self.p(layer, "FilAnalo"));
                            self.rest(&filter, "analog", analog);
                        }
                        if follow.abs() > 1e-3 {
                            use calmsynth_dsp::electra::string::{OCTAVES, TRACKING};
                            let per_key = if string {
                                follow * f64::from(TRACKING) / 12.0 / f64::from(OCTAVES)
                            } else {
                                follow / 12.0 / 400f64.log2()
                            };
                            let name = self.m.fresh(&format!("L{l} key to filter {n}"));
                            self.m.modulate(&self.note, "key", &filter, "cutoff", -64.0 * per_key, 63.0 * per_key, &name);
                        }
                        let depth = 2.0 * f64::from(self.p(layer, &format!("FilEnv{n}"))) - 1.0;
                        if depth.abs() > 1e-3 {
                            uses_filter_env = true;
                        }
                        match stood_in.filter(|_| made(kind).is_none()) {
                            Some((_, electra)) => {
                                self.m.say(format!("Layer {l} filter {n}: Electra's {electra}, stood in for by {type_name}, the nearest measured."))
                            }
                            None => self.m.say(format!("Layer {l} filter {n}: {type_name}.")),
                        }
                        filter_in[f] = filter.clone();
                        filters[f] = Some(filter);
                    }
                    None => self.m.say(format!(
                        "Layer {l} filter {n}: Electra's type {} is not made yet; the sound passes unfiltered.",
                        self.preset.layer_named(layer, &format!("FilType{n}")) * 128.0
                    )),
                }
            }
        }
        if ring > 1e-3 || ring_moved {
            // Measured: the two filters' outputs multiplied, RING_DEPTH ring^2 of it, into the amp
            // in the middle, whatever the filters' volumes and pans. In series, filter 2 hears
            // filter 1, so the product has filter 1 times itself too.
            // Measured: Electra multiplies the filters' outputs after the layer's volume and its
            // envelope, so the product goes as their square, where the amp gives it them once:
            // the ring modulator has them again, as their share of the volume RING_DEPTH was
            // measured at (work/electra cs6.py).
            let name = format!("L{l} ring modulator");
            self.add("gain", &name);
            self.m.set(&name, "amplitude", 1.0);
            self.m.connect(&taps[0], "audio", &name, "audio");
            let again = squared(self.p(layer, "LayerVol")) / squared(0.5);
            // Where the matrix moves the ring control, it goes by a function of it, squared, not
            // stopped at its ends (measured: 1.4 is 5.8 dB over 1).
            let share = if ring_moved { 1.0 } else { ring * ring };
            let depth = RING_DEPTH * share * again * if serial { RING_SERIES } else { 1.0 };
            if ring_moved {
                let f = format!("L{l} ring amount");
                self.function(&f, "x ^ 2");
                // Its range any; it declares 0 to 1, x^2's ends over -1 to 1, which pass as they
                // are, and goes on past them.
                self.m.setting(&f, "range", "any");
                self.rest(&f, "x", ring);
                let m = self.m.fresh(&format!("{f} out"));
                self.m.modulate(&f, "out", &name, "amplitude", 0.0, 1.0, &m);
                self.m.combines(&m, true);
            }
            let m = self.m.fresh(&format!("{name} by filter 2"));
            self.m.modulate(&taps[1], "audio", &name, "amplitude", -depth, depth, &m);
            self.m.combines(&m, true);
            let m = self.m.fresh(&format!("{name} by the volume envelope"));
            self.m.modulate(&format!("L{l} volume envelope"), "level", &name, "amplitude", 0.0, 1.0, &m);
            self.m.combines(&m, true);
            // Measured: the product has no DC in Electra, which blocks it as after a filter's
            // distortion; the product of two waves has a DC of half their likeness.
            let block = format!("L{l} ring DC block");
            self.add("distortion (Electra X)", &block);
            self.m.setting(&block, "type", "off");
            self.m.connect(&name, "audio", &block, "audio");
            self.m.connect(&block, "audio", &amp, "audio");
            self.m.say(format!("Layer {l}: the ring modulator at {:.0}.", ring * 100.0));
        }
        if serial {
            // Measured: filter 1 is heard as well, through its volume and pan, and filter 2
            // hears it before them.
            self.m.connect(&taps[0], "audio", &filter_in[1], "audio");
            self.m.say(format!("Layer {l}: its filters in series, filter 1 into filter 2."));
        }

        // The envelopes and LFOs the filters and the matrix use.
        let slots: Vec<(usize, usize, f64)> = (0..10)
            .map(|k| {
                let n = k + 1;
                (
                    pick(self.p(layer, &format!("MatSrc{n}"))),
                    pick(self.p(layer, &format!("MatDst{n}"))),
                    2.0 * f64::from(self.p(layer, &format!("MatVal{n}"))) - 1.0,
                )
            })
            .collect();
        // A slot counts where it moves something, or where another slot moves its amount.
        let moved = |k: usize| slots.iter().any(|&(s, d, a)| s != 0 && d == 48 + k && a.abs() > 1e-4);
        let live = |k: usize, (s, d, a): (usize, usize, f64)| s != 0 && d != 0 && (a.abs() > 1e-4 || moved(k + 1));
        let live_slots: Vec<bool> = slots.iter().enumerate().map(|(k, &slot)| live(k, slot)).collect();
        let slots: Vec<(usize, usize, f64)> =
            slots.iter().zip(&live_slots).filter(|p| *p.1).map(|p| *p.0).collect();
        let used = |src: usize| slots.iter().any(|&(s, _, _)| s == src);
        let filter_env = format!("L{l} filter envelope");
        if uses_filter_env || used(8) || slots.iter().any(|&(_, d, _)| d == 77 || d == 78) {
            self.envelope(layer, 2, &filter_env);
            for f in 0..2 {
                if let Some(filter) = filters[f].clone() {
                    let depth = 2.0 * f64::from(self.p(layer, &format!("FilEnv{}", f + 1))) - 1.0;
                    if depth.abs() > 1e-3 {
                        let name = self.m.fresh(&format!("L{l} filter envelope to filter {}", f + 1));
                        self.m.modulate(&filter_env, "level", &filter, "cutoff", 0.0, depth, &name);
                    }
                }
            }
        }
        for (k, src) in [(3, 9), (4, 10)] {
            if used(src) {
                self.envelope(layer, k, &format!("L{l} aux {} envelope", k - 2));
            }
        }
        for k in 1..=3 {
            if used(1 + k) || used(49 + k) {
                self.lfo(layer, k, &format!("L{l} LFO {k}"));
            }
        }
        self.extra_sources(layer, &slots);

        let mut sounding = 0;
        let mut oscs = Vec::new();
        for k in 0..3 {
            if let Some(osc) = self.oscillator(layer, k, &filter_in) {
                sounding += 1;
                oscs.push((k, osc));
            }
        }
        self.m.say(format!(
            "Layer {l}: {sounding} oscillator{} made; its volume envelope (attack {:.3} s, hold {:.3} s, decay {:.3} s, sustain {:.2}, release {:.3} s, shape {:.1}) moves its amp.",
            if sounding == 1 { "" } else { "s" },
            time(self.p(layer, "EnvA1")),
            time(self.p(layer, "EnvH1")),
            time(self.p(layer, "EnvD1")),
            self.p(layer, "EnvS1"),
            time(self.p(layer, "EnvR1")),
            self.p(layer, "EnvShap1") * 9.0
        ));

        self.fm(layer, &oscs);
        self.sync(layer, &oscs);
        self.resolved.clear();
        self.later.clear();
        self.unmade.clear();
        let numbered: Vec<(usize, usize, usize, f64)> = (0..10)
            .filter_map(|k| {
                let n = k + 1;
                let (src, dst) = (pick(self.p(layer, &format!("MatSrc{n}"))), pick(self.p(layer, &format!("MatDst{n}"))));
                let amount = 2.0 * f64::from(self.p(layer, &format!("MatVal{n}"))) - 1.0;
                live_slots[k].then_some((n, src, dst, amount))
            })
            .collect();
        for &(n, src, dst, amount) in &numbered {
            self.slot(layer, n, src, dst, amount, &oscs, &filters, layer_volume, &amp);
        }
        // A slot whose destination is another slot moves that slot's amount: what it moves, moved
        // by the product of the two sources.
        let later = std::mem::take(&mut self.later);
        for (n, source, amount, k) in later {
            match self.resolved.iter().find(|(m, _, _)| *m == k).cloned() {
                Some((_, other, targets)) => {
                    // Measured: a unit into a slot moves its amount two units.
                    let scaled: Vec<_> = targets.iter().map(|(m, i, sc)| (m.clone(), *i, 2.0 * amount * sc)).collect();
                    if !self.product(layer, &format!("matrix {n} on {k}"), &other, &source, scaled) {
                        self.m.say(format!("Layer {l} matrix {n}: its move of matrix {k} is not made for these sources."));
                    }
                }
                None if self.unmade.contains(&k) => {
                    self.m.say(format!("Layer {l} matrix {n}: matrix {k}, which it moves, is not made, so neither is it."))
                }
                // The slot it moves moves nothing, in Electra as here.
                None => {}
            }
        }
        for (module, input, v) in std::mem::take(&mut self.rests) {
            // A volume the matrix's Static alone moves stops at its ends, as Electra's does.
            let v = match limited(&module) {
                Some(top) if input == "amplitude" && !self.limits.contains(&format!("{module} limit")) => v.clamp(0.0, top),
                _ => v,
            };
            self.m.set(&module, &input, v);
        }
    }

    /// The source of a matrix slot, or none where it is not made.
    fn source(&self, layer: usize, src: usize) -> Option<Source> {
        let l = layer + 1;
        let out = |module: String, output: &'static str, lo: f64, hi: f64| Some(Source::Output { module, output, lo, hi });
        match src {
            2..=4 => out(format!("L{l} LFO {}", src - 1), "bipolar", -1.0, 1.0),
            50..=52 => out(format!("L{l} LFO {}", src - 49), "unipolar", 0.0, 1.0),
            7 => out(format!("L{l} volume envelope"), "level", 0.0, 1.0),
            8 => out(format!("L{l} filter envelope"), "level", 0.0, 1.0),
            9 => out(format!("L{l} aux 1 envelope"), "level", 0.0, 1.0),
            10 => out(format!("L{l} aux 2 envelope"), "level", 0.0, 1.0),
            12 => Some(Source::Static),
            13 => out(self.note.clone(), "random", 0.0, 1.0),
            // Measured: (key - 64) / 64, so that key 84 bends twice what (key - 64) / 128 does.
            17 => out(self.note.clone(), "key", -1.0, 63.0 / 64.0),
            // Measured to within 0.01: tanh(3 (key - 64) / 64).
            22 => out(format!("L{l} keysat"), "out", -1.0, 1.0),
            // Measured: a sixth for each, the voice's place among the keys held and how many are
            // held now, the second changing as keys go down and up.
            33 => out(self.note.clone(), "order", 1.0 / 6.0, 8.0 / 6.0),
            34 => out(self.note.clone(), "keys held", 0.0, 16.0 / 6.0),
            // Measured: the step LFO from -1 to 1.
            6 => out(format!("L{l} step LFO"), "level", -1.0, 1.0),
            18 => out(self.note.clone(), "velocity", 0.0, 127.0 / 128.0),
            19 => out(self.note.clone(), "mod wheel", 0.0, 1.0),
            20 => out(self.note.clone(), "pitch bend", -1.0, 1.0),
            21 => out(self.note.clone(), "aftertouch", 0.0, 1.0),
            5 => out(format!("L{l} step LFO"), "level", 0.0, 1.0),
            14 => out(format!("L{l} flipflop"), "step", -1.0, 1.0),
            // Measured: a new value about every 8 ms, spread as a bell with a deviation of 0.2;
            // made as even steps, scaled to sound as wide.
            15 => out(format!("L{l} noise source"), "audio", -0.5, 0.5),
            36..=48 => out(format!("L{l} decay {}", src - 36), "level", 0.0, 1.0),
            54..=70 => out(format!("L{l} sine {}", src - 54), "bipolar", -1.0, 1.0),
            _ => None,
        }
    }

    /// The modules of the sources Electra has of its own that the matrix uses: the flip-flop,
    /// noise, the decays, and the free sines.
    fn extra_sources(&mut self, layer: usize, slots: &[(usize, usize, f64)]) {
        let l = layer + 1;
        let used = |src: usize| slots.iter().any(|&(s, _, _)| s == src);
        if used(14) {
            // Measured: -1 for a note, 1 for the next, and so on.
            let name = format!("L{l} flipflop");
            self.add("round robin", &name);
            self.m.setting(&name, "steps", "2");
        }
        if used(22) {
            let name = format!("L{l} keysat");
            self.function(&name, "(1 + tanh(3 * (x * 127 - 64) / 64)) / 2");
            let link = self.m.fresh(&format!("{name} in"));
            self.m.modulate(&self.note.clone(), "key", &name, "x", 0.0, 1.0, &link);
        }
        if used(5) || used(6) {
            use calmsynth_dsp::electra::steps;
            let name = format!("L{l} step LFO");
            self.add("step LFO (Electra X)", &name);
            let index = pick(self.p(layer, "StepShap"));
            let shape = steps::shape_of(index).unwrap_or_else(|| {
                self.m.say(format!("{name}: Electra's shape {index} is not made yet; it holds each step."));
                0
            });
            self.m.setting(&name, "shape", steps::SHAPES[shape].1);
            let count = steps::count(self.p(layer, "Steps"));
            self.m.setting(&name, "steps", &count.to_string());
            for k in 1..=count {
                self.m.setting(&name, &format!("step {k}"), &number(f64::from(self.p(layer, &format!("Step{k}")))));
            }
            // Modes: 0 Free, 1 Trigger, 2 Mono, 3 Envelope (once).
            let mode = pick(self.p(layer, "StepMode"));
            self.m.setting(&name, "retrigger", if mode == 0 { "off" } else { "on" });
            if mode == 3 {
                self.m.setting(&name, "once", "on");
            }
            self.m.setting(&name, "tempo sync", "on");
            self.rest(&name, "rate", f64::from(steps::steps_per_second(self.p(layer, "StepSped"))));
            self.m.say(format!("{name}: {count} steps, {}.", steps::SHAPES[shape].1));
        }
        if used(15) {
            let name = format!("L{l} noise source");
            self.add("sample and hold", &name);
            self.m.setting(&name, "key tracking", "0");
            self.m.setting(&name, "retrigger", "free running");
            self.m.set(&name, "frequency", 125.0);
        }
        // The decays from each note: Impulse, then 8 ms to 16 s; measured as falling
        // exponentially, a time constant of 0.625 T^1.2 s for one named T, as Electra's envelope
        // at shape 1 falls near enough over 4.6 of them.
        const DECAYS: [f64; 13] = [0.001, 0.008, 0.016, 0.032, 0.064, 0.1, 0.2, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];
        for (k, &named) in DECAYS.iter().enumerate() {
            if used(36 + k) {
                let name = format!("L{l} decay {k}");
                self.add("envelope (Electra X)", &name);
                let seconds = 4.6 * 0.625 * named.powf(1.2);
                for (input, v) in [("attack", 0.0), ("hold", 0.0), ("decay", seconds), ("sustain", 0.0), ("release", seconds), ("shape", 1.0)] {
                    self.m.set(&name, input, v);
                }
            }
        }
        // The free sines, from the host's start: 1/64 Hz to 64 Hz.
        const SINES: [f64; 17] =
            [1.0 / 64.0, 1.0 / 32.0, 1.0 / 16.0, 0.125, 0.25, 0.5, 1.0, 1.4, 2.0, 2.8, 4.0, 5.6, 8.0, 11.0, 16.0, 32.0, 64.0];
        for (k, &hz) in SINES.iter().enumerate() {
            if used(54 + k) {
                let name = format!("L{l} sine {k}");
                self.add("LFO (Electra X)", &name);
                self.m.voicing(&name, false);
                self.m.setting(&name, "wave", "sine");
                self.m.set(&name, "rate", hz);
            }
        }
    }

    /// Moves `targets` (each a module, an input, and how far one unit moves it) by the product of
    /// two sources; whether it could. A gain does the multiplying, its sound the one source and
    /// its amplitude the other.
    fn product(&mut self, layer: usize, tag: &str, a: &Source, b: &Source, targets: Vec<(String, &'static str, f64)>) -> bool {
        let l = layer + 1;
        // A source whose output reads as its value, for the gain's sound.
        let note = self.note.clone();
        let plain = |s: &Source| matches!(s, Source::Output { module, output, .. } if !(*module == note && *output == "key"));
        match (a, b) {
            (Source::Static, Source::Static) => {
                for (module, input, depth) in targets {
                    self.add_to_rest(&module, input, depth);
                }
                true
            }
            (Source::Static, Source::Output { module: from, output, lo, hi })
            | (Source::Output { module: from, output, lo, hi }, Source::Static) => {
                for (module, input, depth) in targets {
                    let name = self.m.fresh(&format!("L{l} {tag} to {module} {input}"));
                    self.m.modulate(from, output, &module, input, lo * depth, hi * depth, &name);
                    // Electra adds to a volume; a gain's amplitude would multiply.
                    if input == "amplitude" {
                        self.m.combines(&name, false);
                    }
                }
                true
            }
            (Source::Output { .. }, Source::Output { .. }) => {
                let (sound, level) = if plain(a) { (a, b) } else if plain(b) { (b, a) } else { return false };
                let (Source::Output { module: sm, output: so, .. }, Source::Output { module: lm, output: lout, lo, hi }) = (sound, level)
                else {
                    return false;
                };
                let gain = self.m.fresh(&format!("L{l} {tag} product"));
                self.add("gain", &gain);
                // The amplitude multiplies its modulations, so its rest is 1.
                self.m.set(&gain, "amplitude", 1.0);
                self.m.connect(sm, so, &gain, "audio");
                let name = self.m.fresh(&format!("{gain} level"));
                self.m.modulate(lm, lout, &gain, "amplitude", *lo, *hi, &name);
                self.m.combines(&name, true);
                for (module, input, depth) in targets {
                    let name = self.m.fresh(&format!("L{l} {tag} to {module} {input}"));
                    self.m.modulate(&gain, "audio", &module, input, -depth, depth, &name);
                    // Electra adds to a volume; a gain's amplitude would multiply, and the
                    // product at rest would silence it.
                    if input == "amplitude" {
                        self.m.combines(&name, false);
                    }
                }
                true
            }
        }
    }

    /// A slot into a control with a curve of its own: an LFO's speed, which Electra multiplies
    /// by e^8.8 for each unit (measured), or an envelope's time, by its time law, or its sustain.
    fn curved(&mut self, layer: usize, n: usize, source: &Source, dst: usize, amount: f64) {
        use calmsynth_dsp::electra::lfo;
        let l = layer + 1;
        let (module, input, control, kind) = match dst {
            45..=47 => {
                let k = dst - 44;
                (format!("L{l} LFO {k}"), "rate", self.p(layer, &format!("LfoSpd{k}")), 0)
            }
            _ => {
                let e = (dst - 60) / 4;
                let module = match e {
                    0 => format!("L{l} volume envelope"),
                    1 => format!("L{l} filter envelope"),
                    _ => format!("L{l} aux {} envelope", e - 1),
                };
                let stage = (dst - 60) % 4;
                let (input, name) = [("attack", "EnvA"), ("decay", "EnvD"), ("sustain", "EnvS"), ("release", "EnvR")][stage];
                (module, input, self.p(layer, &format!("{name}{}", e + 1)), if stage == 2 { 2 } else { 1 })
            }
        };
        if !self.m.taken(&module) {
            // An LFO or envelope nothing hears: moving it changes nothing.
            return;
        }
        let _ = lfo::hertz;
        let v = f64::from(control);
        let (lo, hi) = match source {
            Source::Static => (1.0, 1.0),
            Source::Output { lo, hi, .. } => (*lo, *hi),
        };
        // The control at each end of the source, in Electra's 0 to 1.
        let (a, b) = (lo * amount, (hi - lo) * amount);
        let time = |c: f64| 0.001049 * ((9.911 * c.clamp(0.0, 1.0)).exp() - 1.0);
        match kind {
            2 => {
                // The sustain is the control itself.
                match source {
                    Source::Static => self.add_to_rest(&module, input, amount),
                    Source::Output { module: from, output, lo, hi } => {
                        let name = self.m.fresh(&format!("L{l} matrix {n} to {module} {input}"));
                        self.m.modulate(from, output, &module, input, lo * amount, hi * amount, &name);
                    }
                }
            }
            _ => {
                let (formula, at, multiplies): (String, Box<dyn Fn(f64) -> f64>, bool) = if kind == 0 {
                    (
                        format!("6634 ^ ({} + {} * x)", figures(a), figures(b)),
                        Box::new(move |x: f64| 6634f64.powf(a + b * x)),
                        true,
                    )
                } else {
                    let rest = time(v);
                    (
                        format!(
                            "0.001049 * (2.718281828 ^ (9.911 * clamp({} + {} * x, 0, 1)) - 1) - {}",
                            figures(v + a),
                            figures(b),
                            figures(rest)
                        ),
                        Box::new(move |x: f64| time(v + a + b * x) - rest),
                        false,
                    )
                };
                match source {
                    Source::Static => {
                        if multiplies {
                            let name = format!("L{l} matrix {n} speed");
                            self.add("constant", &name);
                            self.m.set(&name, "value", at(0.0));
                            let m = self.m.fresh(&format!("{name} to {module}"));
                            self.m.modulate(&name, "out", &module, input, at(0.0), at(0.0), &m);
                            self.m.combines(&m, true);
                        } else {
                            self.add_to_rest(&module, input, at(0.0));
                        }
                    }
                    Source::Output { module: from, output, .. } => {
                        let f = format!("L{l} matrix {n} curve");
                        self.function(&f, &formula);
                        let name = self.m.fresh(&format!("{f} in"));
                        self.m.modulate(from, output, &f, "x", 0.0, 1.0, &name);
                        let name = self.m.fresh(&format!("{f} out"));
                        let (p, q) = (at(0.0), at(1.0));
                        self.m.modulate(&f, "out", &module, input, p.min(q), p.max(q), &name);
                        if multiplies {
                            self.m.combines(&name, true);
                        }
                    }
                }
            }
        }
    }

    /// Matrix slot `n` of a layer: the source moved by `amount` (-1 to 1) into the destination.
    #[allow(clippy::too_many_arguments)]
    fn slot(
        &mut self,
        layer: usize,
        n: usize,
        src: usize,
        dst: usize,
        amount: f64,
        oscs: &[(usize, String)],
        filters: &[Option<String>; 2],
        layer_volume: f32,
        amp: &str,
    ) {
        let l = layer + 1;
        if matches!(src, 0 | 1 | 11) {
            // Off, or blank in Electra's list: the slot moves nothing.
            return;
        }
        let Some(source) = self.source(layer, src) else {
            self.m.say(format!("Layer {l} matrix {n}: its source ({src}) is not made yet."));
            self.unmade.push(n);
            return;
        };
        if (49..=58).contains(&dst) {
            // Measured: the decays and free sines move no other slot in Electra.
            if !matches!(src, 36..=48 | 54..=70) {
                self.later.push((n, source, amount, dst - 48));
            }
            return;
        }
        if dst == 77 || dst == 78 {
            // FilterEn: filter 1's (77) or filter 2's (78) envelope depth, so the envelope times
            // the source (measured).
            let env = Source::Output { module: format!("L{l} filter envelope"), output: "level", lo: 0.0, hi: 1.0 };
            let targets: Vec<_> = filters[dst - 77].iter().map(|f| (f.clone(), "cutoff", 2.0 * amount)).collect();
            if !targets.is_empty() && !self.product(layer, &format!("matrix {n}"), &env, &source, targets) {
                self.m.say(format!("Layer {l} matrix {n}: its filter envelope depth is not made for this source."));
            }
            return;
        }
        if (45..=47).contains(&dst) || (60..=75).contains(&dst) {
            self.curved(layer, n, &source, dst, amount);
            return;
        }
        let osc = |k: usize| oscs.iter().find(|(o, _)| *o == k).map(|(_, name)| name.clone());
        let all = || oscs.iter().map(|(_, name)| name.clone()).collect::<Vec<_>>();
        if (5..=13).contains(&dst) {
            // An oscillator's octave (5 to 7), interval (8 to 10), or semitone (11 to 13).
            // Measured: the slot adds to the control's place, 0 to 1, and the control keeps its
            // steps, floor(place x steps) within its ends, so the pitch moves by whole steps and
            // stops where the control does.
            let (k, control) = match dst {
                5..=7 => (dst - 5, "Oct"),
                8..=10 => (dst - 8, "Interv"),
                _ => (dst - 11, "Semi"),
            };
            let sizes: Vec<f64> = match control {
                "Oct" => (0..9).map(|i| 12.0 * f64::from(i)).collect(),
                "Interv" => INTERVALS.iter().map(|r| 12.0 * r.log2()).collect(),
                _ => (0..13).map(f64::from).collect(),
            };
            let steps = sizes.len() as f64;
            let Some(target) = osc(k) else { return };
            let v = f64::from(self.p(layer, &format!("{control}{}", k + 1)));
            let step = |place: f64| (place.clamp(0.0, 1.0) * steps).floor().min(steps - 1.0) as usize;
            let at = |x: f64| sizes[step(v + amount * x)] - sizes[step(v)];
            match source {
                Source::Static => self.add_to_rest(&target, "pitch", at(1.0)),
                Source::Output { module, output, lo, hi } => {
                    let f = format!("L{l} matrix {n} steps");
                    let place = format!(
                        "min(floor(clamp({} + {} * x, 0, 1) * {steps}), {})",
                        figures(v + amount * lo),
                        figures(amount * (hi - lo)),
                        steps - 1.0
                    );
                    // Each step's pitch less the control's own: a sum of a rise at each step.
                    let mut formula = figures(sizes[0] - sizes[step(v)]);
                    for i in 1..sizes.len() {
                        formula += &format!(" + {} * if({place} >= {i}, 1, 0)", figures(sizes[i] - sizes[i - 1]));
                    }
                    self.function(&f, &formula);
                    let (a, b) = (at(lo), at(hi));
                    if a == b {
                        self.add_to_rest(&target, "pitch", a);
                        return;
                    }
                    let name = self.m.fresh(&format!("{f} in"));
                    self.m.modulate(&module, output, &f, "x", 0.0, 1.0, &name);
                    let name = self.m.fresh(&format!("{f} out"));
                    self.m.modulate(&f, "out", &target, "pitch", a.min(b), a.max(b), &name);
                }
            }
            return;
        }
        // Each target an input and how far one unit of Electra's control moves it.
        let mut targets: Vec<(String, &'static str, f64)> = Vec::new();
        match dst {
            2 => {
                // Volume: (2 (v + m))^2 over (2 v)^2, a function multiplying the amp. A layer at
                // no volume sounds only by what moves it: its amp rests at a volume of a half
                // instead, and the function counts from there.
                if amount == 0.0 {
                    return;
                }
                let real = f64::from(layer_volume);
                let v = if real < VOLUME_FLOOR {
                    self.m.set(amp, "amplitude", squared(REFERENCE_VOLUME as f32) * LEVEL);
                    REFERENCE_VOLUME
                } else {
                    real
                };
                // The first slot counts from the layer's own volume; each after it multiplies
                // what that leaves, as a slot on a sounding layer does.
                let base = if self.volume_slots == 0 { real / v } else { 1.0 };
                self.volume_slots += 1;
                match source {
                    Source::Static => {
                        let factor = (base + amount / v).max(0.0).powi(2);
                        let name = format!("L{l} matrix {n} volume");
                        self.add("gain", &name);
                        self.m.set(&name, "amplitude", factor);
                        self.m.say(format!("Layer {l} matrix {n}: a steady volume change, a gain of {factor:.3}."));
                    }
                    Source::Output { module, output, lo, hi } => {
                        let f = format!("L{l} matrix {n} volume");
                        let (a, b) = (lo * amount / v, (hi - lo) * amount / v);
                        let formula = format!("clamp({} + {} + {} * x, 0, 100) ^ 2", figures(base), figures(a), figures(b));
                        self.function(&f, &formula);
                        let at = |x: f64| (base + a + b * x).clamp(0.0, 100.0).powi(2);
                        let name = self.m.fresh(&format!("{f} in"));
                        self.m.modulate(&module, output, &f, "x", 0.0, 1.0, &name);
                        let name = self.m.fresh(&format!("{f} out"));
                        self.m.modulate(&f, "out", amp, "amplitude", at(0.0).min(at(1.0)), at(0.0).max(at(1.0)), &name);
                        self.m.combines(&name, true);
                    }
                }
                return;
            }
            3 => targets.extend(all().into_iter().map(|o| (o, "pitch", 4.0 * 12.0 / std::f64::consts::LN_2))),
            94 => targets.extend(all().into_iter().map(|o| (o, "pitch", 12.0))),
            80 => targets.extend(all().into_iter().map(|o| (o, "pitch", 1.95))),
            14..=16 => targets.extend(osc(dst - 14).map(|o| (o, "pitch", 1.95))),
            17..=19 => targets.extend(osc(dst - 17).map(|o| (o, "pitch", 4.0 * 12.0 / std::f64::consts::LN_2))),
            20..=22 => targets.extend(osc(dst - 20).map(|o| (o, "tone", 2.0))),
            26 | 27 => targets.extend(osc(dst - 25).map(|o| (o, "fm amount", 1.0))),
            23..=25 => targets.extend(osc(dst - 23).map(|o| (o, "position", 1.0))),
            28..=30 => targets.extend(osc(dst - 28).map(|o| (format!("{o} volume"), "amplitude", 1.0))),
            32 | 33 => targets.extend(filters[dst - 32].clone().map(|f| (f, "cutoff", 1.0))),
            34 | 35 => targets.extend(filters[dst - 34].clone().map(|f| (f, "resonance", 1.0))),
            36 | 37 => targets.push((format!("L{l} distortion {}", dst - 35), "drive", 1.0)),
            38 | 39 => targets.push((format!("L{l} filter {} volume", dst - 37), "amplitude", 2.0)),
            40 | 41 => targets.push((format!("L{l} filter {} pan", dst - 39), "pan", 2.0)),
            // Analog, both filters', which Phys Str alone hears.
            42 => {
                for (f, name) in filters.iter().enumerate() {
                    if let Some(name) = name.as_ref().filter(|_| matches!(pick(self.p(layer, &format!("FilType{}", f + 1))), 47 | 48)) {
                        targets.push((name.clone(), "analog", 1.0));
                    }
                }
            }
            43 => targets.push((format!("L{l} ring amount"), "x", 1.0)),
            84..=86 => {
                if osc(dst - 84).is_some() {
                    targets.push((format!("L{l} osc {} mix", dst - 83), "x", 1.0));
                }
            }
            // The insert effect's mix (88) and controls (89 to 92), each input it moves by its
            // change for the control's unit. Measured: Electra's insert effect is the layer's,
            // and a slot moves it only while a note sounds, so a steady one here goes by the
            // note's gate.
            88..=92 => {
                let slopes: Vec<_> = self.fx_slopes.iter().filter(|(k, ..)| *k == dst - 88).cloned().collect();
                if slopes.is_empty() {
                    return;
                }
                let source = match source {
                    Source::Static => Source::Output { module: self.note.clone(), output: "gate", lo: 0.0, hi: 1.0 },
                    other => other,
                };
                for (_, module, input, slope) in slopes {
                    let name = self.m.fresh(&format!("L{l} matrix {n} to {module} {input}"));
                    if let Source::Output { module: from, output, lo, hi } = &source {
                        self.m.modulate(from, output, &module, input, lo * amount * slope, hi * amount * slope, &name);
                    }
                }
                return;
            }
            // Measured: the start moves by the source times the amount, a whole cycle a unit.
            81..=83 => targets.extend(osc(dst - 81).map(|o| (o, "start offset", 1.0))),
            // Electra's unnamed destinations, which move nothing there either (measured for 31,
            // 95, and 96).
            1 | 4 | 31 | 44 | 48 | 59 | 76 | 79 | 87 | 93 | 95.. => return,
            _ => {
                self.m.say(format!("Layer {l} matrix {n}: its destination ({dst}) is not made yet."));
                self.unmade.push(n);
                return;
            }
        }
        if targets.is_empty() {
            // Its oscillator or filter is off or not made: nothing to move.
            return;
        }
        let targets: Vec<_> = targets.into_iter().filter_map(|(m, i, sc)| self.retarget(m, i, sc)).collect();
        if targets.is_empty() {
            self.m.say(format!("Layer {l} matrix {n}: its destination has nothing to move on these oscillators."));
            return;
        }
        self.resolved.push((n, source.clone(), targets.clone()));
        for (module, input, scale) in targets {
            let depth = amount * scale;
            if depth == 0.0 {
                continue;
            }
            // Measured: Electra adds to an oscillator's volume control and stops it at its ends,
            // 0 and 100; a gain's amplitude has none, so a function stops it.
            let limit = format!("{module} limit");
            match &source {
                Source::Static if self.limits.contains(&limit) => self.add_to_rest(&limit, "x", amount),
                Source::Static => self.add_to_rest(&module, input, depth),
                Source::Output { module: from, output, lo, hi } if input == "amplitude" && limited(&module).is_some() => {
                    if !self.limits.contains(&limit) {
                        self.function(&limit, "clamp(x, 0, 1)");
                        let at = self.rests.iter().find(|(m, i, _)| *m == module && *i == input).map_or(0.0, |r| r.2);
                        self.rest(&limit, "x", at / scale);
                        self.rest(&module, input, 0.0);
                        let name = self.m.fresh(&format!("{limit} out"));
                        self.m.modulate(&limit, "out", &module, input, 0.0, scale, &name);
                        self.m.combines(&name, false);
                        self.limits.push(limit.clone());
                    }
                    let name = self.m.fresh(&format!("L{l} matrix {n} to {limit}"));
                    self.m.modulate(from, output, &limit, "x", lo * amount, hi * amount, &name);
                }
                Source::Output { module: from, output, lo, hi } => {
                    let name = self.m.fresh(&format!("L{l} matrix {n} to {module} {input}"));
                    self.m.modulate(from, output, &module, input, lo * depth, hi * depth, &name);
                    // A gain's amplitude multiplies what moves it, so a source at rest would
                    // silence it; Electra adds its amount to the volume.
                    if input == "amplitude" {
                        self.m.combines(&name, false);
                    }
                }
            }
        }
    }

    /// Writes a file of the patch's into the scratch folder; its path, or why it could not.
    fn scratch_file(&mut self, stem: &str, bytes: &[u8]) -> Result<String, String> {
        let _ = std::fs::create_dir_all(&self.places.scratch);
        self.written += 1;
        // A wave's name may hold what a file name cannot ("Pulse 1/4").
        let stem: String = stem.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { ' ' } else { c }).collect();
        let file = self.places.scratch.join(format!("{stem} {}.wav", self.written));
        std::fs::write(&file, bytes).map_err(|e| format!("could not write {} ({e})", file.display()))?;
        Ok(file.to_string_lossy().into_owned())
    }

    /// The source of oscillator `k`, by its type: its module, made, and what to call it in the
    /// report; or why it was not made.
    fn source_module(&mut self, layer: usize, k: usize, osc: &str) -> Result<String, String> {
        let n = k + 1;
        let kind = pick(self.p(layer, &format!("SynType{n}")));
        let pw = f64::from(self.p(layer, &format!("Pw{n}")));
        match kind {
            0 => {
                let index = pick(self.p(layer, &format!("WTWave{n}")));
                let &table = TABLES.get(index).ok_or("no table")?;
                let va = self.places.data(&format!("{table}.va")).ok_or_else(|| {
                    format!("Electra's table {table} is not found here; set ELECTRA_X to ElectraX64.dll to say where Electra is")
                })?;
                let bytes = table_wav(&va)?;
                let file = self.scratch_file(table, &bytes)?;
                self.add("wavetable (Electra X)", osc);
                self.m.step(Step::Wavetable { module: osc.into(), file });
                self.rest(osc, "position", pw);
                Ok(format!("wavetable {table}"))
            }
            1 => {
                let index = pick(self.p(layer, &format!("SSWave{n}")));
                let hyper = HYPERSAWS.iter().find(|h| h.index == index).ok_or_else(|| format!("hypersaw wave {index}, not made yet"))?;
                let bytes = frames_wav(&[hyper.wave.frame(10f32.powf(hyper.level / 20.0) / ELECTRA_GAIN)])?;
                let file = self.scratch_file(&format!("hypersaw {}", hyper.name), &bytes)?;
                self.add("wavetable (Electra X)", osc);
                self.m.step(Step::Wavetable { module: osc.into(), file });
                self.m.setting(osc, "voices", &hyper.voices.to_string());
                // Measured: the outermost voices are the most cents times Pw squared away.
                self.rest(osc, "detune", hyper.cents * pw * pw);
                self.hypersaws.push((osc.into(), hyper.cents * 2.0 * pw.max(0.05)));
                Ok(format!("hypersaw {}, {} voices", hyper.name, hyper.voices))
            }
            2 => {
                let index = pick(self.p(layer, &format!("NoiWave{n}")));
                let noise = NOISES.get(index).ok_or_else(|| format!("noise {index}, not made yet"))?;
                let rms = 10f32.powf(noise.level / 20.0) / ELECTRA_GAIN;
                // The pulse width spreads Bandlimited's square from a tone to a noise, and is the
                // Q of Lowpass and Bandpass (measured).
                use calmsynth_dsp::electra::noise::{square_jitter, width_q};
                let width = self.p(layer, &format!("Pw{n}"));
                let sound = match noise.sound {
                    Sound::Colour(Colour::Square(_)) => Sound::Colour(Colour::Square(square_jitter(width))),
                    Sound::Colour(Colour::Resonant(t, _)) => Sound::Colour(Colour::Resonant(t, width_q(width))),
                    Sound::Colour(Colour::Band(t, _)) => Sound::Colour(Colour::Band(t, width_q(width))),
                    _ => noise.sound,
                };
                match sound {
                    Sound::Wave(semitones, harmonics) => {
                        let bytes = frames_wav(&[harmonics_frame(harmonics, rms)])?;
                        let file = self.scratch_file(&format!("noise {}", noise.name), &bytes)?;
                        self.add("wavetable (Electra X)", osc);
                        self.m.step(Step::Wavetable { module: osc.into(), file });
                        self.pitch_offsets.push((osc.into(), semitones));
                        return Ok(format!("noise {}, which Electra plays as a tone, made as a wave", noise.name));
                    }
                    Sound::Colour(colour) => {
                        self.add("noise (Electra X)", osc);
                        let (shown, times, shape) = match colour {
                            Colour::White => ("white", 1.0, 1.0),
                            Colour::Pink => ("pink", 1.0, 1.0),
                            Colour::Brown => ("brown", 1.0, 1.0),
                            Colour::Low(t) => ("low", t, 1.0),
                            Colour::Soft(t) => ("soft", t, 1.0),
                            Colour::Band(t, q) => ("band", t, q),
                            Colour::Held(t, l) => ("held", t, l),
                            Colour::Square(j) => ("square", 1.0, j.max(0.01)),
                            Colour::Resonant(t, q) => ("resonant", t, q),
                        };
                        self.m.setting(osc, "colour", shown);
                        if !matches!(shown, "white" | "pink" | "brown" | "square") {
                            self.m.setting(osc, "times", &number(f64::from(times)));
                        }
                        if matches!(shown, "band" | "held" | "square" | "resonant") {
                            self.m.setting(osc, "shape", &number(f64::from(shape)));
                        }
                        let level = format!("{osc} level");
                        self.add("gain", &level);
                        self.m.set(&level, "amplitude", f64::from(rms));
                        self.levels.push(level);
                    }
                }
                Ok(format!("noise {}", noise.name))
            }
            3 => {
                let sample = self.preset.samples.get(3 * layer + k).cloned().flatten().filter(|s| !s.frames.is_empty());
                let sample = sample.ok_or("a sample oscillator with no sample in the preset")?;
                let bytes = sample_wav(&sample)?;
                let file = self.scratch_file("sample", &bytes)?;
                self.add("sampler", osc);
                self.m.step(Step::Sample { module: osc.into(), file });
                self.m.setting(osc, "embedded", "on");
                // Electra plays a sample as recorded at its key 60, 130.81 Hz, CalmSynth's C3.
                self.m.setting(osc, "root key", "C3");
                // Measured: Electra reads between a sample's frames through a cubic of the four
                // about it, which leaves the sample's images above its band played low, between
                // what a line and a sinc leave (work/electra interp3.py, interp4.py).
                self.m.setting(osc, "reading", "cubic");
                let rate = f64::from(sample.rate.max(1));
                let length = sample.frames.len() as f64 / rate;
                self.sample_lengths.push((osc.to_string(), length));
                let looped = self.p(layer, &format!("LoopMod{n}")) >= 0.5 / 128.0 && sample.loop_end > sample.loop_start + 1;
                if looped {
                    self.m.setting(osc, "mode", "loop");
                    self.m.set(osc, "loop start", sample.loop_start as f64 / rate);
                    self.m.set(osc, "loop end", sample.loop_end as f64 / rate);
                } else {
                    self.m.set(osc, "end point", length);
                }
                let start = f64::from(self.p(layer, &format!("Start{n}")));
                if start > 0.0 && start < 0.99 {
                    self.m.set(osc, "start point", start * length);
                }
                let level = format!("{osc} level");
                self.add("gain", &level);
                self.m.set(&level, "amplitude", f64::from(SAMPLE_GAIN));
                self.levels.push(level);
                Ok(format!("sample of {:.2} s{}", length, if looped { ", looped" } else { "" }))
            }
            4 => {
                let wave = self.preset.waves.get(3 * layer + k).filter(|w| !w.is_empty()).ok_or("a custom wave the preset does not hold")?;
                let wave: Vec<f32> = wave.iter().map(|&v| f32::from(v) / 32768.0).collect();
                // Measured: Pw bends the wave's first half into the first (1 - Pw) / 2 of the cycle.
                let frames: Vec<Vec<f32>> = (0..WARPS).map(|f| warped(&wave, f as f32 / (WARPS - 1) as f32)).collect();
                let bytes = frames_wav(&frames)?;
                let file = self.scratch_file("custom wave", &bytes)?;
                self.add("wavetable (Electra X)", osc);
                self.m.step(Step::Wavetable { module: osc.into(), file });
                self.rest(osc, "position", pw);
                Ok("custom wave".into())
            }
            5 => {
                let index = pick(self.p(layer, &format!("AnaWave{n}")));
                let analog = ANALOGS.iter().find(|a| a.index == index).ok_or_else(|| format!("analog wave {index}, not made yet"))?;
                let frames: Vec<Vec<f32>> = if analog.shape == Shape::PulseWidth {
                    (0..WARPS).map(|f| pulse(0.5 * (1.0 - f as f32 / (WARPS - 1) as f32), analog.level / ELECTRA_GAIN)).collect()
                } else {
                    vec![analog.shape.frame_with_h1(analog.level / ELECTRA_GAIN)]
                };
                let bytes = frames_wav(&frames)?;
                let file = self.scratch_file(&format!("analog {}", analog.name), &bytes)?;
                self.add("wavetable (Electra X)", osc);
                self.m.step(Step::Wavetable { module: osc.into(), file });
                if analog.shape == Shape::PulseWidth {
                    self.rest(osc, "position", pw);
                }
                Ok(format!("analog {}", analog.name))
            }
            _ => Err(format!("a {} oscillator, not made yet", TYPES.get(kind).copied().unwrap_or("unknown"))),
        }
    }

    /// Oscillator `k` of a layer, into the filters' inputs; its name where it was made.
    fn oscillator(&mut self, layer: usize, k: usize, filter_in: &[String; 2]) -> Option<String> {
        let (l, n) = (layer + 1, k + 1);
        if self.p(layer, &format!("On{n}")) < 0.5 {
            return None;
        }
        let osc = format!("L{l} osc {n}");
        let kind = pick(self.p(layer, &format!("SynType{n}")));
        let shown = match self.source_module(layer, k, &osc) {
            Ok(shown) => shown,
            Err(why) => {
                self.m.say(format!("Layer {l} oscillator {n}: {why}; left out."));
                return None;
            }
        };
        self.kinds.push((osc.clone(), kind));
        // The pitch: Electra's key 60 plays 130.81 Hz, an octave below the usual, and its key
        // follow tracks about key 60; the input's rest is from 440 Hz times the tracking's share
        // of the note, so its rest at 440 is the offset, less 21, plus 9 per whole tracking.
        let track = tracking(self.p(layer, &format!("KeyFol{n}")));
        let ratio = INTERVALS[steps(self.p(layer, &format!("Interv{n}")), 7)];
        let offset = 12.0 * f64::from(octave(self.p(layer, &format!("Oct{n}"))))
            + f64::from(semitone(self.p(layer, &format!("Semi{n}"))))
            + cents(self.p(layer, &format!("Detune{n}"))) / 100.0
            + 12.0 * ratio.log2();
        self.m.setting(&osc, "key tracking", &number(track));
        let shift = self.pitch_offsets.iter().find(|(m, _)| *m == osc).map_or(0.0, |&(_, s)| s);
        // A sampler's pitch is from its root, C3, which its tracking follows from the note: at
        // key 60, an octave up, less 12 per whole tracking, so that at none it plays as recorded.
        let at_rest = if kind == 3 { -12.0 * track } else { -21.0 + 9.0 * track };
        self.rest(&osc, "pitch", offset + shift + at_rest);
        let tone = f64::from(2.0 * self.p(layer, &format!("Tone{n}")) - 1.0);
        // A sample has no tone of its own: Electra's is a module after it, following its pitch,
        // made where the tone is turned or the matrix turns it.
        let mut toned = None;
        if kind == 3 {
            let turned = (1..=10).any(|k| {
                pick(self.p(layer, &format!("MatSrc{k}"))) != 0 && pick(self.p(layer, &format!("MatDst{k}"))) == 19 + n
            });
            if tone.abs() > 0.005 || turned {
                let t = format!("{osc} tone");
                self.add("tone (Electra X)", &t);
                self.m.setting(&t, "key tracking", &number(track));
                self.rest(&t, "pitch", offset - 21.0 + 9.0 * track);
                self.rest(&t, "tone", tone);
                self.tones.push((osc.clone(), t.clone()));
                toned = Some(t);
            }
        } else {
            self.rest(&osc, "tone", tone);
        }
        if matches!(kind, 0 | 1 | 4 | 5) || self.pitch_offsets.iter().any(|(m, _)| *m == osc) {
            let start = self.p(layer, &format!("Start{n}"));
            if start >= 0.99 {
                self.m.setting(&osc, "free running", "on");
            } else {
                self.m.setting(&osc, "start", &number(f64::from(start)));
            }
        }
        let gain = format!("L{l} osc {n} volume");
        self.add("gain", &gain);
        self.rest(&gain, "amplitude", f64::from(self.p(layer, &format!("Vol{n}"))));
        let level = format!("{osc} level");
        let mut last = osc.clone();
        for next in [self.levels.contains(&level).then_some(level), toned].into_iter().flatten() {
            self.m.connect(&last, "audio", &next, "audio");
            last = next;
        }
        self.m.connect(&last, "audio", &gain, "audio");
        // KeyStar and KeyEnd, times 128, are the lowest and highest keys it plays (measured).
        let (low, high) = (
            (128.0 * self.p(layer, &format!("KeyStar{n}"))).round(),
            (128.0 * self.p(layer, &format!("KeyEnd{n}"))).round(),
        );
        if low > 0.0 || high < 127.0 {
            let keys = format!("L{l} osc {n} keys");
            let formula = format!("if(x * 127 >= {}, if(x * 127 <= {}, 1, 0), 0)", low - 0.5, high + 0.5);
            self.function(&keys, &formula);
            let name = self.m.fresh(&format!("{keys} in"));
            self.m.modulate(&self.note, "key", &keys, "x", 0.0, 1.0, &name);
            let name = self.m.fresh(&format!("{keys} out"));
            self.m.modulate(&keys, "out", &gain, "amplitude", 0.0, 1.0, &name);
            self.m.combines(&name, true);
            self.m.say(format!("Layer {l} oscillator {n}: keys {low} to {high} only."));
        }
        // FiltMix sends it to filter 1 at 0 and filter 2 at 1, a crossfade between.
        let mix = f64::from(self.p(layer, &format!("FiltMix{n}")));
        let mix_moved = (1..=10).any(|s| {
            pick(self.p(layer, &format!("MatSrc{s}"))) != 0 && pick(self.p(layer, &format!("MatDst{s}"))) == 83 + n
        });
        if mix_moved {
            // The matrix moves the mix: a function of it sets both sends, not stopped at its ends
            // (measured: at 1.3, filter 1 hears 0.3 of it turned over and filter 2 1.3).
            let f = format!("L{l} osc {n} mix");
            self.function(&f, "x");
            // Its range any, it declares -1 to 1: filter 1 hears 1 - x, filter 2 x.
            self.m.setting(&f, "range", "any");
            self.rest(&f, "x", mix);
            for (fi, a, b) in [(0, 2.0, 0.0), (1, -1.0, 1.0)] {
                let send = format!("L{l} osc {n} to filter {}", fi + 1);
                self.add("gain", &send);
                self.m.set(&send, "amplitude", 0.0);
                self.m.connect(&gain, "audio", &send, "audio");
                self.m.connect(&send, "audio", &filter_in[fi], "audio");
                let m = self.m.fresh(&format!("{f} to filter {}", fi + 1));
                self.m.modulate(&f, "out", &send, "amplitude", a, b, &m);
                self.m.combines(&m, false);
            }
        } else if mix <= 1e-3 {
            self.m.connect(&gain, "audio", &filter_in[0], "audio");
        } else if mix >= 1.0 - 1e-3 {
            self.m.connect(&gain, "audio", &filter_in[1], "audio");
        } else {
            for (f, share) in [(0, 1.0 - mix), (1, mix)] {
                let send = format!("L{l} osc {n} to filter {}", f + 1);
                self.add("gain", &send);
                self.m.set(&send, "amplitude", share);
                self.m.connect(&gain, "audio", &send, "audio");
                self.m.connect(&send, "audio", &filter_in[f], "audio");
            }
        }
        self.m.say(format!("Layer {l} oscillator {n}: {shown}."));
        Some(osc)
    }

    /// Electra's FM: oscillator 1 bends oscillator 2's phase by Fm1, and 2 bends 3's by Fm2, the
    /// modulator heard whatever its volume, so long as it is on.
    fn fm(&mut self, layer: usize, oscs: &[(usize, String)]) {
        let l = layer + 1;
        for k in 1..=2 {
            let amount = self.p(layer, &format!("Fm{k}"));
            let used = (1..=10).any(|s| {
                pick(self.p(layer, &format!("MatSrc{s}"))) != 0 && pick(self.p(layer, &format!("MatDst{s}"))) == 25 + k
            });
            if amount <= 0.0 && !used {
                continue;
            }
            let (Some(from), Some(to)) =
                (oscs.iter().find(|(o, _)| *o == k - 1), oscs.iter().find(|(o, _)| *o == k))
            else {
                if self.p(layer, &format!("On{k}")) >= 0.5 && self.p(layer, &format!("On{}", k + 1)) >= 0.5 {
                    self.m.say(format!("Layer {l}: FM from oscillator {k} to {} is not made, one of them not being made.", k + 1));
                }
                continue;
            };
            let carrier_kind = self.kinds.iter().find(|(m, _)| *m == to.1).map_or(0, |&(_, c)| c);
            let is_wave = carrier_kind != 3 && !(carrier_kind == 2 && !self.pitch_offsets.iter().any(|(m, _)| *m == to.1));
            if !is_wave {
                // Measured: FM onto Electra's noise changes nothing that can be heard, each
                // octave band within 0.5 dB.
                if carrier_kind == 2 {
                    self.m.say(format!("Layer {l}: FM from oscillator {k} to {} is left out, as on a noise it changes nothing heard.", k + 1));
                    continue;
                }
                // Measured (work/electra fms12.py): Electra's FM moves where a sample is read by
                // SAMPLE_FM cycles of the note a unit of the modulator, at its amount squared.
                let level = format!("{} level", from.1);
                let source = if self.levels.contains(&level) { level } else { from.1.clone() };
                let depth = format!("{} phase", to.1);
                self.add("gain", &depth);
                self.m.connect(&source, "audio", &depth, "audio");
                self.m.connect(&depth, "audio", &to.1, "phase");
                if used {
                    // Measured (work/electra fmm1.py): a slot adds to Fm before it is squared,
                    // and the sum stops at 0 and 1. The slots move the function's x.
                    let f = format!("{} fm amount", to.1);
                    self.function(&f, "clamp(x, 0, 1) ^ 2");
                    self.rest(&f, "x", f64::from(amount));
                    self.m.set(&depth, "amplitude", 0.0);
                    let name = self.m.fresh(&format!("{f} out"));
                    self.m.modulate(&f, "out", &depth, "amplitude", 0.0, f64::from(SAMPLE_FM), &name);
                    self.m.combines(&name, false);
                    self.sample_fm.push(to.1.clone());
                } else {
                    self.m.set(&depth, "amplitude", f64::from(SAMPLE_FM * amount * amount));
                }
                self.m.say(format!("Layer {l}: oscillator {k} FMs the sample of oscillator {} at {:.0}.", k + 1, amount * 100.0));
                continue;
            }
            let level = format!("{} level", from.1);
            let source = if self.levels.contains(&level) { level } else { from.1.clone() };
            self.m.connect(&source, "audio", &to.1, "fm");
            self.rest(&to.1, "fm amount", f64::from(amount));
            self.fm_carriers.push(to.1.clone());
            self.m.say(format!("Layer {l}: oscillator {k} FMs oscillator {} at {:.0}.", k + 1, amount * 100.0));
        }
    }

    /// Electra's hard sync: oscillator 2 begins its cycle again as 1's comes round, by Sync1,
    /// and 3 as 2's does, by Sync2.
    fn sync(&mut self, layer: usize, oscs: &[(usize, String)]) {
        let l = layer + 1;
        for k in 1..=2 {
            if self.p(layer, &format!("Sync{k}")) < 0.5 {
                continue;
            }
            let found = |o: usize| oscs.iter().find(|(i, _)| *i == o).map(|(_, n)| n.clone());
            let wave = |b: &Self, name: &str| {
                let kind = b.kinds.iter().find(|(m, _)| m == name).map_or(3, |&(_, c)| c);
                matches!(kind, 0 | 1 | 4 | 5) || b.pitch_offsets.iter().any(|(m, _)| m == name)
            };
            let noise = |b: &Self, name: &str| {
                b.kinds.iter().any(|(m, c)| m == name && *c == 2) && !b.pitch_offsets.iter().any(|(m, _)| m == name)
            };
            match (found(k - 1), found(k)) {
                // Measured: a noise synced to anything stays the noise it was.
                (Some(_), Some(to)) if noise(self, &to) => {
                    self.m.say(format!("Layer {l}: the sync of oscillator {} to {k} is left out, as a noise synced stays as it was.", k + 1));
                }
                // Measured: a wave synced to a noise begins its cycle again where a noise of the
                // noise's own crosses zero rising, every two cycles of its pitch or so, which
                // the noise's sync output gives.
                (Some(from), Some(to)) if wave(self, &to) && (wave(self, &from) || noise(self, &from)) => {
                    let name = self.m.fresh(&format!("{to} sync"));
                    self.m.modulate(&from, "sync", &to, "sync", 0.0, 1.0, &name);
                    self.m.say(format!("Layer {l}: oscillator {} is synced to oscillator {k}.", k + 1));
                }
                // Measured (work/electra ssync1.py, on Complexx kit BN, where the two never sound
                // on the same key): a sample synced to a sample is read 1.8 to 2 samples of the
                // output ahead of where it would be, and is otherwise the same to -27 dB; so it
                // starts that much later in the sample, at the middle of the keys it plays.
                (Some(_), Some(to)) if self.kinds.iter().any(|(m, c)| *m == to && *c == 3) => {
                    let n = k + 1;
                    let low = (128.0 * self.p(layer, &format!("KeyStar{n}"))).round();
                    let high = (128.0 * self.p(layer, &format!("KeyEnd{n}"))).round();
                    let speed = 2f64.powf((f64::from(low + high) / 2.0 - 60.0) / 12.0);
                    let length = self.sample_lengths.iter().find(|(m, _)| *m == to).map_or(0.0, |&(_, s)| s);
                    let start = f64::from(self.p(layer, &format!("Start{n}")));
                    let start = if start > 0.0 && start < 0.99 { start * length } else { 0.0 };
                    self.m.set(&to, "start point", start + 1.9 * speed / 48000.0);
                    self.m.say(format!("Layer {l}: oscillator {n}, a sample synced to oscillator {k}, starts as it does synced."));
                }
                // An oscillator that is off neither syncs nor is synced.
                _ if self.p(layer, &format!("On{k}")) < 0.5 || self.p(layer, &format!("On{}", k + 1)) < 0.5 => {}
                _ => self.m.say(format!("Layer {l}: the sync of oscillator {} to {k} is not made.", k + 1)),
            }
        }
    }

    /// Where a matrix slot's move of an oscillator's input lands, by the oscillator's type: a
    /// hypersaw's Pw is its detune, and a noise or sample has no Pw (nor a sample a tone).
    fn retarget(&self, module: String, input: &'static str, scale: f64) -> Option<(String, &'static str, f64)> {
        let kind = self.kinds.iter().find(|(m, _)| *m == module).map(|&(_, k)| k);
        if input == "drive" && !self.distortions.contains(&module) {
            return None;
        }
        match (kind, input) {
            (Some(1), "position") => {
                let slope = self.hypersaws.iter().find(|(m, _)| *m == module).map_or(0.0, |&(_, s)| s);
                Some((module, "detune", scale * slope))
            }
            (Some(3), "tone") => self.tones.iter().find(|(o, _)| *o == module).map(|(_, t)| (t.clone(), input, scale)),
            (Some(2 | 3), "position") => None,
            (Some(2), "start offset") => None,
            (Some(3), "start offset") => {
                let length = self.sample_lengths.iter().find(|(m, _)| *m == module).map_or(0.0, |&(_, s)| s);
                Some((module, "start point", scale * length))
            }
            // A sample's FM amount is its function's x.
            (Some(3), "fm amount") if self.sample_fm.contains(&module) => Some((format!("{module} fm amount"), "x", scale)),
            (Some(_), "fm amount") if !self.fm_carriers.contains(&module) => None,
            _ => Some((module, input, scale)),
        }
    }

    /// An effect of Electra's, by its type, mix, and four controls, named `name`: the module made,
    /// or none where it is off or not made.
    /// How an effect's inputs move with its mix and each control, found by making it on the
    /// side with each nudged and seeing what its inputs are set to: for each that moves, the
    /// control (0 the mix, 1 to 4 the controls), the input, and its change for a whole unit.
    fn effect_slopes(&mut self, name: &str, values: [f32; 6]) -> Vec<(usize, String, &'static str, f64)> {
        let mut sets = |values: [f32; 6]| -> Vec<(String, f64)> {
            let saved = std::mem::take(&mut self.m);
            self.effect(name, values);
            let made = std::mem::replace(&mut self.m, saved);
            made.steps
                .into_iter()
                .filter_map(|step| match step {
                    Step::Set { module, input, value } if module == name => Some((input, value)),
                    _ => None,
                })
                .collect()
        };
        let at = sets(values);
        let mut slopes = Vec::new();
        for k in 1..6 {
            let step = if values[k] > 0.9 { -0.05 } else { 0.05 };
            let mut nudged = values;
            nudged[k] += step;
            for (input, value) in sets(nudged) {
                let Some(was) = at.iter().find(|(i, _)| *i == input).map(|(_, v)| *v) else { continue };
                if (value - was).abs() > 1e-9 {
                    let input: &'static str = Box::leak(input.into_boxed_str());
                    slopes.push((k - 1, name.to_string(), input, (value - was) / f64::from(step)));
                }
            }
        }
        slopes
    }

    fn effect(&mut self, name: &str, [kind, mix, p1, p2, p3, p4]: [f32; 6]) -> Option<String> {
        use calmsynth_dsp::electra::delay;
        let index = pick(kind);
        if index == 0 {
            return None;
        }
        if let Some(delay::Kind::Echo) = delay::Kind::of(index) {
            // Measured: its times are its first and second controls squared, in seconds, the
            // left's and the right's; its third its tone, its fourth where the feedback goes.
            self.add("delay (Electra X)", name);
            self.m.setting(name, "type", "echo");
            self.m.set(name, "time", f64::from(p1 * p1));
            self.m.set(name, "right time", f64::from(p2 * p2));
            self.m.set(name, "damping", f64::from(p3));
            self.m.set(name, "feedback", f64::from(p4));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Echo, {:.3} s and {:.3} s.", p1 * p1, p2 * p2));
            return Some(name.to_string());
        }
        if let Some(d) = delay::Kind::of(index) {
            self.add("delay (Electra X)", name);
            self.m.setting(name, "type", d.name());
            self.m.setting(name, "tempo sync", "on");
            // Seconds at 120 beats a minute, half a second a beat.
            self.m.set(name, "time", f64::from(delay::beats(p1)) * 0.5);
            // Measured: Wide's controls are time, feedback, high cut, low cut; Fat's time, high
            // cut, low cut, and wobble; Dual's left time, right time, high cut,
            // feedback.
            match d {
                delay::Kind::Wide => {
                    self.m.set(name, "feedback", f64::from(p2));
                    self.m.set(name, "damping", f64::from(p3));
                    self.m.set(name, "low cut", f64::from(p4));
                }
                delay::Kind::Fat => {
                    self.m.set(name, "damping", f64::from(p2));
                    self.m.set(name, "low cut", f64::from(p3));
                    self.m.set(name, "wobble", f64::from(p4));
                }
                delay::Kind::Dual => {
                    self.m.set(name, "right time", f64::from(delay::beats(p2)) * 0.5);
                    self.m.set(name, "damping", f64::from(p3));
                    self.m.set(name, "feedback", f64::from(p4));
                }
                _ => {
                    self.m.set(name, "feedback", f64::from(p2));
                    self.m.set(name, "damping", f64::from(p3));
                }
            }
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's {} delay, {:.3} beats.", d.name(), delay::beats(p1)));
            return Some(name.to_string());
        }
        if index == 18 {
            self.add("compressor (Electra X)", name);
            self.m.set(name, "threshold", f64::from(p1));
            self.m.set(name, "attack", f64::from(p2));
            self.m.set(name, "release", f64::from(p3));
            self.m.set(name, "depth", f64::from(p4));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Compressor."));
            return Some(name.to_string());
        }
        if index == 17 && name == "master effect" {
            // Measured: as the master effect, Electra's Trance Gate leaves the sound as it is.
            self.m.say(format!("The {name}: Electra's Trance Gate, which does not gate as the master effect, so it is left out."));
            return None;
        }
        if index == 17 {
            self.add("trance gate (Electra X)", name);
            self.m.set(name, "pattern", f64::from(p1));
            self.m.set(name, "rate", f64::from(p2));
            self.m.set(name, "smoothing", f64::from(p3));
            self.m.set(name, "shift", f64::from(p4));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Trance Gate, pattern {}.", calmsynth_dsp::electra::gate::pattern(p1) + 1));
            return Some(name.to_string());
        }
        // Its second vocoder, 41, measured the same as 22 within a decibel wherever it sounds,
        // only its noise floor lower.
        if index == 22 || index == 41 {
            self.add("vocoder (Electra X)", name);
            self.m.set(name, "formant", f64::from(p1));
            self.m.set(name, "stereo", f64::from(p2));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Vocoder, the left side the voice and the right what speaks."));
            return Some(name.to_string());
        }
        if index == 19 {
            self.add("tube amp (Electra X)", name);
            self.m.set(name, "drive", f64::from(p1));
            self.m.set(name, "gain", f64::from(p2));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Tube Amp."));
            return Some(name.to_string());
        }
        if index == 9 {
            self.add("multitap (Electra X)", name);
            self.m.setting(name, "tempo sync", "on");
            self.m.set(name, "time", f64::from(calmsynth_dsp::electra::multitap::beats(p1)) * 0.5);
            self.m.set(name, "feedback", f64::from(p2));
            self.m.set(name, "pattern", f64::from(p3));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Multitap, pattern {}.", calmsynth_dsp::electra::multitap::pattern(p3) + 1));
            return Some(name.to_string());
        }
        if index == 11 {
            use calmsynth_dsp::electra::chorus;
            self.add("chorus (Electra X)", name);
            self.m.setting(name, "type", "chorus");
            self.m.set(name, "rate", f64::from(chorus::chorus_rate(p1)));
            self.m.set(name, "depth", f64::from(p2));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Chorus."));
            return Some(name.to_string());
        }
        if index == 12 {
            use calmsynth_dsp::electra::chorus;
            self.add("chorus (Electra X)", name);
            self.m.setting(name, "type", "ensemble");
            self.m.set(name, "rate", f64::from(chorus::ensemble_rate(p1)));
            self.m.set(name, "depth", f64::from(p2));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Ensemble."));
            return Some(name.to_string());
        }
        if index == 14 {
            use calmsynth_dsp::electra::flanger;
            self.add("flanger (Electra X)", name);
            self.m.set(name, "rate", f64::from(flanger::rate(p1)));
            self.m.set(name, "depth", f64::from(p2));
            self.m.set(name, "feedback", f64::from(p3));
            self.m.set(name, "delay", f64::from(p4));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Flanger."));
            return Some(name.to_string());
        }
        if index == 69 {
            // Measured: its first control the all-passes' count, its second their coefficient;
            // its third and fourth do nothing.
            self.add("laser (Electra X)", name);
            self.m.set(name, "length", f64::from(p1));
            self.m.set(name, "brightness", f64::from(p2));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Laser Pu."));
            return Some(name.to_string());
        }
        if index == 15 {
            use calmsynth_dsp::electra::rotary;
            self.add("rotary (Electra X)", name);
            self.m.set(name, "speed", f64::from(rotary::speed(p1)));
            self.m.set(name, "depth", f64::from(p2));
            self.m.set(name, "wobble rate", f64::from(rotary::wobble_rate(p3)));
            self.m.set(name, "wobble", f64::from(p4));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Rotary."));
            return Some(name.to_string());
        }
        if index == 75 {
            use calmsynth_dsp::electra::unison;
            self.add("hyper unison (Electra X)", name);
            self.m.set(name, "voices", unison::voices(p2) as f64);
            self.m.set(name, "depth", f64::from(p1));
            self.m.set(name, "rate", f64::from(unison::rate(p3)));
            self.m.set(name, "width", f64::from(p4));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Hyper Unison."));
            return Some(name.to_string());
        }
        if index == 37 || index == 38 {
            // Measured: its second to fourth controls do nothing.
            self.add("tremolo (Electra X)", name);
            self.m.set(name, "rate", f64::from(calmsynth_dsp::electra::tremolo::rate(p1)));
            if index == 38 {
                self.m.setting(name, "sides", "opposite");
            }
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Tremolo."));
            return Some(name.to_string());
        }
        if (53..=55).contains(&index) {
            // Measured: their second to fourth controls do nothing.
            let (kind, shown) = [("soft clip", "Soft Clip"), ("hard clip", "Hard Clip"), ("rectify", "Rectify")][index - 53];
            self.add("saturate (Electra X)", name);
            self.m.setting(name, "type", kind);
            self.m.set(name, "drive", f64::from(p1));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's {shown}."));
            return Some(name.to_string());
        }
        if index == 52 {
            // Measured: its second to fourth controls do nothing.
            self.add("saturate (Electra X)", name);
            self.m.set(name, "drive", f64::from(p1));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Saturate."));
            return Some(name.to_string());
        }
        if index == 50 {
            use calmsynth_dsp::electra::reflections;
            // Measured: its fourth control does nothing.
            let [dry, each, both] = reflections::levels(p2);
            self.add("reflections (Electra X)", name);
            self.m.set(name, "time", f64::from(reflections::time(p1)));
            self.m.set(name, "feedback", f64::from(reflections::FEEDBACK * p2));
            self.m.set(name, "dry", f64::from(dry));
            self.m.set(name, "echoes", f64::from(each));
            self.m.set(name, "late", f64::from(both));
            self.m.set(name, "damping", f64::from(reflections::damping(p3)));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Reflections."));
            return Some(name.to_string());
        }
        if index == 47 {
            use calmsynth_dsp::electra::tape;
            self.add("tape delay (Electra X)", name);
            self.m.setting(name, "tempo sync", "on");
            // Seconds at 120 beats a minute, half a second a beat.
            self.m.set(name, "time", f64::from(tape::beats(p1)) * 0.5);
            self.m.set(name, "level", f64::from(tape::LEVEL * p2));
            self.m.set(name, "feedback", f64::from(-p2));
            self.m.set(name, "tone", f64::from(tape::tone(p3)));
            self.m.set(name, "wow", f64::from(tape::wow(p4)));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Tape Delay, {:.3} beats.", tape::beats(p1)));
            return Some(name.to_string());
        }
        if index == 65 {
            use calmsynth_dsp::electra::stereo;
            // Measured: its third and fourth controls do nothing.
            self.add("chorus S (Electra X)", name);
            self.m.set(name, "rate", f64::from(stereo::chorus_rate(p1)));
            self.m.set(name, "depth", f64::from(p2));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Chorus S."));
            return Some(name.to_string());
        }
        if index == 76 {
            use calmsynth_dsp::electra::stereo;
            // Measured: its third and fourth controls do nothing.
            self.add("haas (Electra X)", name);
            self.m.set(name, "time", f64::from(stereo::haas_time(p1)));
            self.m.setting(name, "side", if p2 < 0.5 { "left" } else { "right" });
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Haas Effect."));
            return Some(name.to_string());
        }
        if index == 66 {
            use calmsynth_dsp::electra::stereo;
            // Measured: its fourth control does nothing.
            self.add("stereo flanger (Electra X)", name);
            self.m.set(name, "rate", f64::from(stereo::flange_rate(p1)));
            self.m.set(name, "depth", f64::from(stereo::flange_depth(p2)));
            self.m.set(name, "feedback", f64::from(stereo::FLANGE_FEEDBACK * p3));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Stereo Flanger."));
            return Some(name.to_string());
        }
        // Electra's effect 35, also named Vibrato, renders the same as 36 to within 0.1 dB.
        if index == 35 || index == 36 {
            use calmsynth_dsp::electra::vibrato;
            // Measured: its third and fourth controls do nothing.
            self.add("vibrato (Electra X)", name);
            self.m.set(name, "rate", f64::from(vibrato::rate(p1)));
            self.m.set(name, "depth", f64::from(p2));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Vibrato."));
            return Some(name.to_string());
        }
        if index == 20 {
            // Measured: the master EQ with the mid band's frequency on the third control; its mix
            // does nothing.
            self.add("EQ (Electra X)", name);
            self.m.set(name, "low", f64::from(p1));
            self.m.set(name, "mid", f64::from(p2));
            self.m.set(name, "mid frequency", f64::from(p3));
            self.m.set(name, "high", f64::from(p4));
            self.m.say(format!("The {name}: Electra's Equalizer."));
            return Some(name.to_string());
        }
        if index == 33 {
            let s = calmsynth_dsp::electra::phaser::settings(p1, p2, p3, p4);
            self.add("phaser (Electra X)", name);
            for (input, v) in ["dry", "wet", "feedback", "top", "octaves", "rate"].iter().zip(s) {
                self.m.set(name, input, f64::from(v));
            }
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Phaser F."));
            return Some(name.to_string());
        }
        if index == 13 {
            let (s, stages) = calmsynth_dsp::electra::phaser::settings_13(p1, p2, p3, p4);
            self.add("phaser (Electra X)", name);
            for (input, v) in ["dry", "wet", "feedback", "top", "octaves", "rate"].iter().zip(s) {
                self.m.set(name, input, f64::from(v));
            }
            self.m.set(name, "stages", stages as f64);
            self.m.set(name, "spread", f64::from(calmsynth_dsp::electra::phaser::SPREAD));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Phaser."));
            return Some(name.to_string());
        }
        if index == 34 {
            let s = calmsynth_dsp::electra::phaser::settings_s(p1, p2, p3, p4);
            self.add("phaser (Electra X)", name);
            self.m.setting(name, "sides", "opposite");
            for (input, v) in ["dry", "wet", "feedback", "top", "octaves", "rate"].iter().zip(s) {
                self.m.set(name, input, f64::from(v));
            }
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Phaser S."));
            return Some(name.to_string());
        }
        if index == 32 {
            use calmsynth_dsp::electra::chorus;
            self.add("chorus (Electra X)", name);
            self.m.setting(name, "type", "wide");
            self.m.set(name, "rate", f64::from(chorus::rate(p1)));
            self.m.set(name, "depth", f64::from(p2));
            self.m.set(name, "feedback", f64::from(chorus::COEFFICIENT * p3));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Chorus Wide."));
            return Some(name.to_string());
        }
        if index == 21 || index == 67 || index == 68 {
            use calmsynth_dsp::electra::surround;
            // Measured: only the first control does anything.
            let (kind, shown) = match index {
                21 => ("surround", "Surround"),
                67 => ("turning", "Surround 2"),
                _ => ("widener", "Stereo Widener"),
            };
            self.add("surround (Electra X)", name);
            self.m.setting(name, "type", kind);
            self.m.set(name, "place", f64::from(p1));
            self.m.set(name, "rate", f64::from(surround::turn_rate(p1)));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's {shown}."));
            return Some(name.to_string());
        }
        if index == 49 {
            use calmsynth_dsp::electra::resonator;
            self.add("resonator (Electra X)", name);
            self.m.set(name, "time", f64::from(resonator::time(p1)));
            self.m.set(name, "feedback", f64::from(resonator::feedback(p2)));
            self.m.set(name, "low pass", f64::from(resonator::low_pass(p3)));
            self.m.set(name, "low cut", f64::from(resonator::low_cut(p4)));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Resonator, {:.3} s.", resonator::time(p1)));
            return Some(name.to_string());
        }
        if index == 72 {
            use calmsynth_dsp::electra::gated;
            self.add("gated reverb (Electra X)", name);
            self.m.set(name, "size", f64::from(p1));
            self.m.set(name, "start", f64::from(p2));
            self.m.set(name, "high cut", f64::from(gated::high_cut(p3)));
            self.m.set(name, "low cut", f64::from(gated::low_cut(p4)));
            self.m.set(name, "mix", f64::from(mix));
            let (on, end) = gated::span(p1);
            self.m.say(format!("The {name}: Electra's Reverb G, a burst from {on:.3} s to {end:.3} s."));
            return Some(name.to_string());
        }
        if index == 64 {
            // Measured: a hiss whatever the sound, its second control the pink noise and its
            // first the white; its third and fourth do nothing.
            self.add("noise effect (Electra X)", name);
            self.m.set(name, "pink", f64::from(p2));
            self.m.set(name, "white", f64::from(p1));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's Noise."));
            return Some(name.to_string());
        }
        if index == 56 || index == 63 {
            // Measured: their second to fourth controls do nothing.
            let (kind, shown) = if index == 56 { ("bitcrush", "Bitcrush") } else { ("degrader", "Degrader") };
            self.add("saturate (Electra X)", name);
            self.m.setting(name, "type", kind);
            self.m.set(name, "drive", f64::from(p1));
            self.m.set(name, "mix", f64::from(mix));
            self.m.say(format!("The {name}: Electra's {shown}."));
            return Some(name.to_string());
        }
        // Measured: the effects Electra shows as a dash, and its empty slots, pass the sound
        // untouched.
        if [1, 5, 10, 16, 23, 31, 39, 42, 51, 62, 70, 74, 77, 78, 79].contains(&index) {
            self.m.say(format!("The {name}: Electra's effect {index}, a dash, which passes the sound untouched, so it is left out."));
            return None;
        }
        if let Some(r) = calmsynth_dsp::electra::reverb::shape(index, p1, p2, p4) {
            self.add("reverb (Electra X)", name);
            self.m.set(name, "low decay", f64::from(r.low));
            self.m.set(name, "decay", f64::from(r.mid));
            self.m.set(name, "high decay", f64::from(r.high));
            self.m.set(name, "predelay", f64::from(r.predelay));
            self.m.set(name, "level", f64::from(r.level));
            self.m.set(name, "mix", f64::from(mix));
            if r.high_cut > 0.0 {
                self.m.set(name, "high cut", f64::from(r.high_cut));
            }
            if r.low_cut > 0.0 {
                self.m.set(name, "low cut", f64::from(r.low_cut));
            }
            self.m.say(format!("The {name}: Electra's reverb {index}, a decay of {:.2} s.", r.mid));
            return Some(name.to_string());
        }
        self.m.say(format!("The {name}: Electra's effect {index} is not made yet."));
        None
    }

    /// The note's polyphony, glide, and bend range, as the first sounding layer's play mode,
    /// glide, and pitch wheel have them.
    fn voices(&mut self, layers: &[usize]) {
        let Some(&layer) = layers.first() else {
            return;
        };
        let mode = pick(self.p(layer, "PlayMode"));
        let glide = self.p(layer, "GlideSpd");
        let others: Vec<usize> = layers[1..].to_vec();
        if others.iter().any(|&l| pick(self.p(l, "PlayMode")).min(2) != mode.min(2) || self.p(l, "GlideSpd") != glide) {
            self.m.say(format!("Layers play differently; the note plays as layer {} does.", layer + 1));
        }
        // Measured: a glide nears its key exponentially, its time constant 17.4 ms at Glide 64,
        // 6.5 times as long for each step of the control from 0 to 1; done to 1% in 4.6 of them.
        let constant = 0.0174 * (6.5 * (f64::from(glide) - 0.5)).exp();
        let seconds = 4.6 * constant;
        let glides = glide > 0.0 && seconds >= 0.005;
        match mode {
            0 => self.m.setting(&self.note, "polyphony", if glides { "mono with glide" } else { "mono retriggering" }),
            1 => self.m.setting(&self.note, "polyphony", "mono with glide"),
            _ => {
                if glides {
                    self.m.setting(&self.note, "smart glide", "from the last note");
                }
            }
        }
        if glides {
            self.m.setting(&self.note, "glide by", "time");
            self.m.setting(&self.note, "glide time", &number(seconds));
            // Nine tenths of the way halfway through, as an exponential is.
            self.m.setting(&self.note, "glide halfway", "0.9");
        }
        const BENDS: [f64; 8] = [0.0, 1.0, 2.0, 3.0, 4.0, 7.0, 12.0, 24.0];
        let bend = BENDS[pick(self.preset.global("PitchWhl")).min(7)];
        self.m.setting(&self.note, "bend range", &number(bend));
        // Electra keeps where its mod wheel was, and plays from there.
        let wheel = f64::from(self.preset.global("Modwheel"));
        if wheel > 0.0 {
            self.m.setting(&self.note, "mod wheel at start", &number(wheel));
            self.m.say(format!("The {}: its mod wheel starts at {wheel:.3}, where the preset keeps it.", self.note));
        }
        let shown = match mode {
            0 => "mono",
            1 => "legato",
            _ => "poly",
        };
        if glides {
            self.m.say(format!("The {}: {shown}, gliding over {seconds:.3} s, the bend {bend} semitones.", self.note));
        } else {
            self.m.say(format!("The {}: {shown}, the bend {bend} semitones.", self.note));
        }
    }

    /// The arpeggiator, CalmSynth's own, from the first of `layers` that has one on, playing
    /// their note.
    fn arpeggiator(&mut self, layers: &[usize]) {
        let Some(layer) = layers.iter().copied().find(|&l| pick(self.p(l, "ArpType")) >= 2) else {
            return;
        };
        let l = layer + 1;
        let kind = pick(self.p(layer, "ArpType"));
        let (mode, octaves, shown) = match kind {
            2..=5 => ("forward", kind - 1, "up"),
            6..=9 => ("back", kind - 5, "down"),
            10 => ("forward and back", 1, "alternating up"),
            11 => ("back and forward", 1, "alternating down"),
            12 => ("pedal up", 1, "Pop (the lowest key between the others, up)"),
            13 => ("pedal down", 1, "Pop2 (the lowest key between the others, down)"),
            15 => ("chord", 1, "Chordgate (every key at once)"),
            17 => ("chord", 1, "Stack (every key at once, the steps' semitones aside)"),
            18 => ("lowest", 1, "Chord root (the lowest key)"),
            _ => ("forward", 1, "a kind not made yet, played up"),
        };
        // Measured: Stack and Chord root leave the steps' semitones aside.
        let transposes = !matches!(kind, 17 | 18);
        let arp_name = if self.flow.is_none() { "Arpeggiator".to_string() } else { format!("L{l} arpeggiator") };
        let arp = arp_name.as_str();
        self.add("arpeggiator", arp);
        self.m.setting(arp, "mode", mode);
        self.m.set(arp, "octaves", octaves as f64);
        let speed = ARP_SPEEDS[pick(self.p(layer, "ArpSpeed")).min(ARP_SPEEDS.len() - 1)];
        // A step is a sixteenth at speed 1, as measured.
        let step = 0.25 / speed;
        self.m.set(arp, "step length", step);
        // The steps: up to the End mark; a played step's velocity of 8, a dot or dash a tie to
        // the last, Release (11) its end. Electra's marks, as it names them: 0 a dot, 1, 10, 12,
        // and 15 a dash, 2 to 9 velocities 1 to 8, 11 Release, 13 Loop, 14 End; 16, past the
        // list, plays as velocity 8 does (measured).
        let marks: Vec<usize> = (1..=32).map(|k| pick(self.p(layer, &format!("ArpVol{k}")))).collect();
        // Measured: Loop (13) goes back to the first step, taking no step of its own, and End
        // (14) stops the pattern for good: the steps after it, to the sixteenth, are off, and the
        // pattern does not repeat. Without either, the pattern is 16 steps.
        let end = marks[..16].iter().position(|&m| m == 13 || m == 14);
        let length = match end {
            Some(k) if marks[k] == 13 => k.max(1),
            _ => 16,
        };
        let marks: Vec<usize> = match end {
            Some(k) if marks[k] == 14 => marks.iter().enumerate().map(|(i, &m)| if i >= k { 11 } else { m }).collect(),
            _ => marks,
        };
        let played = |m: usize| (2..=9).contains(&m) || m == 16;
        let mut runs = Vec::new();
        let mut slides = false;
        for k in 0..length {
            let on = played(marks[k]);
            self.m.set(arp, &format!("step {}", k + 1), if on { 1.0 } else { 0.0 });
            if on {
                self.m.set(arp, &format!("step {} velocity", k + 1), (marks[k].min(9) - 1) as f64 / 8.0);
                let (semitones, slide) = arp_semitones(pick(self.p(layer, &format!("ArpStp{}", k + 1))));
                if semitones != 0.0 && transposes {
                    self.m.set(arp, &format!("step {} semitones", k + 1), semitones);
                    // Measured: a slide moves evenly from the key to the step's pitch over the
                    // step, whatever the glide (work/electra sl2.py).
                    if slide {
                        self.m.set(arp, &format!("step {} slide", k + 1), 1.0);
                        slides = true;
                    }
                }
                // Measured: a note rings on through the dots and dashes after it, to the next
                // played step or a Release (11), which lets it go.
                let run = (1..=length).find(|d| played(marks[(k + d) % length]) || marks[(k + d) % length] == 11).unwrap_or(length);
                runs.push(run);
                self.m.set(arp, &format!("step {} steps", k + 1), run as f64);
            }
        }
        if runs.is_empty() {
            // Measured: Electra's arpeggiator with no step to play plays nothing; CalmSynth's
            // plays the keys as held, so the layers it plays are made silent.
            self.m.say("Arpeggiator: its pattern plays no step, so its layers are silent, as Electra's are.");
            self.m.remove(arp);
            for &k in layers {
                let amp = format!("L{} amp", k + 1);
                if self.amps.contains(&amp) {
                    self.m.set(&amp, "amplitude", 0.0);
                }
            }
            return;
        }
        // Measured: with Retrigger on, a key begins the pattern; with it off, the pattern follows
        // the song, a step 1 on each bar line (work/electra arps3.py).
        if pick(self.p(layer, "ArpRetri")) == 0 {
            self.m.setting(arp, "timing", "with the host");
        }
        self.m.set(arp, "pattern", 1.0);
        self.m.set(arp, "pattern length", length as f64);
        if matches!(end, Some(k) if pick(self.p(layer, &format!("ArpVol{}", k + 1))) == 14) {
            self.m.setting(arp, "pattern repeats", "off");
        }
        for (from, to) in [("pitch", "pitch in"), ("gate", "gate in"), ("velocity", "velocity in")] {
            self.m.connect(arp, from, &self.note, to);
        }
        // Measured: Electra's arpeggiator plays a key again on the voice it sounds on, so the
        // notes of a held key do not pile up, in phase, as they ring.
        self.m.setting(&self.note, "reuse old voice if key is played again", "on");
        let mut notes = vec![format!(
            "Arpeggiator: from layer {l}, {shown} over {octaves} octave{}, a step a {} of a beat, {length} steps.",
            if octaves == 1 { "" } else { "s" },
            calmsynth_steps::number(step)
        )];
        if slides {
            notes.push("Arpeggiator: Electra's slides slide.".into());
        }
        // Measured: a chord is built on the newest key, in steps of Electra's triads (the third
        // of C major on the white keys, minor on C sharp, D sharp, F sharp, and G sharp, major on
        // B flat, and the fifth always perfect) but for Minor and Major, which count semitones;
        // the arpeggiator walks it as it walks keys.
        if let Some((text, scale, name)) = arp_chord(pick(self.p(layer, "ArpChord"))) {
            self.m.setting(arp, "chord", text);
            if scale {
                self.m.setting(arp, "chord counts", "steps of Electra's triads");
            }
            notes.push(format!("Arpeggiator: Electra's chord {name}, from the newest key."));
        }
        // Measured: of every four steps, at any speed, the first two are 1 + swing/3 of a step
        // long and the next two 1 - swing/3: CalmSynth's swing, two steps swinging together.
        let swing = f64::from(self.p(layer, "ArpSwing"));
        if swing > 0.0 {
            self.m.set(arp, "swing", swing.min(1.0));
            self.m.set(arp, "swing steps", 2.0);
        }
        for note in notes {
            self.m.say(note);
        }
    }
}

/// The made type standing in for an Electra filter type that is not made, and Electra's name for
/// it: the type whose response to noise comes nearest Electra's over cutoffs and resonances
/// (work/electra stand.py). The second FractalF is flat at no resonance and gains a
/// peak as it rises, which EQ Peak has and Bypass has not.
fn stand_in(kind: usize) -> Option<(usize, &'static str)> {
    match kind {
        39 => Some((20, "second FractalF")),
        _ => None,
    }
}

/// The global mix of the layers, where some play in flows of their own.
const LAYERS: &str = "Layers";

/// The steps that make `preset`, with their report.
pub fn import(preset: &Preset, places: &Places) -> Import {
    let mut b = Builder { preset, places, m: Maker::default(), flow: None, note: "note".into(), volume_slots: 0, amps: Vec::new(), limits: Vec::new(), written: 0, kinds: Vec::new(), hypersaws: Vec::new(), pitch_offsets: Vec::new(), levels: Vec::new(), tones: Vec::new(), fm_carriers: Vec::new(), sample_fm: Vec::new(), distortions: Vec::new(), sample_lengths: Vec::new(), resolved: Vec::new(), later: Vec::new(), unmade: Vec::new(), fx_slopes: Vec::new(), rests: Vec::new() };
    let name = preset.name.trim().to_string();
    b.m.step(Step::Name(if name.is_empty() { "Electra X preset".into() } else { name.clone() }));
    b.m.step(Step::Author("from Electra X".into()));
    b.m.say(format!("\"{name}\", an Electra X preset."));
    b.m.remove("waves1");
    b.m.set("voice sum", "amplitude", 1.0);
    // Electra arpeggiates each layer by its own arp. The layers arpeggiated as the first that is,
    // or every layer where none is, are the patch's voices; each other way of playing, the keys
    // or another arp, is a flow with voices of its own, its own note, and its own arpeggiator.
    // Measured: a layer with no oscillator on is silent, its filters not ringing on as they do
    // with one on at no volume.
    let on: Vec<usize> = (0..4)
        .filter(|&l| preset.layer_on(l))
        .filter(|&l| {
            let any = (1..=3).any(|n| b.p(l, &format!("On{n}")) >= 0.5);
            if !any {
                b.m.say(format!("Layer {}: no oscillator is on, so it is silent and left out.", l + 1));
            }
            any
        })
        .collect();
    if on.is_empty() {
        b.m.say("No layer is on: the patch is silent.");
    }
    // A layer's way of playing: none for the keys, or its arp's settings.
    let way = |b: &Builder, l: usize| (pick(b.p(l, "ArpType")) >= 2).then(|| b.arp_settings(l));
    let first = on.iter().copied().find(|&l| pick(b.p(l, "ArpType")) >= 2).and_then(|l| way(&b, l));
    let mut groups: Vec<(Option<Vec<u32>>, Vec<usize>)> = vec![(first, Vec::new())];
    for &l in &on {
        let key = way(&b, l);
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, layers)) => layers.push(l),
            None => groups.push((key, vec![l])),
        }
    }
    let mut last = "voice sum".to_string();
    if groups.iter().filter(|(_, layers)| !layers.is_empty()).count() > 1 {
        // A group gives its voices out summed only to a global module (docs/engine/voices.md,
        // section 2.1): into the voice sum, each of the patch's voices would add them again.
        b.m.add("gain", LAYERS, None);
        b.m.voicing(LAYERS, false);
        b.m.step(Step::Disconnect { from: "voice sum".into(), to: "master".into() });
        b.m.connect("voice sum", "audio", LAYERS, "audio");
        b.m.connect(LAYERS, "audio", "master", "audio");
        last = LAYERS.to_string();
    }
    for (g, (_, layers)) in groups.iter().enumerate() {
        if layers.is_empty() {
            continue;
        }
        if g > 0 {
            let numbers: Vec<String> = layers.iter().map(|l| (l + 1).to_string()).collect();
            let flow = if layers.len() == 1 { format!("Layer {}", numbers[0]) } else { format!("Layers {}", numbers.join(" and ")) };
            b.m.add("flow", &flow, None);
            b.m.setting(&flow, "voicing", "its own voices");
            let note = format!("{flow} note");
            // The note a flow given voices of its own makes is the first free "noteN": "note1",
            // as the last flow's was renamed.
            b.m.step(Step::Rename { module: "note1".into(), name: note.clone() });
            b.m.claim(&note);
            b.m.say(format!("{flow}: played by Electra otherwise than layer {}, so a flow with voices of its own.", groups[0].1.first().map_or(1, |l| l + 1)));
            b.flow = Some(flow);
            b.note = note;
        }
        for &l in layers {
            b.layer(l);
        }
        b.voices(layers);
        b.arpeggiator(layers);
    }
    b.flow = None;
    b.note = "note".into();
    let values = ["Fx1Type", "Fx1Mix", "Fx1Par1", "Fx1Par2", "Fx1Par3", "Fx1Par4"].map(|n| preset.global(n));
    if let Some(fx) = b.effect("master effect", values) {
        b.m.step(Step::Disconnect { from: last.clone(), to: "master".into() });
        b.m.connect(&last, "audio", &fx, "audio");
        b.m.connect(&fx, "audio", "master", "audio");
        last = fx;
    }
    // Measured: the master volume comes after the master effect, so a vocoder hears the layers as
    // they are, and its product is turned down once.
    let volume = squared(preset.global("Volume"));
    if (volume - 1.0).abs() > 1e-6 {
        b.m.add("gain", "Volume", None);
        b.m.voicing("Volume", false);
        b.m.set("Volume", "amplitude", volume);
        b.m.step(Step::Disconnect { from: last.clone(), to: "master".into() });
        b.m.connect(&last, "audio", "Volume", "audio");
        b.m.connect("Volume", "audio", "master", "audio");
        last = "Volume".to_string();
    }
    // The EQ and sound mode, last, where either changes the sound.
    let [low, mid, high] = ["EqLow", "EqMid", "EqHigh"].map(|n| preset.global(n));
    let mode = pick(preset.global("SoundMod"));
    let names = calmsynth_dsp::electra::eq::MODE_NAMES;
    if mode >= names.len() {
        b.m.say(format!("Electra's sound mode {mode} is not made; the patch plays as in Linear."));
    }
    let mode = if mode < names.len() { mode } else { 0 };
    if mode != 0 || [low, mid, high].iter().any(|v| (v - 0.5).abs() > 1e-4) {
        b.m.add("EQ (Electra X)", "EQ", None);
        b.m.setting("EQ", "sound mode", names[mode]);
        b.m.set("EQ", "low", f64::from(low));
        b.m.set("EQ", "mid", f64::from(mid));
        b.m.set("EQ", "high", f64::from(high));
        b.m.step(Step::Disconnect { from: last.clone(), to: "master".into() });
        b.m.connect(&last, "audio", "EQ", "audio");
        b.m.connect("EQ", "audio", "master", "audio");
    }
    b.m.tidy();
    b.m.finish(Vec::new())
}

/// A number as a formula has it, to seven figures.
pub fn figures(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return number(0.0);
    }
    let scale = 10f64.powi(6 - v.abs().log10().floor() as i32);
    number((v * scale).round() / scale)
}

fn number(v: f64) -> String {
    calmsynth_steps::number(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measured_analog_waves_hold_their_harmonics() {
        // Comb 2 as measured: its first harmonic 0.63 of the saw's, its sixth 49 dB under that.
        let (h1, _) = measured_harmonic(5, 1);
        let (h6, _) = measured_harmonic(5, 6);
        assert!((h1 - 0.628).abs() < 0.01, "{h1}");
        assert!(20.0 * (h6 / h1).log10() < -40.0, "{h6}");
        // The impulse's harmonics all start in phase (but for a small delay), falling slowly.
        for k in [2, 10, 50] {
            let (level, phase) = measured_harmonic(7, k);
            assert!(phase.abs() < 0.15 && level > 0.01, "harmonic {k}: {level} {phase}");
        }
        for a in ANALOGS.iter().filter(|a| matches!(a.shape, Shape::Measured(_))) {
            let frame = a.shape.frame_with_h1(a.level);
            let rms = (frame.iter().map(|v| v * v).sum::<f32>() / frame.len() as f32).sqrt();
            assert!(rms > 0.05 && rms < 1.0 && frame.iter().all(|v| v.is_finite()), "{}: {rms}", a.name);
        }
    }

    #[test]
    fn the_steps_are_where_electras_display_steps() {
        // Where the sweep of Electra's display changes.
        assert_eq!(octave(0.0), -4);
        assert_eq!(octave(0.1133), -3);
        assert_eq!(octave(0.4453), 0);
        assert_eq!(octave(0.5586), 1);
        assert_eq!(octave(0.8906), 4);
        assert_eq!(octave(1.0), 4);
        assert_eq!(semitone(0.0781), 1);
        assert_eq!(semitone(0.5391), 7);
        assert_eq!(semitone(0.9258), 12);
        assert_eq!(steps(0.1445, 7), 1);
        assert_eq!(steps(0.8594, 7), 6);
        assert_eq!(tracking(0.0), -1.0);
        assert_eq!(tracking(0.4609), 0.0);
        assert_eq!(tracking(0.7305), 0.5);
        assert_eq!(tracking(1.0), 1.0);
        assert_eq!(pick(0.21875), 28);
    }
}

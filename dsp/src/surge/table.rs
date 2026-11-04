//! A wavetable as Surge keeps one (Wavetable.cpp, `BuildWT` and `MipMapWT`): frames of their own
//! length, a power of two, each with mipmaps down to two samples, every level half the one above
//! made by Surge's 63-tap halfband (`hrfilter`), read round the frame:
//!
//! ```text
//! level[l][i] = sum over a of hrfilter[a] * level[l - 1][(2 i + a - 31) mod size_(l-1)]
//! ```
//!
//! Surge plays a table's samples as steps, so how many there are in a frame is part of its sound.
//! CalmSynth's wavetables hold every frame as 2048 samples (calmsynth_dsp::wavetable), raised from
//! a file's own length through its spectrum, which passes through the file's samples: so every
//! (2048 / n)th sample of a frame is the file's own, and a table of n-sample frames is had back
//! exactly; the table keeps that length from the file it was read from (`Wavetable::source_frame`). Where it was not read from one, the shortest one that holds every frame's harmonics is
//! taken, no shorter than [`LEAST_DETECTED`]. A table of fewer than three frames is given silent
//! ones up to three, as Surge's is, which its legacy morph reads past the end into.
//!
//! Surge's samples (wavetables flagged as one-shots, played through once) are not here.

use crate::fft::RealInverse;
use crate::wavetable::{FRAME, FRAME_BITS, Wavetable};

/// The halfband each mipmap is made by, Surge's.
const HRFILTER: [f32; 63] = [
    -9.637663112e-008,
    -2.216513622e-006,
    -1.200509132e-006,
    1.79627641e-005,
    1.773084477e-005,
    -5.898886593e-005,
    -8.980041457e-005,
    0.0001233910152,
    0.0002964516752,
    -0.0001573183545,
    -0.0007465034723,
    1.204636671e-018,
    0.001525280299,
    0.0006605535164,
    -0.002588451374,
    -0.002282966627,
    0.003618633142,
    0.005384810269,
    -0.003885820275,
    -0.01036664937,
    0.002154163085,
    0.0172905419,
    0.003383208299,
    -0.02569983155,
    -0.01536878385,
    0.03457865119,
    0.0387589559,
    -0.04251147807,
    -0.0895993337,
    0.04802387953,
    0.3125254214,
    0.4499996006,
    0.3125254214,
    0.04802387953,
    -0.0895993337,
    -0.04251147807,
    0.0387589559,
    0.03457865119,
    -0.01536878385,
    -0.02569983155,
    0.003383208299,
    0.0172905419,
    0.002154163085,
    -0.01036664937,
    -0.003885820275,
    0.005384810269,
    0.003618633142,
    -0.002282966627,
    -0.002588451374,
    0.0006605535164,
    0.001525280299,
    1.204636671e-018,
    -0.0007465034723,
    -0.0001573183545,
    0.0002964516752,
    0.0001233910152,
    -8.980041457e-005,
    -5.898886593e-005,
    1.773084477e-005,
    1.79627641e-005,
    -1.200509132e-006,
    -2.216513622e-006,
    -9.637663112e-008,
];

/// The most mipmap levels, Surge's.
pub const MOST_LEVELS: usize = 16;
/// The fewest frames a table is kept with, silent ones added: Surge's `min_F32_tables`.
const LEAST_KEPT: usize = 3;
/// The shortest frame a table's harmonics are taken to come from where its length is not said.
pub const LEAST_DETECTED: usize = 256;
/// The frame lengths a table may be read at.
pub const SIZES: [usize; 8] = [16, 32, 64, 128, 256, 512, 1024, 2048];

/// A table as Surge's wavetable oscillator reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct SurgeTable {
    /// Samples a frame at the top level, and one over it.
    pub size: usize,
    pub dt: f32,
    /// The frames the table has, not counting the silent ones added.
    pub frames: usize,
    kept: usize,
    levels: usize,
    /// Where each level begins in `data`.
    offsets: [usize; MOST_LEVELS],
    data: Vec<f32>,
}

impl SurgeTable {
    /// A table of `frames`, each the same power-of-two length, at least 2.
    pub fn from_frames(frames: &[Vec<f32>]) -> Self {
        assert!(!frames.is_empty());
        let size = frames[0].len();
        assert!(size.is_power_of_two() && size >= 2 && frames.iter().all(|f| f.len() == size));
        let kept = frames.len().max(LEAST_KEPT);
        let mut levels = 1;
        while (1 << levels) < size && levels < MOST_LEVELS {
            levels += 1;
        }
        let mut offsets = [0; MOST_LEVELS];
        let mut total = 0;
        for (l, offset) in offsets.iter_mut().enumerate().take(levels) {
            *offset = total;
            total += kept * (size >> l);
        }
        let mut data = vec![0.0f32; total];
        for (t, frame) in frames.iter().enumerate() {
            data[t * size..(t + 1) * size].copy_from_slice(frame);
        }
        for l in 1..levels {
            let (psize, lsize) = (size >> (l - 1), size >> l);
            for t in 0..frames.len() {
                for i in 0..lsize {
                    let mut sum = 0.0f32;
                    for (a, &h) in HRFILTER.iter().enumerate() {
                        let at = ((2 * i + a) as isize - 31).rem_euclid(psize as isize) as usize;
                        sum += h * data[offsets[l - 1] + t * psize + at];
                    }
                    data[offsets[l] + t * lsize + i] = sum;
                }
            }
        }
        Self { size, dt: 1.0 / size as f32, frames: frames.len(), kept, levels, offsets, data }
    }

    /// A CalmSynth wavetable read as frames of `size` samples, or where none is given, of the length
    /// of the file it was read from, or where it was read from none, of the shortest length that holds every frame's harmonics, no shorter than [`LEAST_DETECTED`].
    pub fn from_wavetable(table: &Wavetable, size: Option<usize>) -> Self {
        let size = size.or(table.source_frame()).unwrap_or_else(|| detected_size(table)).clamp(2, FRAME);
        let size = if size.is_power_of_two() { size } else { size.next_power_of_two().min(FRAME) };
        let inverse = RealInverse::new(FRAME_BITS);
        let (mut cycle, mut scratch) = (vec![0.0f32; FRAME], vec![0.0f32; FRAME]);
        let step = FRAME / size;
        let frames: Vec<Vec<f32>> = (0..table.frames())
            .map(|f| {
                inverse.run(table.spectrum(f), &mut cycle, &mut scratch);
                (0..size).map(|i| cycle[i * step]).collect()
            })
            .collect();
        Self::from_frames(&frames)
    }

    /// Frame `table`'s sample `i` at mipmap `level`. A frame past the last kept reads silence.
    #[inline(always)]
    pub fn at(&self, level: usize, table: usize, i: usize) -> f32 {
        if table >= self.kept {
            return 0.0;
        }
        let length = self.size >> level;
        self.data[self.offsets[level] + table * length + i]
    }

    /// How many mipmap levels it has.
    pub fn levels(&self) -> usize {
        self.levels
    }

    /// Bytes it holds.
    pub fn memory(&self) -> usize {
        self.data.len() * size_of::<f32>()
    }
}

/// The shortest frame length, a power of two no shorter than [`LEAST_DETECTED`], whose harmonics
/// hold every frame's: a frame of n samples has harmonics up to n / 2.
pub fn detected_size(table: &Wavetable) -> usize {
    let mut top = 0usize;
    let mut loudest = 0.0f32;
    for f in 0..table.frames() {
        for bin in table.spectrum(f) {
            loudest = loudest.max(bin.abs());
        }
    }
    let floor = loudest * 1e-6;
    for f in 0..table.frames() {
        let spectrum = table.spectrum(f);
        if let Some(highest) = (0..spectrum.len()).rev().find(|&b| spectrum[b].abs() > floor) {
            top = top.max(highest);
        }
    }
    (2 * top).next_power_of_two().clamp(LEAST_DETECTED, FRAME)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_of_short_frames_is_had_back_exactly() {
        // A 256-sample frame of noise-like values, raised to 2048 through its spectrum.
        let frame: Vec<f32> = (0..256).map(|i| ((i * 7919 % 256) as f32 / 128.0) - 1.0).collect();
        let mut raised = vec![0.0f32; FRAME];
        // Raise by zero-padding the DFT, done the slow way for the test.
        let n = 256usize;
        for (k, out) in raised.iter_mut().enumerate() {
            let t = k as f64 / FRAME as f64;
            let mut sum = 0.0f64;
            for h in 0..=n / 2 {
                let (mut re, mut im) = (0.0f64, 0.0f64);
                for (i, &x) in frame.iter().enumerate() {
                    let w = std::f64::consts::TAU * (h * i) as f64 / n as f64;
                    re += x as f64 * w.cos();
                    im -= x as f64 * w.sin();
                }
                let scale = if h == 0 || h == n / 2 { 1.0 } else { 2.0 } / n as f64;
                let w = std::f64::consts::TAU * h as f64 * t;
                sum += scale * (re * w.cos() - im * w.sin());
            }
            *out = sum as f32;
        }
        let table = Wavetable::from_frames(&[raised]);
        assert_eq!(detected_size(&table), 256);
        let surge = SurgeTable::from_wavetable(&table, None);
        for (i, &x) in frame.iter().enumerate() {
            assert!((surge.at(0, 0, i) - x).abs() < 1e-4, "{i}: {} against {x}", surge.at(0, 0, i));
        }
    }

    /// A .wt of 128-sample frames is read back at 128, each sample its own, the length kept from
    /// the file through a patch's saving.
    #[test]
    fn a_wt_file_is_read_back_at_its_own_length() {
        let (size, frames) = (128usize, 3usize);
        let samples: Vec<f32> =
            (0..size * frames).map(|i| (((i * 2654435761usize) >> 7) % 2001) as f32 / 1000.0 - 1.0).collect();
        let mut bytes = b"vawt".to_vec();
        bytes.extend_from_slice(&(size as u32).to_le_bytes());
        bytes.extend_from_slice(&(frames as u16).to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        for x in &samples {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
        let table = Wavetable::from_wt(&bytes).unwrap();
        let table = Wavetable::from_saved(&table.to_saved()).unwrap();
        assert_eq!(table.source_frame(), Some(128));
        let surge = SurgeTable::from_wavetable(&table, None);
        assert_eq!(surge.size, 128);
        for f in 0..frames {
            for i in 0..size {
                let (got, want) = (surge.at(0, f, i), samples[f * size + i]);
                assert!((got - want).abs() < 1e-4, "frame {f} sample {i}: {got} against {want}");
            }
        }
    }

    #[test]
    fn each_mipmap_halves_the_frame_and_keeps_what_is_low() {
        let size = 1024;
        let frame: Vec<f32> = (0..size).map(|i| (std::f32::consts::TAU * 3.0 * i as f32 / size as f32).sin()).collect();
        let table = SurgeTable::from_frames(&[frame]);
        assert_eq!(table.levels(), 10);
        // At level 3, 128 samples, the third harmonic is still a sine of three cycles.
        for i in 0..128 {
            let expected = (std::f32::consts::TAU * 3.0 * i as f32 / 128.0).sin();
            assert!((table.at(3, 0, i) - expected).abs() < 0.01, "{i}");
        }
        // The silent frames added read nothing.
        assert_eq!(table.at(0, 2, 5), 0.0);
    }
}

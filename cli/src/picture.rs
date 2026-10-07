//! Spectrograms as PNG files, for Claude to look at: time from left to right, frequency up the
//! picture, loudness as colour over 100 dB. The axis is logarithmic from 20 Hz to half the rate,
//! or linear from 0 to half the rate with `--linear`, where a harmonic series, FM sidebands,
//! and aliasing products are evenly spaced.
//!
//! Each row is drawn from the transform whose bins best fit its band: the smallest of 256 to
//! 8192 points whose bin is no wider than the row, so the bass is sharp in frequency and the
//! treble sharp in time, as a constant-Q picture is, where one 4096-point window smeared
//! anything under 85 ms. Powers are scaled so that a steady tone reads the same from every
//! size; noise then reads 3 dB higher for each halving of the size, rising with frequency on
//! the log axis, as in a constant-Q picture, since a wider band gathers more of it. Faint grey
//! lines mark 100 Hz, 1 kHz, and 10 kHz on the log axis, each kilohertz on the linear, brighter
//! at each five, and every second.

use std::path::Path;

use calmsynth_dsp::fft::{Complex, ComplexFft, Direction};

use crate::analysis::Sound;

const HEIGHT: usize = 480;
const MOST_WIDTH: usize = 1600;
/// The transform sizes a row may be drawn from, as powers of two.
const BITS: [u32; 6] = [8, 9, 10, 11, 12, 13];

/// How frequency runs up the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Axis {
    /// Logarithmic from 20 Hz to half the rate.
    Log,
    /// Linear from 0 to half the rate.
    Linear,
}

/// Each column's power at each row, in dB, and the time a column covers.
pub struct Grid {
    pub columns: Vec<Vec<f64>>,
    pub column_seconds: f64,
    pub rate: u32,
    pub axis: Axis,
}

/// The band a row covers, low and high in hertz.
fn band(axis: Axis, row: usize, rate: u32) -> (f64, f64) {
    let top = f64::from(rate) / 2.0;
    let edge = |r: usize| match axis {
        Axis::Log => 20.0 * (top / 20.0).powf(r as f64 / HEIGHT as f64),
        Axis::Linear => top * r as f64 / HEIGHT as f64,
    };
    (edge(row), edge(row + 1))
}

/// Where a frequency falls, as a row's fraction of the height.
fn place(axis: Axis, hertz: f64, rate: u32) -> f64 {
    let top = f64::from(rate) / 2.0;
    match axis {
        Axis::Log => (hertz / 20.0f64).ln() / (top / 20.0).ln(),
        Axis::Linear => hertz / top,
    }
}

/// The smallest transform whose bin is no wider than a band, or the largest where none is.
fn bits_for(bandwidth: f64, rate: u32) -> u32 {
    BITS.into_iter()
        .find(|bits| f64::from(rate) / f64::from(1u32 << bits) <= bandwidth)
        .unwrap_or(BITS[BITS.len() - 1])
}

/// One transform size: its window, its transform, and a buffer.
struct Transform {
    bits: u32,
    window: Vec<f32>,
    /// What a bin's power is divided by, so that a steady tone of amplitude 1 reads as 1
    /// whatever the size: the window's sum squared, over four.
    scale: f64,
    fft: ComplexFft,
    buffer: Vec<Complex>,
    power: Vec<f64>,
}

impl Transform {
    fn new(bits: u32) -> Self {
        let size = 1usize << bits;
        let window: Vec<f32> = (0..size)
            .map(|n| {
                let x = std::f64::consts::PI * n as f64 / size as f64;
                (x.sin() * x.sin()) as f32
            })
            .collect();
        let sum: f64 = window.iter().map(|&w| f64::from(w)).sum();
        Transform {
            bits,
            window,
            scale: sum * sum / 4.0,
            fft: ComplexFft::new(bits, Direction::Forward),
            buffer: vec![Complex::ZERO; size],
            power: vec![0.0; size / 2 + 1],
        }
    }

    /// The power at each bin of the window centred on a sample.
    fn run(&mut self, mid: &[f32], centre: isize) {
        let size = 1usize << self.bits;
        for (n, slot) in self.buffer.iter_mut().enumerate() {
            let at = centre - size as isize / 2 + n as isize;
            let x = if at >= 0 { mid.get(at as usize).copied().unwrap_or(0.0) } else { 0.0 };
            let x = if x.is_finite() { x } else { 0.0 };
            *slot = Complex::new(x * self.window[n], 0.0);
        }
        self.fft.run(&mut self.buffer);
        for (k, p) in self.power.iter_mut().enumerate() {
            let c = self.buffer[k];
            *p = (f64::from(c.re).powi(2) + f64::from(c.im).powi(2)) / self.scale;
        }
    }
}

pub fn grid(sound: &Sound, columns: Option<usize>, axis: Axis) -> Grid {
    let mid = sound.mid();
    let count = columns.unwrap_or_else(|| (mid.len() / 256).clamp(1, MOST_WIDTH));
    let hop = mid.len() as f64 / count as f64;
    // Each row's band and the transform it is drawn from.
    let rows: Vec<((f64, f64), u32)> = (0..HEIGHT)
        .map(|row| {
            let (low, high) = band(axis, row, sound.rate);
            ((low, high), bits_for(high - low, sound.rate))
        })
        .collect();
    let mut transforms: Vec<Transform> = BITS
        .into_iter()
        .filter(|bits| rows.iter().any(|(_, b)| b == bits))
        .map(Transform::new)
        .collect();
    let mut out = Vec::with_capacity(count);
    for column in 0..count {
        let centre = ((column as f64 + 0.5) * hop) as isize;
        for transform in &mut transforms {
            transform.run(&mid, centre);
        }
        let heard = rows
            .iter()
            .map(|((low, high), bits)| {
                let transform = transforms.iter().find(|t| t.bits == *bits).expect("made above");
                let bin_hz = f64::from(sound.rate) / f64::from(1u32 << bits);
                let most_bin = transform.power.len() - 1;
                // The loudest bin between the row's edges, or the nearest where the rows are
                // closer than the bins.
                let a = ((low / bin_hz).round() as usize).min(most_bin);
                let b = ((high / bin_hz).round() as usize).clamp(a, most_bin);
                let most = transform.power[a..=b].iter().copied().fold(0.0, f64::max);
                10.0 * most.max(1e-30).log10()
            })
            .collect();
        out.push(heard);
    }
    Grid {
        columns: out,
        column_seconds: hop / f64::from(sound.rate),
        rate: sound.rate,
        axis,
    }
}

/// From black through purple, red, and orange to pale yellow, as x goes from 0 to 1.
fn heat(x: f64) -> [u8; 3] {
    const STOPS: [[f64; 3]; 6] = [
        [0.0, 0.0, 0.0],
        [40.0, 10.0, 90.0],
        [140.0, 20.0, 110.0],
        [220.0, 60.0, 40.0],
        [250.0, 160.0, 20.0],
        [255.0, 250.0, 190.0],
    ];
    let x = x.clamp(0.0, 1.0) * (STOPS.len() - 1) as f64;
    let i = (x.floor() as usize).min(STOPS.len() - 2);
    let f = x - i as f64;
    let c = |k: usize| (STOPS[i][k] + (STOPS[i + 1][k] - STOPS[i][k]) * f) as u8;
    [c(0), c(1), c(2)]
}

/// Blue where x is below 0, red above, white at nothing, for x from -1 to 1.
fn diverging(x: f64) -> [u8; 3] {
    let x = x.clamp(-1.0, 1.0);
    let fade = (255.0 * (1.0 - x.abs())) as u8;
    if x >= 0.0 { [255, fade, fade] } else { [fade, fade, 255] }
}

/// Brings a pixel halfway to grey.
fn grey(p: &mut [u8]) {
    p.iter_mut().for_each(|c| *c = ((u16::from(*c) + 128) / 2) as u8);
}

fn grid_lines(grid: &Grid, pixels: &mut [u8], width: usize) {
    let top = f64::from(grid.rate) / 2.0;
    let marks: Vec<(f64, bool)> = match grid.axis {
        Axis::Log => vec![(100.0, false), (1000.0, false), (10_000.0, false)],
        Axis::Linear => (1..)
            .map(|k| (1000.0 * f64::from(k), k % 5 == 0))
            .take_while(|(hertz, _)| *hertz < top)
            .collect(),
    };
    for (hertz, bright) in marks {
        if hertz >= top {
            continue;
        }
        let row = ((place(grid.axis, hertz, grid.rate) * HEIGHT as f64) as usize).min(HEIGHT - 1);
        let y = HEIGHT - 1 - row;
        for x in 0..width {
            let p = &mut pixels[(y * width + x) * 3..][..3];
            grey(p);
            if bright {
                grey(p);
            }
        }
    }
    let per_second = (1.0 / grid.column_seconds).max(1.0);
    let mut second = 1.0;
    while (second * per_second) < width as f64 {
        let x = (second * per_second) as usize;
        for y in 0..HEIGHT {
            grey(&mut pixels[(y * width + x) * 3..][..3]);
        }
        second += 1.0;
    }
}

fn write(path: &Path, width: usize, pixels: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path)
        .map_err(|error| format!("could not write {}: {error}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width as u32, HEIGHT as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(pixels))
        .map_err(|error| format!("could not write {}: {error}", path.display()))
}

fn paint(grid: &Grid, colour: impl Fn(usize, usize) -> [u8; 3]) -> (usize, Vec<u8>) {
    let width = grid.columns.len();
    let mut pixels = vec![0u8; width * HEIGHT * 3];
    for x in 0..width {
        for row in 0..HEIGHT {
            let y = HEIGHT - 1 - row;
            pixels[(y * width + x) * 3..][..3].copy_from_slice(&colour(x, row));
        }
    }
    grid_lines(grid, &mut pixels, width);
    (width, pixels)
}

pub fn spectrogram(sound: &Sound, path: &Path, axis: Axis) -> Result<(), String> {
    let grid = grid(sound, None, axis);
    let loudest = grid
        .columns
        .iter()
        .flatten()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let (width, pixels) = paint(&grid, |x, row| heat((grid.columns[x][row] - loudest + 100.0) / 100.0));
    write(path, width, &pixels)
}

/// Where one sound is louder than another, cell by cell, over the same columns: red where the
/// first is louder, blue where the second is, full at 24 dB; cells where both are more than
/// 80 dB below the loudest are grey.
pub fn difference(first: &Sound, second: &Sound, path: &Path, axis: Axis) -> Result<(), String> {
    let columns = (first.left.len().max(second.left.len()) / 256).clamp(1, MOST_WIDTH);
    let (a, b) = (grid(first, Some(columns), axis), grid(second, Some(columns), axis));
    let loudest = a
        .columns
        .iter()
        .chain(&b.columns)
        .flatten()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let (width, pixels) = paint(&a, |x, row| {
        let (p, q) = (a.columns[x][row], b.columns[x][row]);
        if p.max(q) < loudest - 80.0 {
            [96, 96, 96]
        } else {
            diverging((p.max(loudest - 100.0) - q.max(loudest - 100.0)) / 24.0)
        }
    });
    write(path, width, &pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// A second of two sines, at `low` and `high` hertz, each of amplitude 0.25.
    fn two_tones(low: f64, high: f64) -> Sound {
        let samples: Vec<f32> = (0..RATE as usize)
            .map(|i| {
                let t = i as f64 / f64::from(RATE);
                (0.25 * (std::f64::consts::TAU * low * t).sin() + 0.25 * (std::f64::consts::TAU * high * t).sin()) as f32
            })
            .collect();
        Sound {
            rate: RATE,
            left: samples.clone(),
            right: samples,
        }
    }

    /// The loudest row of the middle column, and its level.
    fn loudest_row(grid: &Grid) -> (usize, f64) {
        let column = &grid.columns[grid.columns.len() / 2];
        column
            .iter()
            .copied()
            .enumerate()
            .fold((0, f64::NEG_INFINITY), |best, (row, level)| if level > best.1 { (row, level) } else { best })
    }

    #[test]
    fn a_row_takes_the_smallest_transform_whose_bin_fits_it() {
        assert_eq!(bits_for(150.0, RATE), 9, "94 Hz bins fit a 150 Hz row");
        assert_eq!(bits_for(12.0, RATE), 12, "11.7 Hz bins fit a 12 Hz row");
        assert_eq!(bits_for(1.0, RATE), 13, "none fits a 1 Hz row; the largest is taken");
        // On the log axis the bass rows take the largest transform and the treble the smallest.
        let (low, high) = band(Axis::Log, 0, RATE);
        assert_eq!(bits_for(high - low, RATE), 13);
        let (low, high) = band(Axis::Log, HEIGHT - 1, RATE);
        assert_eq!(bits_for(high - low, RATE), 8, "the top row is 350 Hz wide");
    }

    #[test]
    fn a_tone_reads_the_same_level_from_either_transform_on_either_axis() {
        for axis in [Axis::Log, Axis::Linear] {
            let grid = grid(&two_tones(1000.0, 10_000.0), Some(8), axis);
            let column = &grid.columns[4];
            let level_at = |hertz: f64| {
                (0..HEIGHT)
                    .filter(|&row| {
                        let (low, high) = band(axis, row, RATE);
                        (low..high).contains(&hertz)
                    })
                    .map(|row| column[row])
                    .fold(f64::NEG_INFINITY, f64::max)
            };
            let (a, b) = (level_at(1000.0), level_at(10_000.0));
            // Amplitude 0.25 is -12 dB; a tone's lobe peaks within 1.5 dB of it, scalloped.
            assert!((a + 12.0).abs() < 1.5, "{axis:?}: 1 kHz reads {a} dB");
            assert!((a - b).abs() < 1.5, "{axis:?}: 1 kHz reads {a} dB and 10 kHz {b} dB");
            let (row, _) = loudest_row(&grid);
            let (low, high) = band(axis, row, RATE);
            assert!(low <= 10_000.0 && 10_000.0 <= high || low <= 1000.0 && 1000.0 <= high, "{axis:?}: loudest row {low} to {high} Hz");
        }
    }

    #[test]
    fn the_linear_axis_spaces_rows_evenly_and_the_log_axis_by_ratio() {
        let (a, b) = (band(Axis::Linear, 10, RATE), band(Axis::Linear, 400, RATE));
        assert!(((a.1 - a.0) - (b.1 - b.0)).abs() < 1e-9);
        assert!((a.1 - a.0 - 50.0).abs() < 1e-9, "24 kHz over 480 rows");
        let (c, d) = (band(Axis::Log, 10, RATE), band(Axis::Log, 400, RATE));
        assert!(((c.1 / c.0) - (d.1 / d.0)).abs() < 1e-9);
        assert!((band(Axis::Log, 0, RATE).0 - 20.0).abs() < 1e-9);
        assert!((band(Axis::Log, HEIGHT - 1, RATE).1 - 24_000.0).abs() < 1e-6);
    }
}

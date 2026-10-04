//! Spectrograms as PNG files, for Claude to look at: time from left to right, frequency on a
//! logarithmic scale from 20 Hz at the bottom to half the rate at the top, loudness as colour
//! over 100 dB. Faint grey lines mark 100 Hz, 1 kHz, and 10 kHz, and every second.

use std::path::Path;

use calmsynth_dsp::fft::{Complex, ComplexFft, Direction};

use crate::analysis::Sound;

const HEIGHT: usize = 480;
const MOST_WIDTH: usize = 1600;
const BITS: u32 = 12;

/// Each column's power at each row, in dB, and the time a column covers.
pub struct Grid {
    pub columns: Vec<Vec<f64>>,
    pub column_seconds: f64,
    pub rate: u32,
}

fn row_hertz(row: usize, rate: u32) -> f64 {
    let top = f64::from(rate) / 2.0;
    20.0 * (top / 20.0).powf(row as f64 / (HEIGHT - 1) as f64)
}

pub fn grid(sound: &Sound, columns: Option<usize>) -> Grid {
    let mid = sound.mid();
    let size = 1usize << BITS;
    let fft = ComplexFft::new(BITS, Direction::Forward);
    let window: Vec<f32> = (0..size)
        .map(|n| {
            let x = std::f64::consts::PI * n as f64 / size as f64;
            (x.sin() * x.sin()) as f32
        })
        .collect();
    let count = columns.unwrap_or_else(|| (mid.len() / 256).clamp(1, MOST_WIDTH));
    let hop = mid.len() as f64 / count as f64;
    let bin_hz = f64::from(sound.rate) / size as f64;
    let mut buffer = vec![Complex::ZERO; size];
    let mut out = Vec::with_capacity(count);
    for column in 0..count {
        let centre = ((column as f64 + 0.5) * hop) as isize;
        for (n, slot) in buffer.iter_mut().enumerate() {
            let at = centre - size as isize / 2 + n as isize;
            let x = if at >= 0 {
                mid.get(at as usize).copied().unwrap_or(0.0)
            } else {
                0.0
            };
            let x = if x.is_finite() { x } else { 0.0 };
            *slot = Complex::new(x * window[n], 0.0);
        }
        fft.run(&mut buffer);
        let power: Vec<f64> = buffer[..=size / 2]
            .iter()
            .map(|c| f64::from(c.re).powi(2) + f64::from(c.im).powi(2))
            .collect();
        // Each row takes the loudest bin between it and the next, or the nearest where the
        // rows are closer than the bins.
        let rows = (0..HEIGHT)
            .map(|row| {
                let low = row_hertz(row, sound.rate) / bin_hz;
                let high = row_hertz(row + 1, sound.rate) / bin_hz;
                let (a, b) = (
                    low.round() as usize,
                    (high.round() as usize).max(low.round() as usize),
                );
                let most = power[a.min(size / 2)..=b.min(size / 2)]
                    .iter()
                    .copied()
                    .fold(0.0, f64::max);
                10.0 * most.max(1e-30).log10()
            })
            .collect();
        out.push(rows);
    }
    Grid {
        columns: out,
        column_seconds: hop / f64::from(sound.rate),
        rate: sound.rate,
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
    if x >= 0.0 {
        [255, fade, fade]
    } else {
        [fade, fade, 255]
    }
}

fn grid_lines(grid: &Grid, pixels: &mut [u8], width: usize) {
    for hertz in [100.0, 1000.0, 10_000.0] {
        let top = f64::from(grid.rate) / 2.0;
        if hertz >= top {
            continue;
        }
        let row = ((hertz / 20.0f64).ln() / (top / 20.0).ln() * (HEIGHT - 1) as f64) as usize;
        let y = HEIGHT - 1 - row;
        for x in 0..width {
            let p = &mut pixels[(y * width + x) * 3..][..3];
            p.iter_mut()
                .for_each(|c| *c = ((u16::from(*c) + 128) / 2) as u8);
        }
    }
    let per_second = (1.0 / grid.column_seconds).max(1.0);
    let mut second = 1.0;
    while (second * per_second) < width as f64 {
        let x = (second * per_second) as usize;
        for y in 0..HEIGHT {
            let p = &mut pixels[(y * width + x) * 3..][..3];
            p.iter_mut()
                .for_each(|c| *c = ((u16::from(*c) + 128) / 2) as u8);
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

pub fn spectrogram(sound: &Sound, path: &Path) -> Result<(), String> {
    let grid = grid(sound, None);
    let loudest = grid
        .columns
        .iter()
        .flatten()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let (width, pixels) = paint(&grid, |x, row| {
        heat((grid.columns[x][row] - loudest + 100.0) / 100.0)
    });
    write(path, width, &pixels)
}

/// Where one sound is louder than another, cell by cell, over the same columns: red where the
/// first is louder, blue where the second is, full at 24 dB; cells where both are more than
/// 80 dB below the loudest are grey.
pub fn difference(first: &Sound, second: &Sound, path: &Path) -> Result<(), String> {
    let columns = (first.left.len().max(second.left.len()) / 256).clamp(1, MOST_WIDTH);
    let (a, b) = (grid(first, Some(columns)), grid(second, Some(columns)));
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

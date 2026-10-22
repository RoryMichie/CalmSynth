//! Spectrograms as PNG files, for Claude to look at: time from left to right, frequency up the
//! picture, loudness as colour over 100 dB. The axis is logarithmic from 20 Hz to half the rate,
//! or linear from 0 to half the rate with `--linear`, where a harmonic series, FM sidebands,
//! and aliasing products are evenly spaced. A sound with a side, its channels differing, has
//! the side drawn under the mid on the same scale, below a white line, so a width, a stereo
//! delay, or a chorus shows; a mono sound is the mid alone. A pair is two sounds so drawn
//! beside each other on one scale, the target on the left, as `compare` draws them.
//!
//! Each row is drawn from the smallest transform of 256 to 8192 points whose bins are no wider
//! than the resolution allows: on `--resolution balanced`, the default, an eighth of the row's
//! frequency, about two semitones; on `time`, half of it, so that even the bass is sharp to 25
//! to 50 ms; on `frequency`, the row's own width, a quarter-tone on the log axis, which
//! separates the harmonics of a low note but smears anything under 85 ms below 1.5 kHz, as one
//! long window does. No row is drawn finer than its own width. So the bass is sharper in
//! frequency and the treble in time, as in a constant-Q picture. Powers are scaled so that a
//! steady tone reads the same from every size; noise then reads 3 dB higher for each halving
//! of the size, rising with frequency on the log axis, a wider band gathering more of it.
//!
//! A picture is at least 960 columns wide, the hop shortened for a short sound, so that half a
//! second is not a strip, and at most 1600. Faint grey lines mark 50, 100, 200, 500 Hz and so
//! on up the log axis, brighter at 100 Hz, 1 kHz, and 10 kHz; each kilohertz on the linear,
//! brighter at each five; and time at 1, 2, or 5 of a power of ten seconds, the finest that
//! leaves at most 12 lines, brighter at every fifth.

use std::path::Path;

use calmsynth_dsp::fft::{Complex, ComplexFft, Direction};

use crate::analysis::Sound;

const HEIGHT: usize = 480;
const LEAST_WIDTH: usize = 960;
const MOST_WIDTH: usize = 1600;
/// Each half of a pair, in columns: the two and the line between within the 1568 pixels a
/// picture is read at before it is shrunk.
const PAIR_HALF: usize = 780;
/// The white line between the mid and the side, or the halves of a pair, in pixels.
const PARTING: usize = 3;
/// The transform sizes a row may be drawn from, as powers of two.
const BITS: [u32; 6] = [8, 9, 10, 11, 12, 13];
/// How far under the mid's peak the side's must be to be left out, as a ratio of amplitudes:
/// 60 dB.
const SIDE_UNHEARD: f32 = 1e-3;

/// How frequency runs up the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Axis {
    /// Logarithmic from 20 Hz to half the rate.
    Log,
    /// Linear from 0 to half the rate.
    Linear,
}

/// Whether the picture is sharp in time or in frequency, where it cannot be both.
#[derive(Clone, Copy, Debug, Default, PartialEq, clap::ValueEnum)]
pub enum Resolution {
    /// Bins up to half a row's frequency: onsets, kicks, and sweeps sharp to a few ms in the
    /// treble and 25 to 50 ms in the bass, harmonics blurred together.
    Time,
    /// Bins up to an eighth of a row's frequency, about two semitones.
    #[default]
    Balanced,
    /// Bins no wider than the row: a low note's harmonics apart, anything faster than 85 ms
    /// below 1.5 kHz smeared.
    Frequency,
}

impl Resolution {
    /// The widest a row's bins may be, as a share of its frequency.
    fn share(self) -> f64 {
        match self {
            Resolution::Time => 0.5,
            Resolution::Balanced => 0.125,
            Resolution::Frequency => 0.0,
        }
    }
}

/// How a picture is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub axis: Axis,
    pub resolution: Resolution,
}

/// The view the command line's --linear and --resolution ask for.
pub fn view(linear: bool, resolution: Resolution) -> View {
    View { axis: if linear { Axis::Linear } else { Axis::Log }, resolution }
}

/// Each column's power at each row, in dB, and the time a column covers.
pub struct Grid {
    pub columns: Vec<Vec<f64>>,
    pub column_seconds: f64,
    pub rate: u32,
    pub axis: Axis,
}

impl Grid {
    fn loudest(&self) -> f64 {
        self.columns.iter().flatten().copied().fold(f64::NEG_INFINITY, f64::max)
    }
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

/// The smallest transform whose bin is no wider than a width, or the largest where none is.
fn bits_for(widest: f64, rate: u32) -> u32 {
    BITS.into_iter().find(|bits| f64::from(rate) / f64::from(1u32 << bits) <= widest).unwrap_or(BITS[BITS.len() - 1])
}

/// The transform a row is drawn from: bins as wide as the resolution allows at the row's
/// middle, and never finer than the row.
fn row_bits(view: View, row: usize, rate: u32) -> u32 {
    let (low, high) = band(view.axis, row, rate);
    let middle = 0.5 * (low + high);
    bits_for((high - low).max(middle * view.resolution.share()), rate)
}

/// How many columns a sound of so many samples is drawn in.
fn columns_for(samples: usize) -> usize {
    (samples / 256).clamp(LEAST_WIDTH, MOST_WIDTH).min(samples.max(1))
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
    fn run(&mut self, signal: &[f32], centre: isize) {
        let size = 1usize << self.bits;
        for (n, slot) in self.buffer.iter_mut().enumerate() {
            let at = centre - size as isize / 2 + n as isize;
            let x = if at >= 0 { signal.get(at as usize).copied().unwrap_or(0.0) } else { 0.0 };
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

/// The mid's grid, in so many columns or as many as its length gives.
pub fn grid(sound: &Sound, columns: Option<usize>, view: View) -> Grid {
    let mid = sound.mid();
    let count = columns.unwrap_or_else(|| columns_for(mid.len()));
    grid_of(&mid, sound.rate, count, view)
}

/// The side, half the channels' difference.
fn side(sound: &Sound) -> Vec<f32> {
    sound.left.iter().zip(&sound.right).map(|(l, r)| 0.5 * (l - r)).collect()
}

/// The side, where it is not 60 dB or more under the mid.
fn side_of(sound: &Sound) -> Option<Vec<f32>> {
    let side = side(sound);
    let peak = |s: &[f32]| s.iter().copied().filter(|x| x.is_finite()).fold(0.0f32, |a, x| a.max(x.abs()));
    let (mid, edge) = (peak(&sound.mid()), peak(&side));
    (edge > 0.0 && edge >= mid * SIDE_UNHEARD).then_some(side)
}

fn grid_of(signal: &[f32], rate: u32, count: usize, view: View) -> Grid {
    let count = count.max(1);
    let hop = signal.len() as f64 / count as f64;
    // Each row's band and the transform it is drawn from.
    let rows: Vec<((f64, f64), u32)> =
        (0..HEIGHT).map(|row| (band(view.axis, row, rate), row_bits(view, row, rate))).collect();
    let mut transforms: Vec<Transform> =
        BITS.into_iter().filter(|bits| rows.iter().any(|(_, b)| b == bits)).map(Transform::new).collect();
    let mut out = Vec::with_capacity(count);
    for column in 0..count {
        let centre = ((column as f64 + 0.5) * hop) as isize;
        for transform in &mut transforms {
            transform.run(signal, centre);
        }
        let heard = rows
            .iter()
            .map(|((low, high), bits)| {
                let transform = transforms.iter().find(|t| t.bits == *bits).expect("made above");
                let bin_hz = f64::from(rate) / f64::from(1u32 << bits);
                let most_bin = transform.power.len() - 1;
                let a = ((low / bin_hz).round() as usize).min(most_bin);
                let b = ((high / bin_hz).round() as usize).clamp(a, most_bin);
                if b > a {
                    // The loudest bin between the row's edges.
                    let most = transform.power[a..=b].iter().copied().fold(0.0, f64::max);
                    10.0 * most.max(1e-30).log10()
                } else {
                    // A row narrower than a bin: the parabola in dB through the three bins
                    // about its middle, read at the middle, so that rows sharing a bin rise and
                    // fall smoothly instead of in steps, and a tone between bins reads its
                    // level, as a Hann window's peak in dB is near a parabola.
                    let at = 0.5 * (low + high) / bin_hz;
                    let k = (at.round() as usize).clamp(1, most_bin - 1);
                    let db = |i: usize| 10.0 * transform.power[i].max(1e-30).log10();
                    let (l, c, r) = (db(k - 1), db(k), db(k + 1));
                    let x = (at - k as f64).clamp(-0.5, 0.5);
                    c + 0.5 * x * (r - l) + 0.5 * x * x * (r - 2.0 * c + l)
                }
            })
            .collect();
        out.push(heard);
    }
    Grid { columns: out, column_seconds: hop / f64::from(rate), rate, axis: view.axis }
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

/// Brings a pixel a share of the way to grey: faint lines a quarter, bright ones half.
fn grey(p: &mut [u8], share: f64) {
    p.iter_mut().for_each(|c| *c = (f64::from(*c) + (128.0 - f64::from(*c)) * share) as u8);
}

const FAINT: f64 = 0.25;
const BRIGHT: f64 = 0.5;

/// The frequencies marked up the picture, each with its line's share.
fn frequency_marks(axis: Axis, rate: u32) -> Vec<(f64, f64)> {
    let top = f64::from(rate) / 2.0;
    let marks: Vec<(f64, f64)> = match axis {
        Axis::Log => [10.0, 100.0, 1000.0, 10_000.0]
            .into_iter()
            .flat_map(|decade| [(decade, BRIGHT), (2.0 * decade, FAINT), (5.0 * decade, FAINT)])
            .filter(|&(hertz, _)| hertz > 20.0)
            .collect(),
        Axis::Linear => (1..)
            .map(|k| (1000.0 * f64::from(k), if k % 5 == 0 { BRIGHT } else { FAINT }))
            .take_while(|(hertz, _)| *hertz < top)
            .collect(),
    };
    marks.into_iter().filter(|&(hertz, _)| hertz < top).collect()
}

/// The time between lines for a sound of so many seconds: 1, 2, or 5 of a power of ten, the
/// finest that leaves at most 12 lines.
fn time_step(seconds: f64) -> f64 {
    let mut power = 1e-3;
    loop {
        for step in [power, 2.0 * power, 5.0 * power] {
            if seconds / step <= 12.0 {
                return step;
            }
        }
        power *= 10.0;
    }
}

/// One picture of a grid, top row first, its lines drawn in.
fn panel(grid: &Grid, colour: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
    let width = grid.columns.len();
    let mut pixels = vec![0u8; width * HEIGHT * 3];
    for x in 0..width {
        for row in 0..HEIGHT {
            let y = HEIGHT - 1 - row;
            pixels[(y * width + x) * 3..][..3].copy_from_slice(&colour(x, row));
        }
    }
    for (hertz, share) in frequency_marks(grid.axis, grid.rate) {
        let row = ((place(grid.axis, hertz, grid.rate) * HEIGHT as f64) as usize).min(HEIGHT - 1);
        let y = HEIGHT - 1 - row;
        for x in 0..width {
            grey(&mut pixels[(y * width + x) * 3..][..3], share);
        }
    }
    let seconds = grid.column_seconds * width as f64;
    let step = time_step(seconds);
    for k in 1.. {
        let at = step * f64::from(k);
        if at >= seconds {
            break;
        }
        // Column c is centred at (c + 1/2) hops.
        let x = ((at / grid.column_seconds - 0.5).round().max(0.0) as usize).min(width - 1);
        let share = if k % 5 == 0 { BRIGHT } else { FAINT };
        for y in 0..HEIGHT {
            grey(&mut pixels[(y * width + x) * 3..][..3], share);
        }
    }
    pixels
}

/// A picture of one panel, or two with a white line between.
struct Picture {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

fn stack(width: usize, panels: Vec<Vec<u8>>) -> Picture {
    let mut pixels = Vec::new();
    for (n, panel) in panels.iter().enumerate() {
        if n > 0 {
            pixels.extend(std::iter::repeat_n(255u8, width * PARTING * 3));
        }
        pixels.extend_from_slice(panel);
    }
    let height = panels.len() * HEIGHT + panels.len().saturating_sub(1) * PARTING;
    Picture { width, height, pixels }
}

fn write(path: &Path, picture: &Picture) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|error| format!("could not write {}: {error}", path.display()))?;
    let mut encoder =
        png::Encoder::new(std::io::BufWriter::new(file), picture.width as u32, picture.height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&picture.pixels))
        .map_err(|error| format!("could not write {}: {error}", path.display()))
}

fn draw_spectrogram(sound: &Sound, view: View) -> Picture {
    let mid = grid(sound, None, view);
    let count = mid.columns.len();
    let side = side_of(sound).map(|side| grid_of(&side, sound.rate, count, view));
    let loudest = side.iter().map(Grid::loudest).fold(mid.loudest(), f64::max);
    let shade = |grid: &Grid| panel(grid, |x, row| heat((grid.columns[x][row] - loudest + 100.0) / 100.0));
    stack(count, std::iter::once(&mid).chain(&side).map(shade).collect())
}

pub fn spectrogram(sound: &Sound, path: &Path, view: View) -> Result<(), String> {
    write(path, &draw_spectrogram(sound, view))
}

/// Two panels of one height beside each other, a white line between.
fn beside(width: usize, left: &[u8], right: &[u8]) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((2 * width + PARTING) * HEIGHT * 3);
    for y in 0..HEIGHT {
        pixels.extend_from_slice(&left[y * width * 3..][..width * 3]);
        pixels.extend(std::iter::repeat_n(255u8, PARTING * 3));
        pixels.extend_from_slice(&right[y * width * 3..][..width * 3]);
    }
    pixels
}

/// Two sounds beside each other on one colour scale, the first on the left: each one's mid,
/// and under it its side where either sound has one, the same rows across, so a partial, a
/// sweep, or a width that differs shows as a difference between the halves. The shorter is
/// drawn with silence after it, so a column is the same moment in each.
fn draw_pair(first: &Sound, second: &Sound, view: View) -> Picture {
    let length = first.left.len().max(second.left.len()).max(1);
    let count = PAIR_HALF.min(length);
    let grids = |signal: fn(&Sound) -> Vec<f32>| {
        [first, second].map(|sound| {
            let mut signal = signal(sound);
            signal.resize(length, 0.0);
            grid_of(&signal, sound.rate, count, view)
        })
    };
    let mut rows = vec![grids(Sound::mid)];
    if side_of(first).is_some() || side_of(second).is_some() {
        rows.push(grids(side));
    }
    let loudest = rows.iter().flatten().map(Grid::loudest).fold(f64::NEG_INFINITY, f64::max);
    let shade = |grid: &Grid| panel(grid, |x, row| heat((grid.columns[x][row] - loudest + 100.0) / 100.0));
    stack(2 * count + PARTING, rows.iter().map(|[a, b]| beside(count, &shade(a), &shade(b))).collect())
}

pub fn pair(first: &Sound, second: &Sound, path: &Path, view: View) -> Result<(), String> {
    write(path, &draw_pair(first, second, view))
}

/// Where one sound is louder than another, cell by cell, over the same columns: red where the
/// first is louder, blue where the second is, full at 24 dB; cells where both are more than
/// 80 dB below the loudest are grey. The sides are compared under the mids where either sound
/// has one.
fn draw_difference(first: &Sound, second: &Sound, view: View) -> Picture {
    let count = columns_for(first.left.len().max(second.left.len()));
    let mut pairs = vec![(grid(first, Some(count), view), grid(second, Some(count), view))];
    let (p, q) = (side_of(first), side_of(second));
    if p.is_some() || q.is_some() {
        let silent = |sound: &Sound| vec![0.0f32; sound.left.len()];
        let p = p.unwrap_or_else(|| silent(first));
        let q = q.unwrap_or_else(|| silent(second));
        pairs.push((grid_of(&p, first.rate, count, view), grid_of(&q, second.rate, count, view)));
    }
    let loudest = pairs.iter().map(|(a, b)| a.loudest().max(b.loudest())).fold(f64::NEG_INFINITY, f64::max);
    let panels = pairs
        .iter()
        .map(|(a, b)| {
            panel(a, |x, row| {
                let (p, q) = (a.columns[x][row], b.columns[x][row]);
                if p.max(q) < loudest - 80.0 {
                    [96, 96, 96]
                } else {
                    diverging((p.max(loudest - 100.0) - q.max(loudest - 100.0)) / 24.0)
                }
            })
        })
        .collect();
    stack(count, panels)
}

pub fn difference(first: &Sound, second: &Sound, path: &Path, view: View) -> Result<(), String> {
    write(path, &draw_difference(first, second, view))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn view(axis: Axis, resolution: Resolution) -> View {
        View { axis, resolution }
    }

    /// So many seconds of two sines, at `low` and `high` hertz, each of amplitude 0.25.
    fn two_tones(low: f64, high: f64, seconds: f64) -> Sound {
        let samples: Vec<f32> = (0..(seconds * f64::from(RATE)) as usize)
            .map(|i| {
                let t = i as f64 / f64::from(RATE);
                (0.25 * (std::f64::consts::TAU * low * t).sin() + 0.25 * (std::f64::consts::TAU * high * t).sin())
                    as f32
            })
            .collect();
        Sound { rate: RATE, left: samples.clone(), right: samples }
    }

    /// The row a frequency falls in.
    fn row_of(axis: Axis, hertz: f64) -> usize {
        (0..HEIGHT)
            .find(|&row| {
                let (low, high) = band(axis, row, RATE);
                (low..high).contains(&hertz)
            })
            .expect("within the picture")
    }

    #[test]
    fn a_row_takes_the_smallest_transform_whose_bin_fits_it() {
        assert_eq!(bits_for(150.0, RATE), 9, "94 Hz bins fit 150 Hz");
        assert_eq!(bits_for(12.0, RATE), 12, "11.7 Hz bins fit 12 Hz");
        assert_eq!(bits_for(1.0, RATE), 13, "none fits 1 Hz; the largest is taken");
        // By the row alone, the bass rows of the log axis take the largest and the top the
        // smallest.
        let frequency = view(Axis::Log, Resolution::Frequency);
        assert_eq!(row_bits(frequency, 0, RATE), 13);
        assert_eq!(row_bits(frequency, HEIGHT - 1, RATE), 8, "the top row is 350 Hz wide");
        assert_eq!(row_bits(frequency, row_of(Axis::Log, 1000.0), RATE), 12, "a quarter-tone at 1 kHz is 15 Hz");
    }

    #[test]
    fn the_resolution_widens_the_bins_by_the_row_frequency() {
        let at = |resolution, hertz| row_bits(view(Axis::Log, resolution), row_of(Axis::Log, hertz), RATE);
        assert_eq!(at(Resolution::Balanced, 1000.0), 9, "125 Hz allowed, 94 Hz bins: 11 ms");
        assert_eq!(at(Resolution::Balanced, 50.0), 13, "6 Hz allowed: the bass stays long");
        assert_eq!(at(Resolution::Time, 50.0), 11, "25 Hz allowed, 23 Hz bins: 43 ms");
        assert_eq!(at(Resolution::Time, 1000.0), 8, "500 Hz allowed, the smallest");
        // The linear axis's rows are 50 Hz wide; balanced keeps that low down and shortens the
        // treble.
        let linear = |hertz| row_bits(view(Axis::Linear, Resolution::Balanced), row_of(Axis::Linear, hertz), RATE);
        assert_eq!(linear(200.0), 10);
        assert_eq!(linear(10_000.0), 8);
    }

    #[test]
    fn a_tone_reads_the_same_level_from_any_transform_on_either_axis() {
        for axis in [Axis::Log, Axis::Linear] {
            for resolution in [Resolution::Time, Resolution::Balanced, Resolution::Frequency] {
                let grid = grid(&two_tones(1000.0, 10_000.0, 1.0), Some(8), view(axis, resolution));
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
                assert!((a + 12.0).abs() < 1.5, "{axis:?} {resolution:?}: 1 kHz reads {a} dB");
                assert!((a - b).abs() < 1.5, "{axis:?} {resolution:?}: 1 kHz reads {a} dB and 10 kHz {b} dB");
            }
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

    #[test]
    fn a_short_sound_is_drawn_wide_and_a_long_one_no_wider_than_the_most() {
        assert_eq!(columns_for(24_000), LEAST_WIDTH, "half a second is 960 columns, not 93");
        assert_eq!(columns_for(48_000 * 60), MOST_WIDTH);
        assert_eq!(columns_for(100), 100, "no more columns than samples");
    }

    #[test]
    fn a_mono_sound_is_one_panel_and_a_wide_one_has_its_side_below() {
        let balanced = view(Axis::Log, Resolution::Balanced);
        let mono = two_tones(440.0, 3000.0, 0.5);
        let picture = draw_spectrogram(&mono, balanced);
        assert_eq!((picture.width, picture.height), (LEAST_WIDTH, HEIGHT));
        let mut wide = mono.clone();
        wide.right.iter_mut().for_each(|x| *x *= 0.5);
        let picture = draw_spectrogram(&wide, balanced);
        assert_eq!(picture.height, 2 * HEIGHT + PARTING);
        assert_eq!(picture.pixels.len(), picture.width * picture.height * 3);
        // A side 60 dB down is left out.
        let mut barely = mono.clone();
        barely.right.iter_mut().for_each(|x| *x *= 1.0 - 1e-4);
        assert_eq!(draw_spectrogram(&barely, balanced).height, HEIGHT);
        // The difference compares the sides where either has one.
        assert_eq!(draw_difference(&mono, &wide, balanced).height, 2 * HEIGHT + PARTING);
        assert_eq!(draw_difference(&mono, &mono, balanced).height, HEIGHT);
    }

    #[test]
    fn a_pair_is_two_halves_on_one_scale_with_both_sides_where_either_has_one() {
        let balanced = view(Axis::Log, Resolution::Balanced);
        let mono = two_tones(440.0, 3000.0, 0.5);
        let picture = draw_pair(&mono, &mono, balanced);
        assert_eq!((picture.width, picture.height), (2 * PAIR_HALF + PARTING, HEIGHT));
        // The same sound draws the same half on either side.
        let half = PAIR_HALF * 3;
        for y in 0..HEIGHT {
            let row = &picture.pixels[y * picture.width * 3..][..picture.width * 3];
            assert_eq!(row[..half], row[half + PARTING * 3..], "row {y}");
        }
        // One scale: a sound 20 dB quieter is darker beside it, where alone it would be drawn
        // as bright.
        let quiet = Sound {
            rate: RATE,
            left: mono.left.iter().map(|x| 0.1 * x).collect(),
            right: mono.right.iter().map(|x| 0.1 * x).collect(),
        };
        let picture = draw_pair(&mono, &quiet, balanced);
        let y = HEIGHT - 1 - row_of(Axis::Log, 440.0);
        let brightness = |x: usize| -> u32 {
            picture.pixels[(y * picture.width + x) * 3..][..3].iter().map(|&c| u32::from(c)).sum()
        };
        assert!(brightness(300) > brightness(PAIR_HALF + PARTING + 300));
        // Either sound's side draws both sides, the narrower one's dark.
        let mut wide = mono.clone();
        wide.right.iter_mut().for_each(|x| *x *= 0.5);
        assert_eq!(draw_pair(&mono, &wide, balanced).height, 2 * HEIGHT + PARTING);
        assert_eq!(draw_pair(&wide, &mono, balanced).height, 2 * HEIGHT + PARTING);
    }

    #[test]
    fn time_lines_suit_the_length() {
        assert!((time_step(0.5) - 0.05).abs() < 1e-12, "half a second: every 50 ms");
        assert!((time_step(2.0) - 0.2).abs() < 1e-12);
        assert!((time_step(10.0) - 1.0).abs() < 1e-12);
        assert!((time_step(30.0) - 5.0).abs() < 1e-12);
    }

    #[test]
    fn the_log_axis_is_marked_at_one_two_and_five() {
        let marks: Vec<f64> = frequency_marks(Axis::Log, RATE).into_iter().map(|(hertz, _)| hertz).collect();
        assert_eq!(marks, [50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0, 20_000.0]);
    }
}

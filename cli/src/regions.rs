//! Where and when two sounds would be heard to differ: both cut into bands one ERB wide, the
//! ear's own resolution, and frames of about 10 ms; each band's level in dB SPL, taken no lower
//! than what would hide it, the threshold of hearing or what the sound's louder bands mask; and
//! the cells where the two differ by 3 dB or more joined into regions, ranked by how much of the
//! sound each covers and by how much.

use calmsynth_dsp::fft::{Complex, ComplexFft, Direction};
use serde::Serialize;

use crate::said::Said;

/// The level a sine at full scale is taken to play at, in dB SPL: levelled sound then sits at
/// a moderately loud listening level.
const FULL_SCALE_SPL: f64 = 100.0;

/// How far two cells must differ to be part of a region, in dB.
const APART: f64 = 3.0;

/// The fewest cells a region is said of: fewer is a flicker.
const FEWEST: usize = 4;

/// One region: a stretch of time and of bands over which one sound is louder throughout.
#[derive(Serialize, Debug, Clone)]
pub struct Region {
    /// Seconds from the start.
    pub from: f64,
    pub to: f64,
    /// Hertz, the lowest band's lower edge and the highest band's upper edge.
    pub low: f64,
    pub high: f64,
    /// The first sound less the second, in dB, on average over the region, and at its most, with
    /// where that was.
    pub mean_db: f64,
    pub most_db: f64,
    pub most_at: f64,
    pub most_hertz: f64,
    /// What it is ranked by: the sum over its cells of how far apart, in dB, times each cell's
    /// seconds and its one ERB.
    pub size: f64,
    /// Where it spans more than one part of the spectrum, as a mix engineer names them, each
    /// part of it.
    pub parts: Vec<Part>,
}

/// The cells of a region within one part of the spectrum.
#[derive(Serialize, Debug, Clone)]
pub struct Part {
    pub name: &'static str,
    pub from: f64,
    pub to: f64,
    pub low: f64,
    pub high: f64,
    pub mean_db: f64,
}

#[derive(Serialize, Debug, Clone)]
pub struct Regions {
    /// The mean of how far apart the two are, in dB, over the cells either would be heard in.
    pub mean_db: f64,
    /// Of those cells, the share where the first is louder by 3 dB or more, and quieter.
    pub louder: f64,
    pub quieter: f64,
    /// The largest first.
    pub regions: Vec<Region>,
}

/// The ERB-rate of a frequency: how many of the ear's filters lie below it (Glasberg and
/// Moore).
fn erb_rate(hertz: f64) -> f64 {
    21.4 * (1.0 + 0.00437 * hertz).log10()
}

fn from_erb_rate(rate: f64) -> f64 {
    (10f64.powf(rate / 21.4) - 1.0) / 0.00437
}

/// The threshold of hearing at a frequency, in dB SPL (Terhardt's fit to ISO 226).
fn threshold(hertz: f64) -> f64 {
    let k = hertz.max(20.0) / 1000.0;
    3.64 * k.powf(-0.8) - 6.5 * (-0.6 * (k - 3.3).powi(2)).exp() + 1e-3 * k.powi(4)
}

/// How far below a band's level it masks a band `apart` ERB above it, or below for less: the
/// ear's filters spread far more upward than down.
fn masking(apart: f64) -> f64 {
    15.0 + if apart >= 0.0 { 8.0 * apart } else { 20.0 * -apart }
}

/// Bands one ERB wide from 50 Hz to 16 kHz or near half the rate: each its edges.
fn bands(rate: u32) -> Vec<(f64, f64)> {
    let top = erb_rate(16_000f64.min(0.45 * f64::from(rate)));
    let mut edges = Vec::new();
    let mut at = erb_rate(50.0);
    while at + 1.0 <= top {
        edges.push((from_erb_rate(at), from_erb_rate(at + 1.0)));
        at += 1.0;
    }
    edges
}

/// What each band of each frame would be heard at, in dB SPL: its level, or what hides it.
fn heard(samples: &[f32], rate: u32, size: usize, hop: usize, bands: &[(f64, f64)]) -> Vec<Vec<f64>> {
    let fft = ComplexFft::new(size.trailing_zeros(), Direction::Forward);
    let window: Vec<f64> = (0..size).map(|n| (std::f64::consts::PI * n as f64 / size as f64).sin().powi(2)).collect();
    let squares: f64 = window.iter().map(|w| w * w).sum();
    let bin_hz = f64::from(rate) / size as f64;
    let thresholds: Vec<f64> = bands.iter().map(|&(low, high)| threshold((low * high).sqrt())).collect();
    let centres: Vec<f64> = bands.iter().map(|&(low, high)| erb_rate((low * high).sqrt())).collect();
    let mut buffer = vec![Complex::ZERO; size];
    let mut frames = Vec::new();
    let mut at = 0;
    while at < samples.len() {
        for (n, slot) in buffer.iter_mut().enumerate() {
            let x = samples.get(at + n).copied().filter(|x| x.is_finite()).unwrap_or(0.0);
            *slot = Complex::new((f64::from(x) * window[n]) as f32, 0.0);
        }
        fft.run(&mut buffer);
        let power = |k: usize| {
            let c = buffer[k];
            f64::from(c.re) * f64::from(c.re) + f64::from(c.im) * f64::from(c.im)
        };
        // Each band's mean square, by Parseval, as dB from a full-scale sine's, then SPL.
        let levels: Vec<f64> = bands
            .iter()
            .map(|&(low, high)| {
                let (first, last) = ((low / bin_hz).ceil() as usize, (high / bin_hz).ceil() as usize);
                let sum: f64 = if last > first {
                    (first..last.min(size / 2)).map(power).sum()
                } else {
                    // Narrower than a bin: its share of the nearest.
                    power(((low * high).sqrt() / bin_hz).round() as usize) * (high - low) / bin_hz
                };
                let mean_square = 2.0 * sum / (size as f64 * squares);
                10.0 * (2.0 * mean_square).max(1e-30).log10() + FULL_SCALE_SPL
            })
            .collect();
        let hidden: Vec<f64> = (0..bands.len())
            .map(|b| {
                let masked = (0..bands.len())
                    .filter(|&j| j != b)
                    .map(|j| levels[j] - masking(centres[b] - centres[j]))
                    .fold(f64::NEG_INFINITY, f64::max);
                levels[b].max(thresholds[b]).max(masked)
            })
            .collect();
        frames.push(hidden);
        at += hop;
    }
    // Smoothed over three frames, so a region is not a flicker.
    (0..frames.len())
        .map(|f| {
            let near = &frames[f.saturating_sub(1)..(f + 2).min(frames.len())];
            (0..bands.len()).map(|b| near.iter().map(|frame| frame[b]).sum::<f64>() / near.len() as f64).collect()
        })
        .collect()
}

/// Where and when `first` and `second`, two sounds of one rate, would be heard to differ,
/// `first` less `second`. Neither is moved or levelled here.
pub fn regions(first: &[f32], second: &[f32], rate: u32) -> Regions {
    // About 85 ms, for bands of 35 Hz at the bottom, every eighth of that.
    let size = ((0.085 * f64::from(rate)) as usize).next_power_of_two();
    let hop = size / 8;
    let bands = bands(rate);
    let length = first.len().max(second.len());
    let pad = |s: &[f32]| {
        let mut s = s.to_vec();
        s.resize(length, 0.0);
        s
    };
    let a = heard(&pad(first), rate, size, hop, &bands);
    let b = heard(&pad(second), rate, size, hop, &bands);
    let thresholds: Vec<f64> = bands.iter().map(|&(low, high)| threshold((low * high).sqrt())).collect();
    let frames = a.len();
    let cell = hop as f64 / f64::from(rate);
    let mut apart = vec![vec![0.0; bands.len()]; frames];
    let (mut heard_cells, mut sum, mut louder, mut quieter) = (0usize, 0.0, 0usize, 0usize);
    for f in 0..frames {
        for k in 0..bands.len() {
            let d = a[f][k] - b[f][k];
            apart[f][k] = d;
            if a[f][k] > thresholds[k] + 0.01 || b[f][k] > thresholds[k] + 0.01 {
                heard_cells += 1;
                sum += d.abs();
                if d >= APART {
                    louder += 1;
                } else if d <= -APART {
                    quieter += 1;
                }
            }
        }
    }
    // Joined by the four neighbours, over cells apart the same way.
    let mut seen = vec![vec![false; bands.len()]; frames];
    let mut regions = Vec::new();
    for f in 0..frames {
        for k in 0..bands.len() {
            let d = apart[f][k];
            if seen[f][k] || d.abs() < APART {
                continue;
            }
            let sign = d.signum();
            let mut stack = vec![(f, k)];
            seen[f][k] = true;
            let mut cells = Vec::new();
            while let Some((g, j)) = stack.pop() {
                cells.push((g, j));
                let mut near = Vec::with_capacity(4);
                if g > 0 {
                    near.push((g - 1, j));
                }
                if g + 1 < frames {
                    near.push((g + 1, j));
                }
                if j > 0 {
                    near.push((g, j - 1));
                }
                if j + 1 < bands.len() {
                    near.push((g, j + 1));
                }
                for (h, i) in near {
                    if !seen[h][i] && apart[h][i] * sign >= APART {
                        seen[h][i] = true;
                        stack.push((h, i));
                    }
                }
            }
            if cells.len() < FEWEST {
                continue;
            }
            let (most_f, most_k) = cells
                .iter()
                .copied()
                .max_by(|x, y| apart[x.0][x.1].abs().total_cmp(&apart[y.0][y.1].abs()))
                .expect("a region has cells");
            let total: f64 = cells.iter().map(|&(g, j)| apart[g][j]).sum();
            let middle = |g: usize| (g * hop + size / 2) as f64 / f64::from(rate);
            // Over some cells: when, where, and how far apart on average.
            let span = |cells: &[(usize, usize)]| {
                (
                    (middle(cells.iter().map(|c| c.0).min().unwrap_or(0)) - cell / 2.0).max(0.0),
                    middle(cells.iter().map(|c| c.0).max().unwrap_or(0)) + cell / 2.0,
                    bands[cells.iter().map(|c| c.1).min().unwrap_or(0)].0,
                    bands[cells.iter().map(|c| c.1).max().unwrap_or(0)].1,
                    cells.iter().map(|&(g, j)| apart[g][j]).sum::<f64>() / cells.len() as f64,
                )
            };
            let mut parts: Vec<Part> = Vec::new();
            for name in NAMES {
                let within: Vec<(usize, usize)> =
                    cells.iter().copied().filter(|&(_, j)| named((bands[j].0 * bands[j].1).sqrt()) == name).collect();
                if !within.is_empty() {
                    let (from, to, low, high, mean_db) = span(&within);
                    parts.push(Part { name, from, to, low, high, mean_db });
                }
            }
            if parts.len() < 2 {
                parts.clear();
            }
            let (from, to, low, high, _) = span(&cells);
            regions.push(Region {
                from,
                to,
                low,
                high,
                mean_db: total / cells.len() as f64,
                most_db: apart[most_f][most_k],
                most_at: middle(most_f),
                most_hertz: (bands[most_k].0 * bands[most_k].1).sqrt(),
                size: total.abs() * cell,
                parts,
            });
        }
    }
    regions.sort_by(|x, y| y.size.total_cmp(&x.size));
    let share = |n: usize| if heard_cells > 0 { n as f64 / heard_cells as f64 } else { 0.0 };
    Regions {
        mean_db: if heard_cells > 0 { sum / heard_cells as f64 } else { 0.0 },
        louder: share(louder),
        quieter: share(quieter),
        regions,
    }
}

/// One sound's heard spectrogram, kept to measure many others against, as a fit does: the
/// same [`regions`] mean, without working this one out again each time.
pub struct Against {
    rate: u32,
    size: usize,
    hop: usize,
    bands: Vec<(f64, f64)>,
    thresholds: Vec<f64>,
    length: usize,
    heard: Vec<Vec<f64>>,
}

impl Against {
    pub fn new(second: &[f32], rate: u32) -> Self {
        let size = ((0.085 * f64::from(rate)) as usize).next_power_of_two();
        let hop = size / 8;
        let bands = bands(rate);
        let thresholds = bands.iter().map(|&(low, high)| threshold((low * high).sqrt())).collect();
        let heard = heard(second, rate, size, hop, &bands);
        Self { rate, size, hop, bands, thresholds, length: second.len(), heard }
    }

    /// As `regions(first, second, rate).mean_db`, for `first` no longer than the second.
    pub fn mean_db(&self, first: &[f32]) -> f64 {
        let mut padded = first[..first.len().min(self.length)].to_vec();
        padded.resize(self.length, 0.0);
        let a = heard(&padded, self.rate, self.size, self.hop, &self.bands);
        let (mut cells, mut sum) = (0usize, 0.0);
        for (fa, fb) in a.iter().zip(&self.heard) {
            for k in 0..self.bands.len() {
                if fa[k] > self.thresholds[k] + 0.01 || fb[k] > self.thresholds[k] + 0.01 {
                    cells += 1;
                    sum += (fa[k] - fb[k]).abs();
                }
            }
        }
        if cells > 0 { sum / cells as f64 } else { 0.0 }
    }
}

/// A frequency as said: hertz below 1 kHz, kilohertz above.
fn hertz(value: f64) -> String {
    if value >= 1000.0 { format!("{:.1} kHz", value / 1000.0) } else { format!("{value:.0} Hz") }
}

/// The parts of the spectrum, from the bottom.
const NAMES: [&str; 7] = ["sub", "bass", "low mids", "mids", "upper mids", "presence", "air"];

/// The parts a stretch of the spectrum spans: one name, or the lowest to the highest.
fn spanned(low: f64, high: f64) -> String {
    // Its edges a little inside, so that a band just over a border does not name the next part.
    let (bottom, top) = (named(low * 1.05), named(high / 1.05));
    if bottom == top { bottom.to_string() } else { format!("{bottom} to {top}") }
}

/// The name a mix engineer gives the part of the spectrum about a frequency.
fn named(value: f64) -> &'static str {
    match value {
        v if v < 60.0 => "sub",
        v if v < 250.0 => "bass",
        v if v < 500.0 => "low mids",
        v if v < 2000.0 => "mids",
        v if v < 4000.0 => "upper mids",
        v if v < 6000.0 => "presence",
        _ => "air",
    }
}

/// What is heard to differ, as a branch: the whole, then the regions, the largest first, each
/// with its parts of the spectrum under it.
pub fn said(found: &Regions, first: &str, most: usize) -> Said {
    let mut children = vec![Said::leaf(format!(
        "{:.1} dB apart on average where either is heard; {first} louder by 3 dB or more over {:.0} percent of that, quieter over {:.0} percent",
        found.mean_db,
        100.0 * found.louder,
        100.0 * found.quieter
    ))];
    if found.regions.is_empty() {
        children.push(Said::leaf("no region where they differ by 3 dB or more"));
        return Said::branch("heard differences", children);
    }
    let mut listed = Vec::new();
    for (number, r) in found.regions.iter().take(most).enumerate() {
        let parts = r
            .parts
            .iter()
            .map(|part| {
                Said::leaf(format!(
                    "{}, {} to {}: {:.2} to {:.2} s, {first} {} by {:.1} dB on average",
                    part.name,
                    hertz(part.low),
                    hertz(part.high),
                    part.from,
                    part.to,
                    if part.mean_db > 0.0 { "louder" } else { "quieter" },
                    part.mean_db.abs(),
                ))
            })
            .collect();
        listed.push(Said::branch(
            format!(
                "{}: {:.2} to {:.2} s, {} to {} ({}): {first} {} by {:.1} dB on average, at most {:.1} dB at {:.2} s and {}",
                number + 1,
                r.from,
                r.to,
                hertz(r.low),
                hertz(r.high),
                spanned(r.low, r.high),
                if r.mean_db > 0.0 { "louder" } else { "quieter" },
                r.mean_db.abs(),
                r.most_db.abs(),
                r.most_at,
                hertz(r.most_hertz),
            ),
            parts,
        ));
    }
    if found.regions.len() > most {
        listed.push(Said::leaf(format!("and {} smaller", found.regions.len() - most)));
    }
    children.push(Said::branch(
        format!(
            "where they differ, the largest first, of {} (bands one ERB wide; full scale taken as 100 dB SPL; what is masked or below hearing counted at what hides it)",
            found.regions.len()
        ),
        listed,
    ));
    Said::branch("heard differences", children)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_kept_sound_measures_as_regions_does() {
        let rate = 44_100;
        let tone = |f: f32, level: f32| -> Vec<f32> {
            (0..rate as usize / 2).map(|n| level * (std::f32::consts::TAU * f * n as f32 / rate as f32).sin()).collect()
        };
        let (first, second) = (tone(440.0, 0.3), tone(660.0, 0.2));
        let against = super::Against::new(&second, rate);
        assert_eq!(against.mean_db(&first), super::regions(&first, &second, rate).mean_db);
    }

    use super::*;

    const RATE: u32 = 48_000;

    /// A sine of `hertz` at `db` from full scale, from `from` to `to` seconds of `seconds`.
    fn sine(hertz: f64, db: f64, from: f64, to: f64, seconds: f64) -> Vec<f32> {
        let amplitude = 10f64.powf(db / 20.0);
        (0..(seconds * f64::from(RATE)) as usize)
            .map(|i| {
                let t = i as f64 / f64::from(RATE);
                if (from..to).contains(&t) {
                    (amplitude * (std::f64::consts::TAU * hertz * t).sin()) as f32
                } else {
                    0.0
                }
            })
            .collect()
    }

    fn plus(a: &[f32], b: &[f32]) -> Vec<f32> {
        a.iter().zip(b).map(|(a, b)| a + b).collect()
    }

    #[test]
    fn the_same_sound_differs_nowhere() {
        let tone = sine(1000.0, -6.0, 0.0, 1.0, 1.0);
        let found = regions(&tone, &tone, RATE);
        assert!(found.regions.is_empty());
        assert_eq!(found.mean_db, 0.0);
    }

    #[test]
    fn a_tone_added_is_found_where_and_when_it_is() {
        let base = sine(1000.0, -6.0, 0.0, 1.5, 1.5);
        let added = plus(&base, &sine(4000.0, -30.0, 0.5, 1.0, 1.5));
        let found = regions(&added, &base, RATE);
        let first = &found.regions[0];
        assert!(first.mean_db > 0.0, "{first:?}");
        assert!((first.from - 0.5).abs() < 0.06 && (first.to - 1.0).abs() < 0.06, "{first:?}");
        assert!(first.low < 4000.0 && first.high > 4000.0, "{first:?}");
        assert!((first.most_hertz / 4000.0).log2().abs() < 0.15, "{first:?}");
        // The ear's filters spread a loud tone upward, so the region reaches above it, and is
        // said part by part; and the clicks where the tone begins and ends are heard too.
        let said = crate::said::lines(&[said(&found, "the patch", 8)]);
        // The tree: the whole, the list of regions, the first region, then its parts under it.
        assert!(said[3].contains("upper mids to air") && said[3].contains("louder"), "{said:?}");
        assert!(said.iter().any(|l| l.starts_with("      presence, 3.9 kHz")), "{said:?}");
        assert!(found.regions.iter().any(|r| (r.most_at - 0.5).abs() < 0.03 && r.high < 1000.0), "{said:?}");
        // The other way about, quieter.
        assert!(regions(&base, &added, RATE).regions[0].mean_db < 0.0);
    }

    #[test]
    fn what_cannot_be_heard_makes_no_difference() {
        // At 15 kHz, 40 dB SPL is below hearing; at 1.1 kHz beside a loud 1 kHz, masked.
        let base = sine(1000.0, -6.0, 0.0, 1.0, 1.0);
        let high = plus(&base, &sine(15_000.0, -60.0, 0.0, 1.0, 1.0));
        assert!(regions(&high, &base, RATE).regions.is_empty());
        let beside = plus(&base, &sine(1100.0, -50.0, 0.0, 1.0, 1.0));
        assert!(regions(&beside, &base, RATE).regions.is_empty());
        // The same far above the loud tone is heard.
        let far = plus(&base, &sine(4000.0, -50.0, 0.0, 1.0, 1.0));
        assert!(!regions(&far, &base, RATE).regions.is_empty());
    }

    #[test]
    fn the_ears_bands_are_one_erb_each() {
        let bands = bands(RATE);
        // About 35 Hz wide at 100 Hz and about 130 Hz at 1 kHz.
        let at = |hertz: f64| bands.iter().find(|b| b.0 <= hertz && hertz < b.1).map(|b| b.1 - b.0).unwrap();
        assert!((at(100.0) - 35.0).abs() < 5.0, "{}", at(100.0));
        assert!((at(1000.0) - 133.0).abs() < 10.0, "{}", at(1000.0));
    }
}

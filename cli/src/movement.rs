//! The movement within a sound, its modulation spectrum: how each part of the spectrum's level,
//! its brightness, and its pitch move over time, by how much, and at what rate; and, from how
//! fast each harmonic beats, how far apart the copies of a unison are.

use std::path::Path;

use calmsynth_dsp::fft::{Complex, ComplexFft, Direction};
use clap::Args;
use serde::Serialize;

use crate::analysis::{self, Sound};
use crate::said::Said;

#[derive(Args, Clone)]
pub struct Options {
    /// Prints the measurements as JSON.
    #[arg(long)]
    pub json: bool,
    /// Prints what is said as a tree of JSON, for the controller.
    #[arg(long, conflicts_with = "json")]
    pub tree: bool,
}

/// How one series moves: how far, and at what rate where it repeats.
#[derive(Serialize, Debug, Clone)]
pub struct Moves {
    /// From its 5th percentile to its 95th, once the parabola that fits it best, such as a
    /// decay in dB, steady or bending, is taken out: in its own unit.
    pub range: f64,
    /// The rate it repeats at, in hertz, where a steady rate holds enough of its movement.
    pub rate: Option<f64>,
    /// The share of its movement at that rate and its multiples, from 0 to 1.
    pub share: f64,
}

/// One part of the spectrum's level over time.
#[derive(Serialize, Debug, Clone)]
pub struct Band {
    pub name: &'static str,
    pub low: f64,
    pub high: f64,
    pub moves: Moves,
}

/// What the harmonics' beating says of a unison: copies so many cents apart.
#[derive(Serialize, Debug, Clone)]
pub struct Beating {
    /// How fast the first harmonic beats, in hertz; harmonic n beats n times as fast.
    pub per_harmonic: f64,
    /// The cents between the closest copies.
    pub cents: f64,
    /// How many harmonics agreed, of those that beat.
    pub agreeing: usize,
    pub beating: usize,
}

#[derive(Serialize, Debug, Clone)]
pub struct Movement {
    /// Seconds from the start, over which it is measured: where the sound is within 50 dB of
    /// its loudest.
    pub from: f64,
    pub to: f64,
    pub level: Moves,
    pub bands: Vec<Band>,
    /// The spectral centroid, in octaves; and its 5th and 95th percentiles in hertz.
    pub brightness: Moves,
    pub brightness_hertz: (f64, f64),
    /// The pitch, in cents, where it has one.
    pub pitch: Option<Moves>,
    pub beating: Option<Beating>,
}

/// The parts of the spectrum, as the comparison by region names them.
const PARTS: [(&str, f64, f64); 7] = [
    ("sub", 20.0, 60.0),
    ("bass", 60.0, 250.0),
    ("low mids", 250.0, 500.0),
    ("mids", 500.0, 2000.0),
    ("upper mids", 2000.0, 4000.0),
    ("presence", 4000.0, 6000.0),
    ("air", 6000.0, 20_000.0),
];

/// The slowest rate looked for, and the fastest, in hertz: a frame of 43 ms follows a level
/// moving up to about this fast.
const SLOWEST: f64 = 0.2;
const FASTEST: f64 = 25.0;

/// A series less the parabola that fits it best by least squares: a decay, steady or bending
/// as a piano's does from its prompt sound to its aftersound, is not movement.
fn detrended(series: &[f64]) -> Vec<f64> {
    let n = series.len();
    // Over x from -1 to 1, for numbers that keep their figures.
    let x = |i: usize| 2.0 * i as f64 / (n - 1).max(1) as f64 - 1.0;
    let mut a = [[0.0f64; 3]; 3];
    let mut b = [0.0f64; 3];
    for (i, &y) in series.iter().enumerate() {
        let p = [1.0, x(i), x(i) * x(i)];
        for r in 0..3 {
            b[r] += p[r] * y;
            for c in 0..3 {
                a[r][c] += p[r] * p[c];
            }
        }
    }
    // Gaussian elimination of the three normal equations.
    for col in 0..3 {
        let pivot = (col..3).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs())).unwrap_or(col);
        a.swap(col, pivot);
        b.swap(col, pivot);
        if a[col][col].abs() < 1e-12 {
            return series.to_vec();
        }
        for row in col + 1..3 {
            let f = a[row][col] / a[col][col];
            for c in col..3 {
                a[row][c] -= f * a[col][c];
            }
            b[row] -= f * b[col];
        }
    }
    let mut k = [0.0f64; 3];
    for row in (0..3).rev() {
        k[row] = (b[row] - (row + 1..3).map(|c| a[row][c] * k[c]).sum::<f64>()) / a[row][row];
    }
    series.iter().enumerate().map(|(i, y)| y - k[0] - k[1] * x(i) - k[2] * x(i) * x(i)).collect()
}

fn percentile(values: &[f64], share: f64) -> f64 {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return 0.0;
    }
    sorted.sort_by(f64::total_cmp);
    sorted[((sorted.len() - 1) as f64 * share).round() as usize]
}

/// How a series sampled `rate` times a second moves: its best-fitting parabola taken out, the
/// range left, and the rate its movement repeats at, the lowest of which the strongest is a
/// multiple, as a pitch is found from its harmonics.
pub fn moves(series: &[f64], rate: f64) -> Moves {
    let n = series.len();
    if n < 8 {
        return Moves { range: 0.0, rate: None, share: 0.0 };
    }
    let left = detrended(series);
    let range = percentile(&left, 0.95) - percentile(&left, 0.05);
    // Its spectrum, under a Hann window, padded four times over for finer rates.
    let size = (4 * n).next_power_of_two();
    let fft = ComplexFft::new(size.trailing_zeros(), Direction::Forward);
    let mut buffer: Vec<Complex> = (0..size)
        .map(|i| {
            let w = if i < n { (std::f64::consts::PI * i as f64 / n as f64).sin().powi(2) } else { 0.0 };
            Complex::new((left.get(i).copied().unwrap_or(0.0) * w) as f32, 0.0)
        })
        .collect();
    fft.run(&mut buffer);
    let power: Vec<f64> = buffer[..=size / 2]
        .iter()
        .map(|c| f64::from(c.re) * f64::from(c.re) + f64::from(c.im) * f64::from(c.im))
        .collect();
    let bin = rate / size as f64;
    // At least four periods heard, as fewer are told from a bent trend only by chance; and at
    // most FASTEST.
    let lowest = ((SLOWEST.max(4.0 * rate / n as f64)) / bin).ceil() as usize;
    let highest = ((rate / 6.0).min(FASTEST) / bin).floor() as usize;
    if highest <= lowest + 2 {
        return Moves { range, rate: None, share: 0.0 };
    }
    let total: f64 = power[lowest..=size / 2].iter().sum();
    let strongest = (lowest..=highest).max_by(|&a, &b| power[a].total_cmp(&power[b])).unwrap_or(lowest);
    // The lowest rate of which the strongest is the second or third multiple, where it holds
    // something of its own; a saw-shaped wobble is strongest at its own rate, but not always.
    let near = |k: usize| {
        (k.saturating_sub(2)..=(k + 2).min(size / 2)).max_by(|&a, &b| power[a].total_cmp(&power[b])).unwrap_or(k)
    };
    let mut found = strongest;
    for d in [3usize, 2] {
        let k = near(strongest / d);
        if k >= lowest && power[k] >= 0.3 * power[strongest] {
            found = k;
            break;
        }
    }
    // Between bins by a parabola in the logarithm of power.
    let at = if found > 0 && found < size / 2 {
        let (a, b, c) =
            (power[found - 1].max(1e-30).ln(), power[found].max(1e-30).ln(), power[found + 1].max(1e-30).ln());
        let bend = a - 2.0 * b + c;
        found as f64 + if bend < 0.0 { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) } else { 0.0 }
    } else {
        found as f64
    };
    // The share at it and its first eight multiples, each a bin of the window's either side,
    // beyond what so many bins would hold by chance: at a slow rate they cover much of the
    // spectrum, and anything would seem to be held there.
    let mut covered = vec![false; size / 2 + 1];
    let mut h = 1.0;
    while (at * h).round() as usize + 4 <= size / 2 && h <= 8.0 {
        let k = (at * h).round() as usize;
        for slot in &mut covered[k.saturating_sub(4).max(lowest)..=k + 4] {
            *slot = true;
        }
        h += 1.0;
    }
    let held: f64 = (lowest..=size / 2).filter(|&k| covered[k]).map(|k| power[k]).sum();
    let chance = (lowest..=size / 2).filter(|&k| covered[k]).count() as f64 / (size / 2 + 1 - lowest) as f64;
    let share =
        if total > 0.0 && chance < 1.0 { ((held / total - chance) / (1.0 - chance)).clamp(0.0, 1.0) } else { 0.0 };
    let hertz = at * bin;
    let period = rate / hertz;
    // Less its mean over a period about each sample, which a movement at the rate averages away
    // but a step or a drift beside it keeps, so the check is of the movement alone.
    let span = (period.round() as usize).max(1);
    let sums: Vec<f64> = std::iter::once(0.0)
        .chain(left.iter().scan(0.0, |s, &x| {
            *s += x;
            Some(*s)
        }))
        .collect();
    let quick: Vec<f64> = (0..n)
        .map(|i| {
            let (from, to) = (i.saturating_sub(span / 2), (i + span - span / 2).min(n));
            left[i] - (sums[to] - sums[from]) / (to - from) as f64
        })
        .collect();
    Moves { range, rate: (share >= 0.3 && range >= 0.5 && repeats(&quick, period)).then_some(hertz), share }
}

/// The correlation of a series with itself `lag` samples later, between samples.
fn correlation(series: &[f64], lag: f64) -> f64 {
    let whole = lag.floor() as usize;
    let part = lag - whole as f64;
    if whole + 1 >= series.len() {
        return 0.0;
    }
    let pairs: Vec<(f64, f64)> = (0..series.len() - whole - 1)
        .map(|i| (series[i], series[i + whole] * (1.0 - part) + series[i + whole + 1] * part))
        .collect();
    let (aa, bb): (f64, f64) = (pairs.iter().map(|p| p.0 * p.0).sum(), pairs.iter().map(|p| p.1 * p.1).sum());
    if aa <= 0.0 || bb <= 0.0 {
        return 0.0;
    }
    pairs.iter().map(|p| p.0 * p.1).sum::<f64>() / (aa * bb).sqrt()
}

/// Whether a series truly repeats every `period` samples: it is like itself a period later
/// and unlike itself half a period later, as a sine is (1 and -1) and a saw (1 and -0.5), where
/// a single step, whose spectrum also gathers at the slowest rates, is like itself either way.
fn repeats(series: &[f64], period: f64) -> bool {
    correlation(series, period) - correlation(series, period / 2.0) >= 0.6
}

/// Per frame of a short transform: each part's level in dB, the centroid in octaves above
/// 1 Hz, and the whole level in dB.
struct Frames {
    rate: f64,
    parts: Vec<Vec<f64>>,
    centroid: Vec<f64>,
    level: Vec<f64>,
}

fn frames(mid: &[f32], rate: u32) -> Frames {
    // Frames of about 43 ms every 5 ms: five periods of a note at 120 Hz, so that a frame does
    // not see a different slice of each period, which would flicker into the movement as a
    // rate of its own; and still short enough to follow movement up to FASTEST.
    let hop = (f64::from(rate) * 0.005).round() as usize;
    let size = ((f64::from(rate) * 0.04) as usize).next_power_of_two();
    let fft = ComplexFft::new(size.trailing_zeros(), Direction::Forward);
    let window: Vec<f64> = (0..size).map(|n| (std::f64::consts::PI * n as f64 / size as f64).sin().powi(2)).collect();
    let bin_hz = f64::from(rate) / size as f64;
    let mut buffer = vec![Complex::ZERO; size];
    let mut out = Frames {
        rate: f64::from(rate) / hop as f64,
        parts: vec![Vec::new(); PARTS.len()],
        centroid: Vec::new(),
        level: Vec::new(),
    };
    let mut at = 0;
    while at + size <= mid.len().max(size) {
        for (n, slot) in buffer.iter_mut().enumerate() {
            let x = mid.get(at + n).copied().filter(|x| x.is_finite()).unwrap_or(0.0);
            *slot = Complex::new((f64::from(x) * window[n]) as f32, 0.0);
        }
        fft.run(&mut buffer);
        let power: Vec<f64> = buffer[..=size / 2]
            .iter()
            .map(|c| f64::from(c.re) * f64::from(c.re) + f64::from(c.im) * f64::from(c.im))
            .collect();
        let db = |p: f64| 10.0 * p.max(1e-20).log10();
        for (part, &(_, low, high)) in PARTS.iter().enumerate() {
            let (first, last) = ((low / bin_hz).ceil() as usize, ((high / bin_hz).ceil() as usize).min(size / 2 + 1));
            let sum: f64 = if last > first { power[first..last].iter().sum() } else { 0.0 };
            out.parts[part].push(db(sum));
        }
        let total: f64 = power[1..].iter().sum();
        let weighted: f64 = power.iter().enumerate().skip(1).map(|(k, p)| k as f64 * bin_hz * p).sum();
        out.centroid.push(if total > 0.0 { (weighted / total).max(1.0).log2() } else { f64::NAN });
        out.level.push(db(total));
        at += hop;
    }
    out
}

/// The pitch every 10 ms by YIN, in cents from the A of 440 Hz, where it is periodic; and how
/// many frames a second.
fn pitch_track(mid: &[f32], rate: u32) -> (Vec<Option<f64>>, f64) {
    let longest = (f64::from(rate) / 30.0).ceil() as usize;
    let shortest = (f64::from(rate) / 4000.0).floor() as usize;
    let length = longest * 2;
    let mut transform = analysis::Transform::new(analysis::bits_for(length + longest));
    let hop = (rate / 100) as usize;
    let mut track = Vec::new();
    let mut at = 0;
    while at + length <= mid.len() {
        track.push(
            analysis::yin(&mid[at..at + length], longest, shortest, &mut transform)
                .filter(|&(_, periodic)| periodic > 0.8)
                .map(|(period, _)| 1200.0 * ((f64::from(rate) / period) / 440.0).log2()),
        );
        at += hop;
    }
    (track, 100.0)
}

/// How fast each harmonic of `f0` beats, from its level every 10 ms in a transform long
/// enough to keep the harmonics apart but not the copies of each; fitted as n times a rate.
fn beating(mid: &[f32], rate: u32, f0: f64) -> Option<Beating> {
    let window = ((6.0 * f64::from(rate) / f0).round() as usize).max(256);
    let size = (2 * window).next_power_of_two();
    let hop = (rate / 100) as usize;
    let fft = ComplexFft::new(size.trailing_zeros(), Direction::Forward);
    let shape: Vec<f64> =
        (0..window).map(|n| (std::f64::consts::PI * n as f64 / window as f64).sin().powi(2)).collect();
    let bin_hz = f64::from(rate) / size as f64;
    let harmonics = ((0.45 * f64::from(rate) / f0) as usize).min(24);
    let mut levels = vec![Vec::new(); harmonics];
    let mut buffer = vec![Complex::ZERO; size];
    let mut at = 0;
    while at + window <= mid.len() {
        for (n, slot) in buffer.iter_mut().enumerate() {
            let x = if n < window { f64::from(mid[at + n]) * shape[n] } else { 0.0 };
            *slot = Complex::new(x as f32, 0.0);
        }
        fft.run(&mut buffer);
        for (h, level) in levels.iter_mut().enumerate() {
            let centre = (h + 1) as f64 * f0 / bin_hz;
            let reach = (0.25 * f0 / bin_hz).max(1.0);
            let (from, to) = ((centre - reach).max(0.0) as usize, ((centre + reach) as usize).min(size / 2));
            let most = buffer[from..=to]
                .iter()
                .map(|c| f64::from(c.re) * f64::from(c.re) + f64::from(c.im) * f64::from(c.im))
                .fold(0.0, f64::max);
            level.push(10.0 * most.max(1e-20).log10());
        }
        at += hop;
    }
    let loudest = levels.iter().flatten().copied().fold(f64::NEG_INFINITY, f64::max);
    let beats: Vec<(f64, f64, f64)> = levels
        .iter()
        .enumerate()
        .filter(|(_, l)| l.iter().copied().fold(f64::NEG_INFINITY, f64::max) > loudest - 40.0)
        .filter_map(|(h, l)| {
            let m = moves(l, 100.0);
            m.rate.filter(|_| m.range >= 1.0).map(|rate| ((h + 1) as f64, rate, m.share))
        })
        .collect();
    if beats.len() < 3 {
        return None;
    }
    // A line through nought, weighted by the share each holds; then only those that agree.
    let fit = |beats: &[(f64, f64, f64)]| {
        beats.iter().map(|b| b.2 * b.0 * b.1).sum::<f64>() / beats.iter().map(|b| b.2 * b.0 * b.0).sum::<f64>()
    };
    let mut per = fit(&beats);
    let mut agreeing: Vec<(f64, f64, f64)> = Vec::new();
    for _ in 0..3 {
        agreeing = beats.iter().copied().filter(|b| (b.1 / b.0 / per - 1.0).abs() < 0.25).collect();
        if agreeing.len() < 3 {
            return None;
        }
        per = fit(&agreeing);
    }
    (2 * agreeing.len() >= beats.len()).then(|| Beating {
        per_harmonic: per,
        cents: 1200.0 * (1.0 + per / f0).log2(),
        agreeing: agreeing.len(),
        beating: beats.len(),
    })
}

pub fn movement(sound: &Sound) -> Movement {
    let mid = sound.mid();
    let rate = sound.rate;
    let all = frames(&mid, rate);
    // Where it sounds: from the first frame within 50 dB of the loudest to the last.
    let loudest = all.level.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let sounding: Vec<usize> = (0..all.level.len()).filter(|&f| all.level[f] > loudest - 50.0).collect();
    let (first, last) = (sounding.first().copied().unwrap_or(0), sounding.last().copied().unwrap_or(0));
    let within = |series: &[f64]| series[first..=last.min(series.len().saturating_sub(1))].to_vec();
    let seconds = |f: usize| f as f64 / all.rate;
    let bands = PARTS
        .iter()
        .enumerate()
        .filter(|(part, _)| {
            // Only a part within 40 dB of the loudest part at its loudest.
            let top = all.parts.iter().flatten().copied().fold(f64::NEG_INFINITY, f64::max);
            all.parts[*part].iter().copied().fold(f64::NEG_INFINITY, f64::max) > top - 40.0
        })
        .map(|(part, &(name, low, high))| Band {
            name,
            low,
            high: high.min(0.5 * f64::from(rate)),
            moves: moves(&within(&all.parts[part]), all.rate),
        })
        .collect();
    let centroid = within(&all.centroid);
    let hertz: Vec<f64> = centroid.iter().map(|o| 2f64.powf(*o)).collect();
    let (track, track_rate) = pitch_track(&mid, rate);
    let (from, to) = (
        (first as f64 / all.rate * track_rate) as usize,
        ((last as f64 / all.rate * track_rate) as usize).min(track.len()),
    );
    // Frames more than 300 cents from the middle are taken for YIN's octave and fifth mistakes,
    // as a decaying or filtered note gives it: no vibrato is so wide.
    let heard: Vec<f64> = track.get(from..to).unwrap_or(&[]).iter().flatten().copied().collect();
    let middle = percentile(&heard, 0.5);
    let track: Vec<Option<f64>> = track.into_iter().map(|p| p.filter(|p| (p - middle).abs() <= 300.0)).collect();
    let pitched: Vec<f64> = track.get(from..to).unwrap_or(&[]).iter().flatten().copied().collect();
    let pitch = (track.get(from..to).is_some_and(|t| pitched.len() * 2 > t.len()) && pitched.len() >= 8).then(|| {
        // Gaps filled with the last pitch heard, so the rate is kept.
        let mut last = pitched[0];
        let filled: Vec<f64> = track[from..to]
            .iter()
            .map(|p| {
                if let Some(p) = p {
                    last = *p;
                }
                last
            })
            .collect();
        moves(&filled, track_rate)
    });
    let f0 = (!pitched.is_empty()).then(|| 440.0 * 2f64.powf(percentile(&pitched, 0.5) / 1200.0));
    Movement {
        from: seconds(first),
        to: seconds(last),
        level: moves(&within(&all.level), all.rate),
        bands,
        brightness: moves(&centroid, all.rate),
        brightness_hertz: (percentile(&hertz, 0.05), percentile(&hertz, 0.95)),
        pitch,
        beating: f0.and_then(|f0| beating(&mid, rate, f0)),
    }
}

fn hertz(value: f64) -> String {
    if value >= 1000.0 { format!("{:.1} kHz", value / 1000.0) } else { format!("{value:.0} Hz") }
}

/// A movement said: how far, in `unit`, and its rate where it has one.
fn said_moves(m: &Moves, unit: &str, digits: usize) -> String {
    let rate = match m.rate {
        Some(rate) => format!(
            ", repeating at {rate:.2} Hz (every {:.3} s), {:.0} percent of its movement at that rate and its multiples",
            1.0 / rate,
            100.0 * m.share
        ),
        None if m.range >= 0.5 => ", at no steady rate".into(),
        None => String::new(),
    };
    if m.range < 0.5 && m.rate.is_none() {
        format!("steady, within {:.digits$} {unit}", m.range)
    } else {
        format!("moves {:.digits$} {unit}{rate}", m.range)
    }
}

/// The movement as a tree: the stretch measured, then the level, each band, the brightness, the
/// pitch, and the beating.
pub fn said(m: &Movement) -> Vec<Said> {
    let mut said = vec![Said::leaf(format!(
        "movement from {:.2} to {:.2} s, where the sound is within 50 dB of its loudest; each range from the 5th to the 95th percentile once a steady trend, such as a decay, is taken out",
        m.from, m.to
    ))];
    said.push(Said::leaf(format!("level: {}", said_moves(&m.level, "dB", 1))));
    said.push(Said::branch(
        "bands",
        m.bands
            .iter()
            .map(|band| {
                Said::leaf(format!(
                    "{}, {} to {}: {}",
                    band.name,
                    hertz(band.low),
                    hertz(band.high),
                    said_moves(&band.moves, "dB", 1)
                ))
            })
            .collect(),
    ));
    said.push(Said::leaf(format!(
        "brightness, the centroid: {}, from {} to {}",
        said_moves(&m.brightness, "octaves", 2),
        hertz(m.brightness_hertz.0),
        hertz(m.brightness_hertz.1)
    )));
    said.push(Said::leaf(match &m.pitch {
        Some(p) => format!("pitch: {}", said_moves(p, "cents", 0)),
        None => "pitch: none steady enough to follow".into(),
    }));
    said.push(Said::leaf(match &m.beating {
        Some(b) => format!(
            "beating: harmonic n beats at {:.3} Hz times n, {} of {} beating harmonics agreeing: copies about {:.1} cents apart",
            b.per_harmonic, b.agreeing, b.beating, b.cents
        ),
        None => "beating: no unison's beating found".into(),
    }));
    said
}

/// Measures a sound's movement and says it, after whatever was said before.
pub fn tell(sound: &Sound, options: &Options, mut before: Vec<Said>) -> Result<(), String> {
    let found = movement(sound);
    before.extend(said(&found));
    crate::said::emit(options.json, options.tree, &found, &before)
}

pub fn movement_file(path: &Path, options: &Options) -> Result<(), String> {
    tell(&Sound::read(path)?, options, Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const RATE: u32 = 48_000;

    fn mono(samples: Vec<f32>) -> Sound {
        Sound { rate: RATE, right: samples.clone(), left: samples }
    }

    /// `seconds` of a tone whose harmonic n has the amplitude `level(n, t)`, at `pitch(t)` hertz.
    fn tone(seconds: f64, harmonics: usize, pitch: impl Fn(f64) -> f64, level: impl Fn(usize, f64) -> f64) -> Vec<f32> {
        let mut phase = 0.0;
        (0..(seconds * f64::from(RATE)) as usize)
            .map(|i| {
                let t = i as f64 / f64::from(RATE);
                phase += pitch(t) / f64::from(RATE);
                (1..=harmonics).map(|n| level(n, t) * (TAU * n as f64 * phase).sin()).sum::<f64>() as f32
            })
            .collect()
    }

    fn near(found: f64, wanted: f64, share: f64) -> bool {
        (found - wanted).abs() <= wanted.abs() * share
    }

    #[test]
    fn a_tremolo_is_heard_at_its_rate_and_depth() {
        // 6 dB either way at 4 Hz, on 440 Hz.
        let sound = tone(3.0, 1, |_| 440.0, |_, t| 0.3 * 10f64.powf(6.0 * (TAU * 4.0 * t).sin() / 20.0));
        let m = movement(&mono(sound));
        let mids = m.bands.iter().find(|b| b.name == "low mids").unwrap();
        assert!(near(mids.moves.rate.unwrap(), 4.0, 0.02), "{mids:?}");
        assert!(near(mids.moves.range, 11.4, 0.1), "{mids:?}");
    }

    #[test]
    fn a_saw_shaped_wobble_is_heard_at_its_own_rate() {
        // Falling 20 dB over each third of a second, then back at once.
        let sound = tone(3.0, 1, |_| 440.0, |_, t| 0.3 * 10f64.powf(-20.0 * (3.0 * t).fract() / 20.0));
        let m = movement(&mono(sound));
        let rate = m.level.rate.unwrap();
        assert!(near(rate, 3.0, 0.02), "{:?}", m.level);
    }

    #[test]
    fn a_steady_fall_is_not_movement() {
        let sound = tone(3.0, 8, |_| 220.0, |n, t| 0.3 / n as f64 * 10f64.powf(-3.0 * t / 2.0));
        let m = movement(&mono(sound));
        assert!(m.level.range < 0.5 && m.level.rate.is_none(), "{:?}", m.level);
        assert!(m.beating.is_none(), "{:?}", m.beating);
    }

    #[test]
    fn a_step_is_not_a_rate() {
        // A note 10 dB louder from halfway: once, not a rhythm.
        let sound = tone(2.4, 4, |_| 220.0, |n, t| if t < 1.2 { 0.1 } else { 0.316 } / n as f64);
        let m = movement(&mono(sound));
        assert!(m.level.rate.is_none(), "{:?}", m.level);
        assert!(m.bands.iter().all(|b| b.moves.rate.is_none()), "{:?}", m.bands);
    }

    #[test]
    fn a_tremolo_beside_a_step_is_still_heard() {
        let sound = tone(
            2.4,
            1,
            |_| 440.0,
            |_, t| {
                let step = if t < 1.2 { 0.1 } else { 0.316 };
                step * 10f64.powf(4.0 * (TAU * 4.0 * t).sin() / 20.0)
            },
        );
        let m = movement(&mono(sound));
        assert!(near(m.level.rate.unwrap(), 4.0, 0.02), "{:?}", m.level);
    }

    #[test]
    fn vibrato_is_heard_in_the_pitch() {
        // 30 cents either way at 5.5 Hz.
        let sound = tone(3.0, 4, |t| 220.0 * 2f64.powf(30.0 * (TAU * 5.5 * t).sin() / 1200.0), |n, _| 0.3 / n as f64);
        let m = movement(&mono(sound));
        let pitch = m.pitch.unwrap();
        assert!(near(pitch.rate.unwrap(), 5.5, 0.02), "{pitch:?}");
        assert!(near(pitch.range, 59.0, 0.1), "{pitch:?}");
    }

    #[test]
    fn a_filter_wobble_is_heard_in_the_brightness() {
        // Each harmonic falls away above a cutoff that moves from the 2nd to the 10th, twice a
        // second.
        let sound = tone(
            3.0,
            30,
            |_| 110.0,
            |n, t| {
                let cutoff = 6.0 + 4.0 * (TAU * 2.0 * t).sin();
                0.1 * (-(n as f64) / cutoff).exp()
            },
        );
        let m = movement(&mono(sound));
        assert!(near(m.brightness.rate.unwrap(), 2.0, 0.03), "{:?}", m.brightness);
        assert!(m.brightness.range > 0.8, "{:?}", m.brightness);
    }

    #[test]
    fn a_unisons_detune_is_found_from_its_beating() {
        // Two saws of ten harmonics 6 cents apart.
        let f0 = 130.81;
        let other = f0 * 2f64.powf(6.0 / 1200.0);
        let a = tone(4.0, 10, |_| f0, |n, _| 0.15 / n as f64);
        let b = tone(4.0, 10, |_| other, |n, _| 0.15 / n as f64);
        let both: Vec<f32> = a.iter().zip(&b).map(|(a, b)| a + b).collect();
        let beating = movement(&mono(both)).beating.expect("beating");
        assert!(near(beating.cents, 6.0, 0.1), "{beating:?}");
    }
}

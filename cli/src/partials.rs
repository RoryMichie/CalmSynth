//! Partial tracking: each sinusoid of a sound followed through time, after McAulay and
//! Quatieri, and what each did, said: where it began, how loud it was, how fast it fell, and how
//! it drifted; how far the partials stand from harmonics, as a stiff string's inharmonicity; and
//! the noise left when the partials are taken away.

use std::path::Path;

use calmsynth_dsp::fft::{Complex, ComplexFft, Direction};
use clap::Args;
use serde::Serialize;

use crate::analysis::{self, Sound};
use crate::said::Said;

#[derive(Args, Clone)]
pub struct Options {
    /// How many partials to say, the loudest at their peaks, said from the lowest up.
    #[arg(long, default_value_t = 24)]
    pub count: usize,
    /// The closest two partials are to be told apart, in hertz: by default the sound's pitch,
    /// or 100 Hz where it has none.
    #[arg(long)]
    pub hertz: Option<f64>,
    /// Prints the measurements as JSON.
    #[arg(long)]
    pub json: bool,
    /// Prints what is said as a tree of JSON, for the controller.
    #[arg(long, conflicts_with = "json")]
    pub tree: bool,
}

/// One partial, followed from frame to frame.
#[derive(Serialize, Debug, Clone)]
pub struct Partial {
    /// Its frequency, the mean weighted by its amplitude.
    pub hertz: f64,
    /// The harmonic it is, where the sound has a fundamental and it is within 50 cents of where
    /// the fit puts that harmonic; and how far it is from the plain multiple of the fundamental.
    pub harmonic: Option<u32>,
    pub cents_from_harmonic: Option<f64>,
    /// Where there is no fundamental: its frequency over the lowest loud partial's.
    pub ratio: Option<f64>,
    /// Seconds from the start of the file, at the middle of its first and last frames.
    pub start: f64,
    pub end: f64,
    /// Its loudest, in dB from the loudest partial's loudest, and when.
    pub peak_db: f64,
    pub peak_at: f64,
    /// Seconds to fall 60 dB, at the rate it falls over its first 15 dB from its peak, and at the
    /// rate after; none where there is too little to tell, and infinite where it does not fall.
    pub early_fall: Option<f64>,
    pub late_fall: Option<f64>,
    /// Cents from its start to its end.
    pub drift_cents: f64,
}

/// The fit of a stiff string's partials, f(n) = n f1 sqrt((1 + B n^2) / (1 + B)), as the string
/// module has it.
#[derive(Serialize, Debug, Clone)]
pub struct Stiffness {
    /// The first partial, f1, as the fit has it.
    pub fundamental: f64,
    pub inharmonicity: f64,
    /// How far the harmonics fitted stand from the fit, as a root mean square in cents, each
    /// weighted by its amplitude.
    pub spread_cents: f64,
    pub harmonics: usize,
}

/// The noise over a stretch of time: what is left of the sound with its partials taken out.
#[derive(Serialize, Debug, Clone)]
pub struct Noise {
    /// Seconds from the sound's onset.
    pub from: f64,
    pub to: f64,
    /// Its power in dB from the partials'.
    pub below_tone_db: f64,
    /// Its spectral centroid, in hertz.
    pub centroid: f64,
}

#[derive(Serialize, Debug, Clone)]
pub struct Partials {
    pub window: usize,
    pub hop: usize,
    pub rate: u32,
    /// How many partials were followed, before the loudest were chosen.
    pub found: usize,
    pub partials: Vec<Partial>,
    pub fit: Option<Stiffness>,
    pub noise: Vec<Noise>,
}

/// The Blackman-Harris window of four terms: its sidelobes are 92 dB down, so a quiet partial
/// beside a loud one is still seen, and its main lobe reaches four bins either side.
fn blackman_harris(length: usize) -> Vec<f64> {
    const A: [f64; 4] = [0.35875, 0.48829, 0.14128, 0.01168];
    (0..length)
        .map(|n| {
            let x = std::f64::consts::TAU * n as f64 / length as f64;
            A[0] - A[1] * x.cos() + A[2] * (2.0 * x).cos() - A[3] * (3.0 * x).cos()
        })
        .collect()
}

/// A peak of one frame.
#[derive(Clone, Copy)]
struct Peak {
    hertz: f64,
    db: f64,
}

/// One frame's peaks, its time, whether its window lay wholly within the sound, and its noise.
struct Frame {
    time: f64,
    whole: bool,
    /// Whether its window ends within the sound: the noise is told only of those, as a file
    /// cut off mid-sound splashes, where a sound beginning from silence is as it is.
    ends_within: bool,
    peaks: Vec<Peak>,
    /// The power of all of it and of what is left between its peaks' lobes, made up for the bins
    /// the lobes took; and the centroid of that.
    power: f64,
    noise: f64,
    noise_centroid: f64,
}

fn frames(mid: &[f32], rate: u32, window: usize, hop: usize) -> Vec<Frame> {
    let size = (2 * window).next_power_of_two();
    // How many of the transform's bins a peak's main lobe takes either side: four of the
    // window's own, the transform being from two to four times the window.
    let lobe = (4 * size).div_ceil(window) + 1;
    let fft = ComplexFft::new(size.trailing_zeros(), Direction::Forward);
    let shape = blackman_harris(window);
    let sum: f64 = shape.iter().sum();
    let bin_hz = f64::from(rate) / size as f64;
    let mut buffer = vec![Complex::ZERO; size];
    let mut frames = Vec::new();
    // From half a window before the sound, so that its first sample is heard in the middle of a
    // frame, to half a window after.
    let mut at = -(window as i64 / 2);
    while at < mid.len() as i64 - window as i64 / 2 + hop as i64 {
        for (n, slot) in buffer.iter_mut().enumerate() {
            let sample = if n < window {
                usize::try_from(at + n as i64)
                    .ok()
                    .and_then(|i| mid.get(i))
                    .filter(|s| s.is_finite())
                    .map_or(0.0, |&s| f64::from(s) * shape[n])
            } else {
                0.0
            };
            *slot = Complex::new(sample as f32, 0.0);
        }
        fft.run(&mut buffer);
        let half = size / 2;
        let power: Vec<f64> = buffer[..=half]
            .iter()
            .map(|c| f64::from(c.re) * f64::from(c.re) + f64::from(c.im) * f64::from(c.im))
            .collect();
        // As the amplitude of a sine at the bin, in dB.
        let db: Vec<f64> = power
            .iter()
            .map(|&p| 20.0 * (2.0 * p.sqrt() / sum).max(1e-12).log10())
            .collect();
        let mut sorted = db.clone();
        sorted.sort_by(f64::total_cmp);
        let median = sorted[sorted.len() / 2];
        // Within 85 dB of the frame's loudest: the window's sidelobes, 92 dB below a partial,
        // are not partials, and once taken for them they carry a track on through a sound.
        let floor = (median + 12.0).max(sorted[sorted.len() - 1] - 85.0).max(-140.0);
        let mut peaks = Vec::new();
        let mut taken = vec![false; power.len()];
        for k in 2..half - 1 {
            let (a, b, c) = (db[k - 1], db[k], db[k + 1]);
            if b > a && b >= c && b > floor {
                // A parabola through the three, in dB.
                let bend = a - 2.0 * b + c;
                let p = if bend < 0.0 { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) } else { 0.0 };
                peaks.push(Peak {
                    hertz: (k as f64 + p) * bin_hz,
                    db: b - 0.25 * (a - c) * p,
                });
                for slot in &mut taken[k.saturating_sub(lobe)..(k + lobe + 1).min(power.len())] {
                    *slot = true;
                }
            }
        }
        let total: f64 = power.iter().sum();
        let left = taken.iter().filter(|&&t| !t).count().max(1);
        let between: f64 = power.iter().zip(&taken).filter(|(_, t)| !**t).map(|(p, _)| p).sum();
        let weighted: f64 = power
            .iter()
            .zip(&taken)
            .enumerate()
            .filter(|(_, (_, t))| !**t)
            .map(|(k, (p, _))| k as f64 * bin_hz * p)
            .sum();
        frames.push(Frame {
            time: (at as f64 + window as f64 / 2.0) / f64::from(rate),
            whole: at >= 0 && at as usize + window <= mid.len(),
            ends_within: at + window as i64 <= mid.len() as i64,
            peaks,
            power: total,
            noise: (between * power.len() as f64 / left as f64).min(total),
            noise_centroid: if between > 0.0 { weighted / between } else { 0.0 },
        });
        at += hop as i64;
    }
    frames
}

/// A partial's points: its frame, frequency, and level.
struct Track {
    points: Vec<(usize, f64, f64)>,
}

impl Track {
    fn last(&self) -> (usize, f64, f64) {
        *self.points.last().expect("a track has a point from its making")
    }
}

/// Peaks joined from frame to frame, nearest first, a track sleeping through up to two frames.
fn tracks(frames: &[Frame], spacing: f64, bin_hz: f64) -> Vec<Track> {
    let mut done: Vec<Track> = Vec::new();
    let mut alive: Vec<Track> = Vec::new();
    for (f, frame) in frames.iter().enumerate() {
        let tolerance = |hertz: f64| (hertz * 0.03).max(bin_hz).min(spacing * 0.4);
        let mut pairs = Vec::new();
        for (t, track) in alive.iter().enumerate() {
            let (_, hertz, _) = track.last();
            for (p, peak) in frame.peaks.iter().enumerate() {
                let apart = (peak.hertz - hertz).abs();
                if apart <= tolerance(hertz) {
                    pairs.push((apart, t, p));
                }
            }
        }
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut track_taken, mut peak_taken) = (vec![false; alive.len()], vec![false; frame.peaks.len()]);
        for (_, t, p) in pairs {
            if !track_taken[t] && !peak_taken[p] {
                track_taken[t] = true;
                peak_taken[p] = true;
                alive[t].points.push((f, frame.peaks[p].hertz, frame.peaks[p].db));
            }
        }
        for (p, peak) in frame.peaks.iter().enumerate() {
            if !peak_taken[p] {
                alive.push(Track {
                    points: vec![(f, peak.hertz, peak.db)],
                });
            }
        }
        let (still, ended): (Vec<Track>, Vec<Track>) =
            alive.into_iter().partition(|track| track.last().0 + 2 >= f);
        alive = still;
        done.extend(ended);
    }
    done.extend(alive);
    done
}

/// Joins a track to one that ends no more than `gap` frames before it begins, at its
/// frequency: a partial of two strings a little apart beats, and at the bottom of a beat it is
/// gone for a moment. Tracks of fewer than three points are left as they are, mostly noise.
fn joined(mut tracks: Vec<Track>, spacing: f64, bin_hz: f64, gap: usize) -> Vec<Track> {
    tracks.sort_by_key(|track| track.points[0].0);
    let mut joined: Vec<Track> = Vec::new();
    for track in tracks {
        let (first, hertz, _) = track.points[0];
        let tolerance = (hertz * 0.03).max(bin_hz).min(spacing * 0.4);
        let before = (track.points.len() >= 3)
            .then(|| {
                joined
                    .iter()
                    .enumerate()
                    .filter(|(_, earlier)| {
                        let (last, was, _) = earlier.last();
                        // Or on the same frame, where a beating pair parts into two peaks for a
                        // moment.
                        earlier.points.len() >= 3
                            && last <= first
                            && first - last <= gap
                            && (was - hertz).abs() <= tolerance
                    })
                    .min_by(|a, b| {
                        (a.1.last().1 - hertz).abs().total_cmp(&(b.1.last().1 - hertz).abs())
                    })
                    .map(|(index, _)| index)
            })
            .flatten();
        match before {
            Some(index) => {
                let last = joined[index].last().0;
                joined[index].points.extend(track.points.into_iter().filter(|p| p.0 > last));
            }
            None => joined.push(track),
        }
    }
    joined
}

/// The slope of a straight line through points by least squares; none for fewer than three.
fn slope(points: &[(f64, f64)]) -> Option<f64> {
    if points.len() < 3 {
        return None;
    }
    let n = points.len() as f64;
    let (mx, my) = (
        points.iter().map(|p| p.0).sum::<f64>() / n,
        points.iter().map(|p| p.1).sum::<f64>() / n,
    );
    let sxx: f64 = points.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let sxy: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    (sxx > 0.0).then(|| sxy / sxx)
}

/// Seconds to fall 60 dB at a slope in dB a second; infinite where it does not fall.
fn fall(slope: f64) -> f64 {
    if slope < -0.01 { -60.0 / slope } else { f64::INFINITY }
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

/// What one track did; its peak is in dB as measured, brought to the loudest's later.
fn partial(track: &Track, frames: &[Frame]) -> Partial {
    let time = |f: usize| frames[f].time;
    // Frames wholly within the sound where there are any: a frame half out of it reads quieter
    // than it was, and its frequency is pulled, and a falling note is loudest just there.
    let whole: Vec<(usize, f64, f64)> =
        track.points.iter().copied().filter(|p| frames[p.0].whole).collect();
    let measured = if whole.is_empty() { &track.points } else { &whole };
    let (peak_f, _, peak_db) = measured
        .iter()
        .copied()
        .max_by(|a, b| a.2.total_cmp(&b.2))
        .expect("a track has points");
    let weights: Vec<f64> = measured.iter().map(|p| 10f64.powf(p.2 / 20.0)).collect();
    let hertz = measured.iter().zip(&weights).map(|(p, w)| p.1 * w).sum::<f64>()
        / weights.iter().sum::<f64>();
    let after: Vec<(f64, f64)> = whole
        .iter()
        .filter(|p| p.0 >= peak_f)
        .map(|p| (time(p.0), p.2))
        .collect();
    let split = after
        .iter()
        .position(|p| p.1 <= peak_db - 15.0)
        .unwrap_or(after.len());
    let early = slope(&after[..(split + 1).min(after.len())]).map(fall);
    let late = (split < after.len()).then(|| slope(&after[split..]).map(fall)).flatten();
    // The drift from the loud frames at either end.
    let loud: Vec<f64> = whole
        .iter()
        .filter(|p| p.2 > peak_db - 30.0)
        .map(|p| p.1)
        .collect();
    let drift_cents = if loud.len() >= 6 {
        let mut first = loud[..3].to_vec();
        let mut last = loud[loud.len() - 3..].to_vec();
        1200.0 * (median(&mut last) / median(&mut first)).log2()
    } else {
        0.0
    };
    Partial {
        hertz,
        harmonic: None,
        cents_from_harmonic: None,
        ratio: None,
        start: time(track.points[0].0),
        end: time(track.last().0),
        peak_db,
        peak_at: time(peak_f),
        early_fall: early,
        late_fall: late,
        drift_cents,
    }
}

/// How far partial n of a stiff string is stretched from n times its first partial, as the
/// string module has it (dsp/src/string.rs): sqrt((1 + B n^2) / (1 + B)).
fn stretch(n: f64, b: f64) -> f64 {
    ((1.0 + b * n * n) / (1.0 + b)).sqrt()
}

/// The harmonic number nearest a frequency under a fit, found by going round twice, as the
/// stretch depends on the number.
fn nearest(hertz: f64, f1: f64, b: f64) -> u32 {
    let mut n = (hertz / f1).round().max(1.0);
    for _ in 0..2 {
        n = (hertz / (f1 * stretch(n, b))).round().max(1.0);
    }
    n as u32
}

/// Partial n of a stiff string whose first partial is f1.
fn stretched(n: u32, f1: f64, b: f64) -> f64 {
    let n = f64::from(n);
    n * f1 * stretch(n, b)
}

/// The fundamental and stretch, near `pitch`, under which the most of the loud partials, by
/// their loudness, fall within 15 cents of a harmonic: a search over both, as a fit from the
/// pitch alone numbers a stretched series wrongly far up and stays so.
fn search(steady: &[(f64, f64)], pitch: f64) -> (f64, f64) {
    let mut best = (f64::NEG_INFINITY, pitch, 0.0);
    let stretches = std::iter::once(0.0).chain((0..=160).map(|i| 1e-6 * 10f64.powf(f64::from(i) / 40.0)));
    for b in stretches {
        for cents in -60..=60 {
            let f0 = pitch * 2f64.powf(f64::from(cents) / 1200.0);
            let score: f64 = steady
                .iter()
                .map(|&(hertz, weight)| {
                    let off = 1200.0 * (hertz / stretched(nearest(hertz, f0, b), f0, b)).log2();
                    if off.abs() < 15.0 { weight * (1.0 - (off / 15.0).powi(2)) } else { 0.0 }
                })
                .sum();
            if score > best.0 {
                best = (score, f0, b);
            }
        }
    }
    (best.1, best.2)
}

/// The weighted least-squares line through points of (x, y, weight): its intercept and slope.
fn weighted_line(points: &[(f64, f64, f64)]) -> Option<(f64, f64)> {
    let w: f64 = points.iter().map(|p| p.2).sum();
    if points.len() < 2 || w <= 0.0 {
        return None;
    }
    let mx = points.iter().map(|p| p.0 * p.2).sum::<f64>() / w;
    let my = points.iter().map(|p| p.1 * p.2).sum::<f64>() / w;
    let sxx: f64 = points.iter().map(|p| p.2 * (p.0 - mx).powi(2)).sum();
    let sxy: f64 = points.iter().map(|p| p.2 * (p.0 - mx) * (p.1 - my)).sum();
    (sxx > 0.0).then(|| (my - sxy / sxx * mx, sxy / sxx))
}

/// Fits f(n) = n f1 sqrt((1 + B n^2) / (1 + B)) to the partials near harmonics of `pitch`, each
/// weighted by its amplitude: squared, (f(n) / n)^2 = a + a B n^2 with a = f1^2 / (1 + B), a
/// straight line in n^2. Unweighted, n^2 gives the faint top partials hundreds of times the
/// lowest's pull, and a string's are the least like the law, its allpasses fitted only to
/// its 24th.
fn stiffness(partials: &[Partial], pitch: f64) -> Option<Stiffness> {
    let steady: Vec<(f64, f64)> = partials
        .iter()
        .filter(|p| p.peak_db > -60.0 && p.end - p.start >= 0.1)
        .map(|p| (p.hertz, 10f64.powf(p.peak_db / 40.0)))
        .collect();
    let (mut f0, mut b) = search(&steady, pitch);
    let total: f64 = steady.iter().map(|p| p.1).sum();
    let mut fitted = Vec::new();
    for _ in 0..4 {
        let near: Vec<(u32, f64, f64)> = steady
            .iter()
            .map(|&(hertz, weight)| (nearest(hertz, f0, b), hertz, weight))
            .filter(|&(n, hertz, _)| (1200.0 * (hertz / stretched(n, f0, b)).log2()).abs() < 50.0)
            .collect();
        // A series only where it holds three harmonics and three quarters of the partials by
        // their loudness: two of a bell's may happen to sit near harmonics of something, where
        // a piano's quiet partials of its body may outnumber its harmonics.
        if 4.0 * near.iter().map(|p| p.2).sum::<f64>() < 3.0 * total {
            return None;
        }
        // The loudest partial for each harmonic, weighted by its amplitude.
        let mut by_harmonic = near;
        by_harmonic.sort_by(|a, b| a.0.cmp(&b.0).then(b.2.total_cmp(&a.2)));
        by_harmonic.dedup_by_key(|p| p.0);
        fitted = by_harmonic.iter().map(|&(n, hertz, w)| (n, hertz, w * w)).collect();
        if fitted.len() < 3 {
            return None;
        }
        // Too few to tell a stretch: plain harmonics, the first the weighted mean of each over
        // its number.
        if fitted.iter().map(|p| p.0).max() < Some(4) {
            let w: f64 = fitted.iter().map(|p| p.2).sum();
            f0 = fitted.iter().map(|&(n, hertz, w)| w * hertz / f64::from(n)).sum::<f64>() / w;
            b = 0.0;
            break;
        }
        let points: Vec<(f64, f64, f64)> = fitted
            .iter()
            .map(|&(n, hertz, w)| (f64::from(n * n), (hertz / f64::from(n)).powi(2), w))
            .collect();
        let (a, line) = weighted_line(&points)?;
        if a <= 0.0 {
            return None;
        }
        b = line / a;
        f0 = (a * (1.0 + b)).sqrt();
    }
    // By loudness, as the fit is.
    let w: f64 = fitted.iter().map(|p| p.2).sum();
    let spread = (fitted
        .iter()
        .map(|&(n, hertz, w)| w * (1200.0 * (hertz / stretched(n, f0, b)).log2()).powi(2))
        .sum::<f64>()
        / w)
        .sqrt();
    Some(Stiffness {
        fundamental: f0,
        inharmonicity: b,
        spread_cents: spread,
        harmonics: fitted.len(),
    })
}

/// The stretches the noise is told over, in seconds from the onset.
const NOISE_AT: [(f64, f64); 6] = [
    (0.0, 0.03),
    (0.03, 0.1),
    (0.1, 0.3),
    (0.3, 1.0),
    (1.0, 3.0),
    (3.0, 10.0),
];

fn noise(frames: &[Frame], onset: f64) -> Vec<Noise> {
    let loudest = frames.iter().map(|f| f.power).fold(0.0, f64::max);
    NOISE_AT
        .iter()
        .filter_map(|&(from, to)| {
            let within: Vec<&Frame> = frames
                .iter()
                .filter(|f| {
                    f.ends_within
                        && (from..to).contains(&(f.time - onset))
                        && f.power > loudest * 1e-6
                })
                .collect();
            if within.is_empty() {
                return None;
            }
            let noise: f64 = within.iter().map(|f| f.noise).sum();
            let tone: f64 = within.iter().map(|f| f.power - f.noise).sum();
            let centroid = within.iter().map(|f| f.noise * f.noise_centroid).sum::<f64>()
                / noise.max(1e-30);
            Some(Noise {
                from,
                to,
                below_tone_db: 10.0 * (noise.max(1e-30) / tone.max(1e-30)).log10(),
                centroid,
            })
        })
        .collect()
}

/// Follows the partials of a sound.
pub fn partials(sound: &Sound, options: &Options) -> Partials {
    let mid = sound.mid();
    let rate = sound.rate;
    let pitch = analysis::pitch(&mid, rate, 0, mid.len())
        .filter(|p| p.hertz > 0.0 && p.periodicity > 0.8)
        .map(|p| p.hertz);
    let spacing = options.hertz.or(pitch).unwrap_or(100.0).max(10.0);
    // Six periods of the closest spacing: the window's main lobe, four bins either side, then
    // keeps two partials that far apart from running into each other.
    let window = ((6.0 * f64::from(rate) / spacing).round() as usize).clamp(256, 1 << 16);
    let hop = (window / 4).max(1);
    let frames = frames(&mid, rate, window, hop);
    let bin_hz = f64::from(rate) / window as f64;
    let gap = (0.25 * f64::from(rate) / hop as f64).ceil() as usize;
    let tracks = joined(tracks(&frames, spacing, bin_hz), spacing, bin_hz, gap);
    let mut all: Vec<Partial> = tracks
        .iter()
        .filter(|t| t.points.len() >= 4)
        .map(|t| partial(t, &frames))
        .collect();
    let loudest = all.iter().map(|p| p.peak_db).fold(f64::NEG_INFINITY, f64::max);
    for p in &mut all {
        p.peak_db -= loudest;
    }
    all.retain(|p| p.peak_db > -80.0);
    let found = all.len();
    let fit = pitch.and_then(|pitch| stiffness(&all, pitch));
    all.sort_by(|a, b| b.peak_db.total_cmp(&a.peak_db));
    all.truncate(options.count);
    all.sort_by(|a, b| a.hertz.total_cmp(&b.hertz));
    match &fit {
        Some(fit) => {
            for p in &mut all {
                let n = nearest(p.hertz, fit.fundamental, fit.inharmonicity);
                let off = 1200.0 * (p.hertz / stretched(n, fit.fundamental, fit.inharmonicity)).log2();
                if off.abs() < 50.0 {
                    p.harmonic = Some(n);
                    p.cents_from_harmonic =
                        Some(1200.0 * (p.hertz / (f64::from(n) * fit.fundamental)).log2());
                }
            }
        }
        None => {
            if let Some(lowest) = all.iter().find(|p| p.peak_db > -20.0).map(|p| p.hertz) {
                for p in &mut all {
                    p.ratio = Some(p.hertz / lowest);
                }
            }
        }
    }
    let onset = analysis::onset(sound) as f64 / f64::from(rate);
    Partials {
        window,
        hop,
        rate,
        found,
        partials: all,
        fit,
        noise: noise(&frames, onset),
    }
}

fn seconds(value: f64) -> String {
    if value.is_infinite() {
        "does not fall".into()
    } else if value >= 10.0 {
        format!("{value:.0} s")
    } else if value >= 1.0 {
        format!("{value:.1} s")
    } else {
        format!("{value:.2} s")
    }
}

fn signed(value: f64, digits: usize) -> String {
    let text = format!("{value:+.digits$}");
    if text.trim_start_matches(['+', '-']).chars().all(|c| c == '0' || c == '.') {
        format!("{:.digits$}", 0.0)
    } else {
        text
    }
}

/// The partials as a tree: the frames, the series, each partial, and the noise beside them.
pub fn said(found: &Partials) -> Vec<Said> {
    let rate = f64::from(found.rate);
    let mut said = vec![Said::leaf(format!(
        "frames of {} samples ({:.0} ms) every {} ({:.0} ms), parting partials {:.0} Hz apart",
        found.window,
        found.window as f64 / rate * 1000.0,
        found.hop,
        found.hop as f64 / rate * 1000.0,
        6.0 * rate / found.window as f64,
    ))];
    match &found.fit {
        Some(fit) => {
            let sharp = |n: f64| 1200.0 * stretch(n, fit.inharmonicity).log2();
            if fit.inharmonicity.abs() < 1e-6 {
                said.push(Said::leaf(format!(
                    "fundamental {:.2} Hz; harmonic, {} harmonics within {:.1} cents of whole multiples",
                    fit.fundamental, fit.harmonics, fit.spread_cents
                )));
            } else {
                said.push(Said::leaf(format!(
                    "fundamental {:.2} Hz; stretched as a stiff string, inharmonicity B {:.3e}: the 10th harmonic {} cents sharp, the 20th {}; {} harmonics within {:.1} cents of the fit",
                    fit.fundamental,
                    fit.inharmonicity,
                    signed(sharp(10.0), 1),
                    signed(sharp(20.0), 1),
                    fit.harmonics,
                    fit.spread_cents
                )));
            }
        }
        None => said.push(Said::leaf(
            "no harmonic series found; each partial is given as a ratio to the lowest loud one",
        )),
    }
    let each = found
        .partials
        .iter()
        .enumerate()
        .map(|(number, p)| {
            let which = match (p.harmonic, p.cents_from_harmonic, p.ratio) {
                (Some(n), Some(cents), _) => format!(", harmonic {n} ({} cents)", signed(cents, 1)),
                (_, _, Some(ratio)) => format!(", ratio {ratio:.3}"),
                _ => String::new(),
            };
            let falls = match (p.early_fall, p.late_fall) {
                (Some(early), Some(late)) => {
                    format!("falls 60 dB in {} early, {} after", seconds(early), seconds(late))
                }
                (Some(early), None) => format!("falls 60 dB in {}", seconds(early)),
                _ => "too short to tell its fall".into(),
            };
            Said::leaf(format!(
                "partial {}, {:.1} Hz{which}: {:.3} s to {:.3} s, peak {:.1} dB at {:.3} s; {falls}; drift {} cents",
                number + 1,
                p.hertz,
                p.start,
                p.end,
                p.peak_db,
                p.peak_at,
                signed(p.drift_cents, 1),
            ))
        })
        .collect();
    said.push(Said::branch(
        format!(
            "{} of {} partials, the loudest, from the lowest up",
            found.partials.len(),
            found.found
        ),
        each,
    ));
    if !found.noise.is_empty() {
        said.push(Said::branch(
            "noise, from the onset",
            found
                .noise
                .iter()
                .map(|n| {
                    Said::leaf(format!(
                        "{} to {} ms, {:.1} dB from the partials, centred at {:.0} Hz",
                        (n.from * 1000.0).round(),
                        (n.to * 1000.0).round(),
                        n.below_tone_db,
                        n.centroid
                    ))
                })
                .collect(),
        ));
    }
    said
}

/// Follows a sound's partials and says them, after whatever was said before.
pub fn tell(sound: &Sound, options: &Options, mut before: Vec<Said>) -> Result<(), String> {
    let found = partials(sound, options);
    before.extend(said(&found));
    crate::said::emit(options.json, options.tree, &found, &before)
}

pub fn partials_file(path: &Path, options: &Options) -> Result<(), String> {
    tell(&Sound::read(path)?, options, Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn options() -> Options {
        Options {
            count: 64,
            hertz: None,
            json: false,
            tree: false,
        }
    }

    fn mono(samples: Vec<f32>) -> Sound {
        Sound {
            rate: RATE,
            right: samples.clone(),
            left: samples,
        }
    }

    /// Sines of frequency, amplitude, and seconds to fall 60 dB, over `seconds`.
    fn sines(parts: &[(f64, f64, f64)], seconds: f64) -> Vec<f32> {
        let length = (seconds * f64::from(RATE)) as usize;
        (0..length)
            .map(|i| {
                let t = i as f64 / f64::from(RATE);
                parts
                    .iter()
                    .map(|&(hertz, amplitude, fall)| {
                        amplitude * 10f64.powf(-3.0 * t / fall) * (std::f64::consts::TAU * hertz * t).sin()
                    })
                    .sum::<f64>() as f32
            })
            .collect()
    }

    fn near(found: f64, wanted: f64, share: f64) -> bool {
        (found - wanted).abs() <= wanted.abs() * share
    }

    #[test]
    fn each_partial_falls_as_it_was_made_to() {
        let parts = [(200.0, 0.5, 1.0), (400.0, 0.25, 0.5), (600.0, 0.125, 0.25)];
        let found = partials(&mono(sines(&parts, 2.0)), &options());
        assert_eq!(found.partials.len(), 3, "{:?}", found.partials);
        for (partial, &(hertz, amplitude, fall)) in found.partials.iter().zip(&parts) {
            assert!((partial.hertz - hertz).abs() < 0.5, "{partial:?}");
            let early = partial.early_fall.unwrap();
            assert!(near(early, fall, 0.1), "{hertz} Hz falls in {early} s, not {fall}");
            // At the first frame wholly within the sound, each fallen by then as it falls, from
            // the first's level then.
            let t = partial.peak_at;
            let peak = 20.0 * (amplitude / 0.5f64).log10() - 60.0 * t / fall + 60.0 * t / 1.0;
            assert!((partial.peak_db - peak).abs() < 0.3, "{partial:?} against {peak}");
        }
        let fit = found.fit.expect("a harmonic series");
        assert!((fit.fundamental - 200.0).abs() < 0.1 && fit.inharmonicity.abs() < 1e-5, "{fit:?}");
        assert_eq!(found.partials.iter().map(|p| p.harmonic).collect::<Vec<_>>(), [Some(1), Some(2), Some(3)]);
    }

    #[test]
    fn a_stiff_strings_inharmonicity_is_found() {
        let (f0, b) = (110.0, 4e-4);
        let parts: Vec<(f64, f64, f64)> = (1..=15)
            .map(|n| (stretched(n, f0, b), 0.3 / f64::from(n), 1e9))
            .collect();
        let found = partials(&mono(sines(&parts, 1.5)), &options());
        let fit = found.fit.expect("a stiff string");
        assert!((fit.fundamental - f0).abs() < 0.05, "{fit:?}");
        assert!(near(fit.inharmonicity, b, 0.05), "{fit:?}");
        let tenth = found.partials.iter().find(|p| p.harmonic == Some(10)).unwrap();
        // sqrt((1 + 0.04) / (1 + 0.0004)) is 33.6 cents.
        assert!((tenth.cents_from_harmonic.unwrap() - 33.6).abs() < 1.0, "{tenth:?}");
    }

    #[test]
    fn noise_beside_a_tone_is_measured() {
        // A sine of power 0.125 and noise of a hundredth of it: 20 dB below.
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut uniform = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
        };
        // Uniform from -a to a has power a^2 / 3.
        let a = (0.125 * 0.01 * 3.0f64).sqrt();
        let samples: Vec<f32> = sines(&[(440.0, 0.5, 1e9)], 2.0)
            .into_iter()
            .map(|s| (f64::from(s) + a * uniform()) as f32)
            .collect();
        let found = partials(&mono(samples), &options());
        let later = found.noise.iter().find(|n| n.from == 0.3).unwrap();
        assert!((later.below_tone_db + 20.0).abs() < 1.5, "{:?}", found.noise);
        // White noise's centroid is half of half the rate.
        assert!(near(later.centroid, 12_000.0, 0.1), "{:?}", found.noise);
    }

    #[test]
    fn a_falling_stiff_tone_leaves_next_to_no_noise() {
        // What the noise measure takes for noise should be only noise: a stiff string's partials,
        // each falling at its own rate, leave little.
        let (f0, b) = (65.4, 3e-4);
        let parts: Vec<(f64, f64, f64)> = (1..=20)
            .map(|n| (stretched(n, f0, b), 0.3 / f64::from(n), 4.0 / f64::from(n).sqrt()))
            .collect();
        let found = partials(&mono(sines(&parts, 3.0)), &options());
        for noise in found.noise.iter().filter(|n| n.from >= 0.03) {
            assert!(noise.below_tone_db < -50.0, "{:?}", found.noise);
        }
        let fit = found.fit.expect("a stiff string");
        assert!(near(fit.inharmonicity, b, 0.05) && (fit.fundamental - f0).abs() < 0.05, "{fit:?}");
        assert!(found.partials.iter().all(|p| p.harmonic.is_some()), "{:?}", found.partials);
    }

    #[test]
    fn a_beating_partial_is_one_partial() {
        // Two sines 1 Hz apart: a partial of 440.5 Hz that is gone every second.
        let found = partials(&mono(sines(&[(440.0, 0.25, 1e9), (441.0, 0.25, 1e9)], 4.0)), &options());
        assert_eq!(found.partials.len(), 1, "{:?}", found.partials);
    }

    #[test]
    fn a_rising_partial_is_said_to_drift() {
        let length = 2 * RATE as usize;
        let mut phase = 0.0f64;
        let samples: Vec<f32> = (0..length)
            .map(|i| {
                let t = i as f64 / f64::from(RATE);
                let hertz = 440.0 * 2f64.powf(20.0 * (t / 2.0) / 1200.0);
                phase += std::f64::consts::TAU * hertz / f64::from(RATE);
                (0.5 * phase.sin()) as f32
            })
            .collect();
        let found = partials(&mono(samples), &options());
        assert_eq!(found.partials.len(), 1, "{:?}", found.partials);
        let drift = found.partials[0].drift_cents;
        assert!((drift - 20.0).abs() < 2.0, "{drift}");
        assert_eq!(found.partials[0].early_fall, Some(f64::INFINITY));
    }

    #[test]
    fn a_bells_partials_are_ratios() {
        // Not a harmonic series: the ratios of a struck bar's first three modes.
        let parts = [(300.0, 0.5, 2.0), (300.0 * 2.756, 0.3, 1.0), (300.0 * 5.404, 0.2, 0.5)];
        let found = partials(&mono(sines(&parts, 2.0)), &options());
        assert!(found.fit.is_none());
        let ratios: Vec<f64> = found.partials.iter().map(|p| p.ratio.unwrap()).collect();
        assert!(near(ratios[1], 2.756, 0.002) && near(ratios[2], 5.404, 0.002), "{ratios:?}");
    }
}

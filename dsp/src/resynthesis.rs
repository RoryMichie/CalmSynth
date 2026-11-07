//! Resynthesis: a recording analysed into partials, sines each with a frequency, a level, and a
//! place between left and right, joined from one moment to the next into tracks (McAulay and
//! Quatieri's sinusoidal model, with Fitz and Haken's reassignment, as Loris has it). Made off the
//! audio thread, once for a recording, and read as it plays (docs/engine/partials.md, section
//! 10.10).
//!
//! # Bands
//!
//! The spectrum is cut into bands, each looked at through a window of its own: the longer the
//! window, the finer it tells frequencies apart and the more it smears in time. Two sines are told
//! apart under a Hann window of T seconds about 2 / T Hz apart, whatever else is done. Either:
//!
//! * **four bands,** 170 ms below 200 Hz, 85 ms to 800, 43 ms to 3200, and 21 ms above; or
//! * **octaves,** a band an octave wide from 40 Hz up, the lowest from 0, each window so many
//!   cycles of its band's lowest frequency (of 20 Hz for the lowest band): a constant-Q analysis,
//!   at c cycles resolving about the first c / 2 harmonics of a note, as the ear's own filters are
//!   about constant-Q above 500 Hz.
//!
//! Windows are powers of two, from 64 samples to 65,536. Each band moves at its own hop, an eighth
//! of its window, and is joined into tracks by itself; a track's number is the analysis's own,
//! the bands' numbered one after another.
//!
//! # Peaks
//!
//! Left and right are transformed together, left the real part and right the imaginary, and told
//! apart by the transform's symmetry: X_left(k) = (Z(k) + conj Z(N - k)) / 2, X_right(k) =
//! (Z(k) - conj Z(N - k)) / 2i. A peak is a bin louder, both sides' power together, than both
//! its neighbours. Each is reassigned (Auger and Flandrin): the same frame through the window's
//! derivative and through the window times time say where its energy truly lies,
//!
//! ```text
//! frequency = bin - Im(X_dh / X_h) N / 2 pi        in bins
//! time      = centre + Re(X_th / X_h)               in samples
//! ```
//!
//! each side's weighed by its power. Its level is its bin over what Hann's window hears of a sine
//! d bins off, 4 |X(k)| / (N H(d)) with H(d) = sinc(d) / (1 - d^2); its amplitude the louder side
//! and its pan the balance the render undoes, right / left - 1 where left is louder and
//! 1 - left / right otherwise.
//!
//! A peak's time says whether it belongs to its moment. Energy more than half a hop ahead of it is
//! an attack the window sees coming, and the peak is dropped: so a partial begins where its
//! attack is and not half a long window before. Energy behind it is a decay, and the peak is kept,
//! its time held to half a hop. Each peak keeps its time, and playing reads a track between its
//! peaks at their times.
//!
//! A peak is kept above -100 dB, within the floor of the loudest peak of any band about its time
//! (within 20 ms), and not within six bins of one 30 dB louder in its band: Hann's sidelobes, -31
//! dB at 2.5 bins and falling. At most [`MOST_PEAKS`] are kept at a band's moment, the loudest.
//!
//! # Tracks
//!
//! In each band, peaks are joined moment by moment, the loudest first, each to the nearest of the
//! tracks heard at the moment before or lost within the two before that, not yet joined, within
//! three quarters of a bin or 1.5 percent, the larger. A peak joined to none begins a track. A
//! track found again after a moment or two lost has the gap filled, its frequency moving evenly in
//! pitch and its level in a line.
//!
//! # Onsets
//!
//! Attacks are found by spectral flux: frames of 1024 samples every 256, the rise of each bin's
//! log level summed, an onset where that is a peak above 1.5 times the median about it, the sound's
//! power rising by a fifth over two frames (an ending splatters into the highs too, but falls),
//! and at least 50 ms after the one before.
//!
//! The work is spread over as many threads as the machine has less five, so the analysis leaves
//! room for a screen reader; the result is the same whatever the threads.

use std::f64::consts::TAU;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::fft::{Complex, ComplexFft, Direction};

/// The most peaks kept at a band's moment: as many as a render may hold.
pub const MOST_PEAKS: usize = 8192;

/// The four bands, each its lowest frequency and its window's length in seconds.
const FOUR: [(f32, f64); 4] = [(0.0, 0.170), (200.0, 0.085), (800.0, 0.043), (3200.0, 0.021)];

/// Windows' lengths, as powers of two.
const SHORTEST_BITS: u32 = 6;
const LONGEST_BITS: u32 = 16;

/// The quietest a peak may be, as an amplitude: -100 dB.
const QUIETEST: f32 = 1e-5;

/// A sidelobe: within so many bins of a peak louder by so many dB.
const SIDELOBE_BINS: f32 = 6.0;
const SIDELOBE_DB: f32 = 30.0;

/// How far a track may move from one moment to the next: so much of a bin, or so much of its
/// frequency, the larger; and how many moments it may be lost and found again.
const JOIN_BINS: f32 = 0.75;
const JOIN_SHARE: f32 = 0.015;
const GAP: usize = 2;

/// How the floor finds the loudest about a peak: in steps of so many seconds, so many each side.
const LOUDEST_STEP: f64 = 0.005;
const LOUDEST_REACH: usize = 4;

/// How the bands are cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout {
    Four,
    /// Octaves, each window so many cycles of its band's lowest frequency.
    Octaves { cycles: f64 },
}

/// What an analysis is made with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// How far below the loudest about its time a peak is kept, in dB.
    pub floor: f32,
    pub layout: Layout,
}

impl Default for Settings {
    fn default() -> Self {
        Self { floor: 80.0, layout: Layout::Four }
    }
}

/// One band's peaks, moment by moment, each moment's in the order of their tracks.
#[derive(Clone, Debug, Default)]
pub struct Band {
    /// Seconds from one moment to the next; moment k is about k hops in.
    pub hop: f64,
    pub lowest: f32,
    /// Its window, in samples of the recording.
    pub window: usize,
    starts: Vec<u32>,
    pub track: Vec<u32>,
    pub frequency: Vec<f32>,
    pub amplitude: Vec<f32>,
    pub pan: Vec<f32>,
    /// How far each peak's energy lies from its moment, in seconds.
    pub offset: Vec<f32>,
    /// The most peaks at any moment.
    pub most_peaks: usize,
}

/// One moment's peaks in a band, in the order of their tracks.
#[derive(Clone, Copy, Debug)]
pub struct Moment<'a> {
    pub track: &'a [u32],
    pub frequency: &'a [f32],
    pub amplitude: &'a [f32],
    pub pan: &'a [f32],
    pub offset: &'a [f32],
}

impl Moment<'_> {
    pub fn len(&self) -> usize {
        self.track.len()
    }

    pub fn is_empty(&self) -> bool {
        self.track.is_empty()
    }
}

impl Band {
    /// How many moments it has.
    pub fn moments(&self) -> usize {
        self.starts.len().saturating_sub(1)
    }

    /// Moment `k`'s peaks; none outside.
    pub fn at(&self, k: isize) -> Moment<'_> {
        if k < 0 || k as usize + 1 >= self.starts.len() {
            return Moment { track: &[], frequency: &[], amplitude: &[], pan: &[], offset: &[] };
        }
        let k = k as usize;
        let range = self.starts[k] as usize..self.starts[k + 1] as usize;
        Moment {
            track: &self.track[range.clone()],
            frequency: &self.frequency[range.clone()],
            amplitude: &self.amplitude[range.clone()],
            pan: &self.pan[range.clone()],
            offset: &self.offset[range],
        }
    }

    fn memory(&self) -> usize {
        self.starts.len() * 4 + self.track.len() * 20
    }
}

/// A recording analysed: its bands, one after another, their tracks numbered so; and its onsets.
#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub bands: Vec<Band>,
    /// How many tracks there are, in every band.
    pub tracks: u32,
    /// The recording's length, in seconds.
    pub seconds: f64,
    /// Where attacks begin, in seconds, rising.
    pub onsets: Vec<f64>,
}

/// A peak as found, before it is joined.
#[derive(Clone, Copy, Debug)]
struct Peak {
    frequency: f32,
    left: f32,
    right: f32,
    /// In seconds from its moment.
    offset: f32,
    /// The width of a bin of its band, in hertz.
    bin: f32,
}

impl Peak {
    fn amplitude(&self) -> f32 {
        self.left.max(self.right)
    }

    fn pan(&self) -> f32 {
        let amplitude = self.amplitude();
        if amplitude <= 0.0 {
            0.0
        } else if self.left >= self.right {
            self.right / self.left - 1.0
        } else {
            1.0 - self.left / self.right
        }
    }
}

/// A band's cut: its lowest and highest frequency, and its window in samples.
#[derive(Clone, Copy, Debug)]
struct Cut {
    lowest: f32,
    highest: f32,
    window: usize,
}

fn cuts(layout: Layout, rate: f64) -> Vec<Cut> {
    let power = |samples: f64| 1usize << (samples.log2().round() as u32).clamp(SHORTEST_BITS, LONGEST_BITS);
    match layout {
        Layout::Four => FOUR
            .iter()
            .enumerate()
            .map(|(at, &(lowest, seconds))| Cut {
                lowest,
                highest: FOUR.get(at + 1).map_or(f32::INFINITY, |b| b.0),
                window: power(rate * seconds),
            })
            .collect(),
        Layout::Octaves { cycles } => {
            let nyquist = (rate / 2.0) as f32;
            let mut cuts = Vec::new();
            let mut lowest = 0.0f32;
            let mut next = 40.0f32;
            loop {
                let last = next >= nyquist;
                let seen = f64::from(lowest.max(20.0));
                // The least power of two holding the cycles.
                let window = 1usize << ((rate * cycles / seen).log2().ceil() as u32).clamp(SHORTEST_BITS, LONGEST_BITS);
                cuts.push(Cut { lowest, highest: if last { f32::INFINITY } else { next }, window });
                if last {
                    break cuts;
                }
                lowest = next;
                next *= 2.0;
            }
        }
    }
}

impl Analysis {
    /// Bytes it holds.
    pub fn memory(&self) -> usize {
        self.bands.iter().map(Band::memory).sum::<usize>() + self.onsets.len() * 8
    }

    /// The most tracks heard at once in four moments of every band: what playing it sets aside.
    pub fn most_heard(&self) -> usize {
        self.bands.iter().map(|band| 4 * band.most_peaks).sum::<usize>().max(1)
    }

    /// A recording of one channel or two, at `rate`, analysed.
    pub fn of(channels: &[&[f32]], rate: f64, settings: &Settings) -> Self {
        let frames = channels.first().map_or(0, |c| c.len());
        let (left, right) = match channels {
            [] => (&[][..], &[][..]),
            [mono] => (*mono, *mono),
            [left, right, ..] => (*left, *right),
        };
        let cuts = cuts(settings.layout, rate);
        let hops: Vec<usize> = cuts.iter().map(|cut| (cut.window / 8).max(1)).collect();
        let moments: Vec<usize> = hops.iter().map(|&hop| frames.div_ceil(hop) + 1).collect();

        // Every band's moments, in pieces, taken by the threads as they come free.
        const PIECE: usize = 256;
        let tasks: Vec<(usize, usize)> =
            (0..cuts.len()).flat_map(|band| (0..moments[band].div_ceil(PIECE)).map(move |piece| (band, piece))).collect();
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).saturating_sub(5).max(1).min(tasks.len().max(1));
        let next = AtomicUsize::new(0);
        let mut found: Vec<Vec<Vec<Peak>>> = moments.iter().map(|&m| vec![Vec::new(); m]).collect();
        std::thread::scope(|scope| {
            let workers: Vec<_> = (0..threads)
                .map(|_| {
                    let (cuts, hops, moments, tasks, next) = (&cuts, &hops, &moments, &tasks, &next);
                    scope.spawn(move || {
                        let mut lookers: Vec<Option<Looker>> = (0..cuts.len()).map(|_| None).collect();
                        let mut done = Vec::new();
                        loop {
                            let task = next.fetch_add(1, Ordering::Relaxed);
                            let Some(&(band, piece)) = tasks.get(task) else { break };
                            let looker = lookers[band].get_or_insert_with(|| Looker::new(cuts[band], rate));
                            let range = piece * PIECE..((piece + 1) * PIECE).min(moments[band]);
                            let peaks: Vec<Vec<Peak>> =
                                range.clone().map(|k| looker.peaks(left, right, k * hops[band], hops[band])).collect();
                            done.push((band, range.start, peaks));
                        }
                        done
                    })
                })
                .collect();
            for worker in workers {
                for (band, start, peaks) in worker.join().expect("an analysis thread finishes") {
                    for (at, moment) in peaks.into_iter().enumerate() {
                        found[band][start + at] = moment;
                    }
                }
            }
        });

        // The floor: the loudest of any band about each time.
        let steps = (frames as f64 / rate / LOUDEST_STEP).ceil() as usize + 2;
        let mut loudest = vec![0.0f32; steps];
        for (band, moments) in found.iter().enumerate() {
            for (k, peaks) in moments.iter().enumerate() {
                let step = ((k * hops[band]) as f64 / rate / LOUDEST_STEP) as usize;
                let most = peaks.iter().map(Peak::amplitude).fold(0.0, f32::max);
                if let Some(at) = loudest.get_mut(step) {
                    *at = at.max(most);
                }
            }
        }
        let about: Vec<f32> = (0..steps)
            .map(|step| {
                let (from, to) = (step.saturating_sub(LOUDEST_REACH), (step + LOUDEST_REACH + 1).min(steps));
                loudest[from..to].iter().copied().fold(0.0, f32::max)
            })
            .collect();
        let floor = 10f32.powf(-settings.floor.abs() / 20.0);
        for (band, moments) in found.iter_mut().enumerate() {
            for (k, peaks) in moments.iter_mut().enumerate() {
                let step = ((k * hops[band]) as f64 / rate / LOUDEST_STEP) as usize;
                let least = (about.get(step).copied().unwrap_or(0.0) * floor).max(QUIETEST);
                peaks.retain(|p| p.amplitude() >= least);
            }
        }

        let mut analysis = Analysis { seconds: frames as f64 / rate, ..Analysis::default() };
        for (band, moments) in found.iter().enumerate() {
            let mut joined = join(moments, analysis.tracks);
            joined.hop = hops[band] as f64 / rate;
            joined.lowest = cuts[band].lowest;
            joined.window = cuts[band].window;
            analysis.tracks += joined_tracks(&joined, analysis.tracks);
            analysis.bands.push(joined);
        }
        let mono: Vec<f32> = left.iter().zip(right).map(|(l, r)| 0.5 * (l + r)).collect();
        analysis.onsets = onsets(&mono, rate);
        analysis
    }
}

/// How many tracks a band joined from `first` has.
fn joined_tracks(band: &Band, first: u32) -> u32 {
    band.track.iter().map(|&t| t + 1 - first).max().unwrap_or(0)
}

/// What looks at the recording about one moment through one band's window: the window, its
/// derivative, and it times time, each with a transform.
struct Looker {
    cut: Cut,
    rate: f64,
    fft: ComplexFft,
    windows: [Vec<f32>; 3],
    data: [Vec<Complex>; 3],
    /// Each side's spectrum through each window, to half the length, and both sides' power.
    sides: [[Vec<Complex>; 3]; 2],
    decibels: Vec<f32>,
}

impl Looker {
    fn new(cut: Cut, rate: f64) -> Self {
        let length = cut.window;
        let half = length / 2;
        let n = length as f64;
        let hann = |j: usize| 0.5 - 0.5 * (TAU * j as f64 / n).cos();
        let windows = [
            (0..length).map(|j| hann(j) as f32).collect(),
            // dh / dj, a sample at a time.
            (0..length).map(|j| (std::f64::consts::PI / n * (TAU * j as f64 / n).sin()) as f32).collect(),
            // (j - N/2) h(j), in samples from the centre.
            (0..length).map(|j| ((j as f64 - n / 2.0) * hann(j)) as f32).collect(),
        ];
        let spectrum = || vec![Complex::ZERO; half + 1];
        Self {
            cut,
            rate,
            fft: ComplexFft::new(length.trailing_zeros(), Direction::Forward),
            windows,
            data: std::array::from_fn(|_| vec![Complex::ZERO; length]),
            sides: std::array::from_fn(|_| std::array::from_fn(|_| spectrum())),
            decibels: vec![0.0; half + 1],
        }
    }

    /// The peaks of the moment centred on frame `centre`, in rising frequency, `hop` samples from
    /// the next.
    fn peaks(&mut self, left: &[f32], right: &[f32], centre: usize, hop: usize) -> Vec<Peak> {
        let length = self.cut.window;
        let half = length / 2;
        let start = centre as isize - half as isize;
        for (data, window) in self.data.iter_mut().zip(&self.windows) {
            for (j, value) in data.iter_mut().enumerate() {
                let at = start + j as isize;
                let (l, r) = if at >= 0 && (at as usize) < left.len() { (left[at as usize], right[at as usize]) } else { (0.0, 0.0) };
                *value = Complex::new(l * window[j], r * window[j]);
            }
            self.fft.run(data);
        }
        for w in 0..3 {
            let data = &self.data[w];
            for k in 0..=half {
                let z = data[k];
                let mirror = data[(length - k) % length].conj();
                let d = z - mirror;
                self.sides[0][w][k] = (z + mirror).scale(0.5);
                // (z - mirror) / 2i: divided by i is turned back a quarter.
                self.sides[1][w][k] = Complex::new(d.im, -d.re).scale(0.5);
            }
        }
        for k in 0..=half {
            let power = |c: Complex| c.re * c.re + c.im * c.im;
            self.decibels[k] = 10.0 * (power(self.sides[0][0][k]) + power(self.sides[1][0][k]) + 1e-30).log10();
        }
        let bin = (self.rate / length as f64) as f32;
        let scale = 4.0 / length as f32;
        let ahead = (0.5 * hop as f64 / self.rate) as f32;
        let first = ((self.cut.lowest / bin).floor() as usize).max(1);
        let last = ((self.cut.highest / bin).ceil() as usize).min(half - 1);
        let mut peaks = Vec::new();
        for k in first..=last {
            let (a, b, c) = (self.decibels[k - 1], self.decibels[k], self.decibels[k + 1]);
            if !(b > a && b >= c) {
                continue;
            }
            // Reassigned, each side weighed by its power.
            let (mut shift, mut time, mut weight) = (0.0f64, 0.0f64, 0.0f64);
            for side in &self.sides {
                let h = side[0][k];
                let power = f64::from(h.re * h.re + h.im * h.im);
                if power <= 1e-30 {
                    continue;
                }
                let over = |x: Complex| {
                    // x / h = x conj(h) / |h|^2
                    let (re, im) = (
                        f64::from(x.re) * f64::from(h.re) + f64::from(x.im) * f64::from(h.im),
                        f64::from(x.im) * f64::from(h.re) - f64::from(x.re) * f64::from(h.im),
                    );
                    (re / power, im / power)
                };
                shift += power * (-over(side[1][k]).1 * length as f64 / TAU);
                time += power * over(side[2][k]).0;
                weight += power;
            }
            if weight <= 0.0 {
                continue;
            }
            let shift = (shift / weight).clamp(-1.0, 1.0) as f32;
            let offset = (time / weight / self.rate) as f32;
            if offset > ahead {
                continue;
            }
            let frequency = (k as f32 + shift) * bin;
            if frequency < self.cut.lowest || frequency >= self.cut.highest || frequency <= 0.0 {
                continue;
            }
            // The bin is `shift` from the sine, where Hann's window hears it at sinc(d) / (1 - d^2).
            let heard = if shift.abs() < 1e-6 {
                1.0
            } else {
                let d = std::f32::consts::PI * shift;
                d.sin() / d / (1.0 - shift * shift)
            };
            let level = |side: usize| self.sides[side][0][k].abs() * scale / heard;
            peaks.push(Peak { frequency, left: level(0), right: level(1), offset: offset.max(-ahead), bin });
        }
        // Sidelobes: a peak with one within a few bins far louder than it.
        let louder = 10f32.powf(SIDELOBE_DB / 20.0);
        let kept: Vec<bool> = (0..peaks.len())
            .map(|at| {
                let p = peaks[at];
                let reach = SIDELOBE_BINS * p.bin;
                let near = |q: &Peak| (q.frequency - p.frequency).abs() <= reach && q.amplitude() > louder * p.amplitude();
                !peaks[..at].iter().rev().take_while(|q| p.frequency - q.frequency <= reach).any(near)
                    && !peaks[at + 1..].iter().take_while(|q| q.frequency - p.frequency <= reach).any(near)
            })
            .collect();
        let mut at = 0;
        peaks.retain(|_| {
            at += 1;
            kept[at - 1]
        });
        if peaks.len() > MOST_PEAKS {
            peaks.sort_by(|a, b| b.amplitude().total_cmp(&a.amplitude()));
            peaks.truncate(MOST_PEAKS);
            peaks.sort_by(|a, b| a.frequency.total_cmp(&b.frequency));
        }
        peaks
    }
}

/// A peak of a track as kept, before its moment is put in the order of its tracks.
#[derive(Clone, Copy, Debug)]
struct Kept {
    track: u32,
    frequency: f32,
    amplitude: f32,
    pan: f32,
    offset: f32,
}

/// A track that may yet be joined: where it was last, and how many moments ago.
#[derive(Clone, Copy, Debug)]
struct Open {
    track: u32,
    last: Kept,
    moment: usize,
}

/// One band's moments joined into tracks, numbered from `first`.
fn join(found: &[Vec<Peak>], first: u32) -> Band {
    let mut moments: Vec<Vec<Kept>> = vec![Vec::new(); found.len()];
    let mut open: Vec<Open> = Vec::new();
    let mut next = first;
    let mut order: Vec<usize> = Vec::new();
    let mut claimed: Vec<bool> = Vec::new();
    for (k, peaks) in found.iter().enumerate() {
        // Tracks lost too long ago are let go; the rest, in rising frequency, may be joined.
        open.retain(|o| k - o.moment <= GAP + 1);
        open.sort_by(|a, b| a.last.frequency.total_cmp(&b.last.frequency));
        claimed.clear();
        claimed.resize(open.len(), false);
        order.clear();
        order.extend(0..peaks.len());
        order.sort_by(|&a, &b| peaks[b].amplitude().total_cmp(&peaks[a].amplitude()).then(a.cmp(&b)));
        let mut joined: Vec<(usize, Option<usize>)> = Vec::with_capacity(peaks.len());
        for &at in &order {
            let p = peaks[at];
            let reach = (JOIN_BINS * p.bin).max(JOIN_SHARE * p.frequency);
            let near = open.partition_point(|o| o.last.frequency < p.frequency);
            // The nearest unjoined, those heard last moment before any lost.
            let mut best: Option<(usize, f32, usize)> = None;
            let mut look = |j: usize| {
                let distance = (open[j].last.frequency - p.frequency).abs();
                if distance > reach {
                    return false;
                }
                let lost = k - open[j].moment;
                if !claimed[j] && best.is_none_or(|(l, d, _)| (lost, distance) < (l, d)) {
                    best = Some((lost, distance, j));
                }
                true
            };
            for j in near..open.len() {
                if !look(j) {
                    break;
                }
            }
            for j in (0..near).rev() {
                if !look(j) {
                    break;
                }
            }
            if let Some((_, _, j)) = best {
                claimed[j] = true;
            }
            joined.push((at, best.map(|(_, _, j)| j)));
        }
        let mut still: Vec<Open> = Vec::with_capacity(open.len() + peaks.len());
        for (at, j) in joined {
            let p = peaks[at];
            let track = match j {
                Some(j) => open[j].track,
                None => {
                    next += 1;
                    next - 1
                }
            };
            let kept = Kept { track, frequency: p.frequency, amplitude: p.amplitude(), pan: p.pan(), offset: p.offset };
            // A track found again after a gap has it filled.
            if let Some(j) = j {
                let (was, lost) = (open[j].last, k - open[j].moment);
                for g in 1..lost {
                    let share = g as f32 / lost as f32;
                    moments[open[j].moment + g].push(Kept {
                        track,
                        frequency: was.frequency * (kept.frequency / was.frequency).powf(share),
                        amplitude: was.amplitude + (kept.amplitude - was.amplitude) * share,
                        pan: was.pan + (kept.pan - was.pan) * share,
                        offset: 0.0,
                    });
                }
            }
            moments[k].push(kept);
            still.push(Open { track, last: kept, moment: k });
        }
        for (j, o) in open.iter().enumerate() {
            if !claimed[j] {
                still.push(*o);
            }
        }
        open = still;
    }
    let mut band = Band { starts: Vec::with_capacity(found.len() + 1), ..Band::default() };
    band.starts.push(0);
    for mut moment in moments {
        moment.sort_unstable_by_key(|kept| kept.track);
        band.most_peaks = band.most_peaks.max(moment.len());
        for kept in moment {
            band.track.push(kept.track);
            band.frequency.push(kept.frequency);
            band.amplitude.push(kept.amplitude);
            band.pan.push(kept.pan);
            band.offset.push(kept.offset);
        }
        band.starts.push(band.track.len() as u32);
    }
    band
}

/// Where attacks begin in `mono`, by spectral flux.
fn onsets(mono: &[f32], rate: f64) -> Vec<f64> {
    const LENGTH: usize = 1024;
    const HOP: usize = 256;
    let frames = mono.len().div_ceil(HOP);
    if frames < 3 {
        return Vec::new();
    }
    let fft = ComplexFft::new(LENGTH.trailing_zeros(), Direction::Forward);
    let window: Vec<f32> = (0..LENGTH).map(|j| (0.5 - 0.5 * (TAU * j as f64 / LENGTH as f64).cos()) as f32).collect();
    let mut data = vec![Complex::ZERO; LENGTH];
    let mut before = vec![0.0f32; LENGTH / 2];
    let mut flux = vec![0.0f32; frames];
    let mut energy = vec![0.0f32; frames];
    for k in 0..frames {
        for (j, value) in data.iter_mut().enumerate() {
            let at = (k * HOP + j) as isize - LENGTH as isize / 2;
            let x = if at >= 0 { mono.get(at as usize).copied().unwrap_or(0.0) } else { 0.0 };
            *value = Complex::new(x * window[j], 0.0);
        }
        fft.run(&mut data);
        let (mut sum, mut power) = (0.0, 0.0);
        for (bin, last) in before.iter_mut().enumerate() {
            let size = data[bin].abs();
            let level = (1.0 + 100.0 * size).ln();
            sum += (level - *last).max(0.0);
            *last = level;
            power += size * size;
        }
        flux[k] = sum;
        energy[k] = power;
    }
    // Peaks above 1.5 times the median about them, 50 ms or more apart.
    let reach = ((0.1 * rate) as usize / HOP).max(1);
    let apart = (0.05 * rate) as usize / HOP;
    let loudest = flux.iter().copied().fold(0.0, f32::max);
    let mut onsets = Vec::new();
    let mut last: Option<usize> = None;
    let mut sorted = Vec::with_capacity(2 * reach + 1);
    for k in 1..frames - 1 {
        if !(flux[k] > flux[k - 1] && flux[k] >= flux[k + 1]) {
            continue;
        }
        sorted.clear();
        sorted.extend_from_slice(&flux[k.saturating_sub(reach)..(k + reach + 1).min(frames)]);
        sorted.sort_by(f32::total_cmp);
        let median = sorted[sorted.len() / 2];
        // Where the sound is getting louder: an ending splatters into the highs too, but falls.
        let rising = energy[k] > 1.2 * energy[k.saturating_sub(2)];
        if rising && flux[k] > 1.5 * median + 0.05 * loudest && last.is_none_or(|l| k - l >= apart) {
            onsets.push((k * HOP) as f64 / rate);
            last = Some(k);
        }
    }
    onsets
}

#[cfg(test)]
mod tests {
    use super::{Analysis, Layout, Settings};

    const RATE: f64 = 48_000.0;

    fn sine(hertz: f64, amplitude: f32, seconds: f64) -> Vec<f32> {
        (0..(RATE * seconds) as usize)
            .map(|n| amplitude * (std::f64::consts::TAU * hertz * n as f64 / RATE).sin() as f32)
            .collect()
    }

    /// The peak nearest `hertz` at the moment nearest `seconds`: its frequency, amplitude, pan,
    /// track, and offset.
    fn near(analysis: &Analysis, hertz: f32, seconds: f64) -> (f32, f32, f32, u32, f32) {
        let mut best: Option<(f32, f32, f32, u32, f32)> = None;
        for band in &analysis.bands {
            let k = (seconds / band.hop).round() as isize;
            let moment = band.at(k);
            for i in 0..moment.len() {
                let p = (moment.frequency[i], moment.amplitude[i], moment.pan[i], moment.track[i], moment.offset[i]);
                if best.is_none_or(|b| (p.0 - hertz).abs() < (b.0 - hertz).abs()) {
                    best = Some(p);
                }
            }
        }
        best.expect("a peak")
    }

    fn settings(layout: Layout) -> Settings {
        Settings { floor: 80.0, layout }
    }

    #[test]
    fn a_sine_in_each_band_is_found_at_its_frequency_and_level() {
        for layout in [Layout::Four, Layout::Octaves { cycles: 10.0 }] {
            for hertz in [55.0, 440.0, 1500.0, 9000.0] {
                let wave = sine(hertz, 0.5, 1.0);
                let analysis = Analysis::of(&[&wave], RATE, &settings(layout));
                let (frequency, amplitude, pan, _, _) = near(&analysis, hertz as f32, 0.5);
                assert!((frequency / hertz as f32 - 1.0).abs() < 2e-4, "{frequency} for {hertz} in {layout:?}");
                assert!((amplitude - 0.5).abs() < 0.01, "{amplitude} for {hertz} in {layout:?}");
                assert!(pan.abs() < 1e-3);
                let peaks: usize = analysis.bands.iter().map(|b| b.at((0.5 / b.hop) as isize).len()).sum();
                assert_eq!(peaks, 1, "no sidelobes at {hertz} in {layout:?}");
            }
        }
    }

    #[test]
    fn a_sine_is_one_track_throughout() {
        let wave = sine(440.0, 0.5, 1.0);
        let analysis = Analysis::of(&[&wave], RATE, &Settings::default());
        let track = near(&analysis, 440.0, 0.5).3;
        for seconds in [0.2, 0.3, 0.4, 0.6, 0.7, 0.8] {
            assert_eq!(near(&analysis, 440.0, seconds).3, track, "at {seconds}");
        }
    }

    #[test]
    fn left_and_right_are_told_apart_as_a_pan() {
        let (a, b) = (sine(440.0, 0.5, 1.0), sine(1000.0, 0.4, 1.0));
        let left: Vec<f32> = a.iter().zip(&b).map(|(a, b)| a + b).collect();
        let right: Vec<f32> = a.iter().zip(&b).map(|(a, b)| 0.5 * a + b).collect();
        let analysis = Analysis::of(&[&left, &right], RATE, &Settings::default());
        let (_, amplitude, pan, _, _) = near(&analysis, 440.0, 0.5);
        assert!((amplitude - 0.5).abs() < 0.01 && (pan + 0.5).abs() < 0.01, "{amplitude} at {pan}");
        let (_, amplitude, pan, _, _) = near(&analysis, 1000.0, 0.5);
        assert!((amplitude - 0.4).abs() < 0.01 && pan.abs() < 0.01, "{amplitude} at {pan}");
    }

    #[test]
    fn a_bass_partial_begins_at_its_attack_not_half_a_window_before() {
        // A 60 Hz sine from half a second: its band's window is 170 ms, so without reassignment it
        // would be heard 85 ms early. No peak of it is kept at a moment more than half a hop
        // before the attack's time... and none with its energy placed before it.
        let mut wave = vec![0.0f32; 24_000];
        wave.extend(sine(60.0, 0.5, 0.5));
        let analysis = Analysis::of(&[&wave], RATE, &Settings::default());
        let band = &analysis.bands[0];
        for k in 0..band.moments() as isize {
            let moment = band.at(k);
            for i in 0..moment.len() {
                let heard = k as f64 * band.hop + f64::from(moment.offset[i]);
                assert!(heard >= 0.5 - 0.5 * band.hop - 1e-3, "a peak at {heard} s");
            }
        }
    }

    #[test]
    fn a_reassigned_time_says_where_energy_lies_in_the_window() {
        // A sine stopping at half a second: at moments just after, what is left of it in the
        // window lies behind them.
        let mut wave = sine(440.0, 0.5, 0.5);
        wave.extend(vec![0.0; 24_000]);
        let analysis = Analysis::of(&[&wave], RATE, &Settings::default());
        let band = &analysis.bands[1];
        let k = ((0.5 + 0.01) / band.hop).round() as isize;
        let moment = band.at(k);
        assert!(moment.len() == 1 && moment.offset[0] < 0.0, "{:?}", moment.offset);
    }

    #[test]
    fn onsets_are_found_where_notes_begin() {
        let mut wave = Vec::new();
        // Each note begins at once and fades out over 10 ms, as a note ends: a cut would click.
        for _ in 0..4 {
            wave.extend(vec![0.0f32; 12_000]);
            let mut note = sine(330.0, 0.5, 0.25);
            let length = note.len();
            for (n, x) in note[length - 480..].iter_mut().enumerate() {
                *x *= 1.0 - n as f32 / 480.0;
            }
            wave.extend(note);
        }
        let analysis = Analysis::of(&[&wave], RATE, &Settings::default());
        let expected = [0.25, 0.75, 1.25, 1.75];
        assert_eq!(analysis.onsets.len(), 4, "{:?}", analysis.onsets);
        for (found, expected) in analysis.onsets.iter().zip(expected) {
            assert!((found - expected).abs() < 0.012, "{found} for {expected}");
        }
    }
}

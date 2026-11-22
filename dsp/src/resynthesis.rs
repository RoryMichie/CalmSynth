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
//! A peak is a sine where the bins either side of it, within its main lobe, are reassigned to
//! within a bin of where it is (the sine test, a setting), or where it is below 200 Hz: a steady sine's are, to the same place, where the
//! maxima of noise scatter. Only a sine begins a track; one that is not may go on with a track
//! already sounding, as a sine's end, a fast decay, or a quick bend will not pass, but for no
//! more than eight moments running, about a window, so that no track wanders on through noise.
//! A peak that is not a sine and goes on with no track is the noise's, and so is every peak of a
//! track with fewer than three that are sines, or lasting less than a window and a half, twelve
//! moments: noise's maxima pass for sines now and then, but as the windows overlap seven eighths
//! a maximum of noise lasts about a window, and a partial longer. Below 200 Hz every track is a
//! partial.
//!
//! No test tells a dense or rough recording's partials from its noise: on a full mix, the tracks
//! that pass are as rough, their frequencies' second differences from moment to moment, as those
//! a track hopping among white noise's maxima makes. So the sine test is a setting: strict, more
//! is noise, played by the noise's partials; loose, more is partials, noise as short sines. At one
//! bin, unless set, a full mix's spectrum is nearest the recording's, by the mean difference bin by
//! bin (render/examples/resynthesis_ab.rs); white noise is then some 40 percent short partials.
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
//! # Bins
//!
//! With bins on, nothing is picked: every bin of every band is a partial, each side's its own,
//! at its reassigned frequency, its level 2 |X(k)| / N, its phase at its moment, as a codec keeps
//! every coefficient. The inverse transform at the window's centre, where Hann's window is 1, is
//! (1 / N) times the sum of every bin's X(k) (-1)^k, so the sines of the bins at their phases
//! add there to the recording itself: a sine's main lobe of three bins and its sidelobes, and
//! noise's every bin, all. Two bands cross over each side of their edge by a sixth of an octave,
//! the lower's share of a bin falling as the upper's rises, so that the two add to 1 and a sine
//! on the edge, heard by both, is whole. A track is a bin and a side; there is no joining and no
//! noise, which is in the bins.
//!
//! # Phases
//!
//! Each peak keeps its phase at its moment, in cycles of a sine, from its louder side: a window
//! centred on its moment hears a sine's phase there as arg X(k) + pi k, a cosine's, a quarter
//! cycle from a sine's. Its phase at its own time is that plus its frequency times its offset.
//!
//! # Noise
//!
//! What the peaks leave is noise, measured in the spectrum rather than by taking the partials from
//! the recording, which would need their phases exact everywhere. From each window's spectrum,
//! each side's, every peak kept or dropped as an attack ahead is taken as its own bin k0 says the
//! bins about it are, X(k0) (-1)^(k - k0) W(k - f) / W(k0 - f) within eight bins, W Hann's
//! kernel, sinc(d) / (1 - d^2); the power left is summed into the critical bands it falls in, 40 bands each an ERB wide (Glasberg and
//! Moore, ERB number 21.4 log10(1 + 0.00437 f)), as power, 16 / (3 N^2) times the bins' sum, a
//! sine's power being a^2 / 2. A band is measured in the analysis band its middle lies in. A peak
//! the floor drops gives its power to its critical band's noise. The noise is kept every 5 ms,
//! each critical band read between its analysis band's moments.
//!
//! # Attacks
//!
//! A long window still hears a sine that has just begun as partly silence: its energy lies ahead
//! of the window's middle, and its level reads low, until the window is past the attack. So a
//! track that begins within half a window after an onset is begun at the onset, its phase carried
//! back along its frequency, and its levels at moments whose windows began before the onset are
//! raised by the share of the window that heard it, a sine begun u of the way along a Hann window
//! being heard by 1 - (u - sin(2 pi u) / 2 pi) of it, held to raise at most four times.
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
//!
//! # As the sound comes
//!
//! [`Live`] (resynthesis/live.rs) makes the same analysis of sound still arriving, a moment at a
//! time, each step as soon as what it looks at has come, and keeps the last of it in rings.

use std::f64::consts::TAU;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::fft::{Complex, ComplexFft, Direction};

mod live;

pub use live::Live;

/// The most peaks kept at a band's moment: as many as a render may hold.
pub const MOST_PEAKS: usize = 8192;

/// The four bands, each its lowest frequency and its window's length in seconds.
const FOUR: [(f32, f64); 4] = [(0.0, 0.170), (200.0, 0.085), (800.0, 0.043), (3200.0, 0.021)];

/// Windows' lengths, as powers of two.
const SHORTEST_BITS: u32 = 6;
const LONGEST_BITS: u32 = 16;

/// How far apart, in bins, a peak's neighbours may be reassigned from it and it still be a sine,
/// unless set; from [`NO_SINE_TEST`] up, every peak is a sine.
pub const SINE_TEST: f64 = 1.0;
/// Below this, in hertz, every peak is a sine: a bass is notes and drums' falling sines, and
/// critical bands there, 30 to 50 Hz wide, are too narrow for partials to play noise in.
const SINE_TEST_ABOVE: f32 = 200.0;
pub const NO_SINE_TEST: f64 = 2.0;
/// How many moments running a track may go on by peaks that are not sines: about a window.
const DOUBT: usize = 8;
/// The fewest peaks that are sines a track must have to be one, and the fewest moments it must
/// last, a window and a half, below 200 Hz neither: or it is the noise's. Windows overlap seven
/// eighths, so noise's maxima last about a window, and a partial longer.
const SINES: usize = 3;
const LASTS: usize = 12;

/// Critical bands of noise, each an ERB wide, from 1 ERB, about 26 Hz.
pub const NOISE_BANDS: usize = 40;
/// How often the noise is kept, in seconds.
pub const NOISE_STEP: f64 = 0.005;

/// The frequency at an ERB number.
fn erb_frequency(erb: f32) -> f32 {
    (10f32.powf(erb / 21.4) - 1.0) / 0.00437
}

/// The critical band of noise a frequency is in.
fn noise_band(frequency: f32) -> usize {
    let erb = 21.4 * (1.0 + 0.00437 * frequency.max(0.0)).log10();
    (erb.floor() as isize - 1).clamp(0, NOISE_BANDS as isize - 1) as usize
}

/// Critical band `band`'s edges in hertz.
pub fn noise_edges(band: usize) -> (f32, f32) {
    (erb_frequency(band as f32 + 1.0), erb_frequency(band as f32 + 2.0))
}

/// What Hann's window hears of a sine `d` bins away, 1 on it, below 0 where its sidelobes turn
/// over.
fn hann_kernel(d: f32) -> f32 {
    let d = d.abs();
    if d < 1e-6 {
        1.0
    } else if (d - 1.0).abs() < 1e-6 {
        0.5
    } else {
        let x = std::f32::consts::PI * d;
        x.sin() / x / (1.0 - d * d)
    }
}

/// Its size.
fn hann_hears(d: f32) -> f32 {
    hann_kernel(d).abs()
}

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
    Octaves {
        cycles: f64,
    },
}

/// What an analysis is made with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// How far below the loudest about its time a peak is kept, in dB.
    pub floor: f32,
    pub layout: Layout,
    /// How far, in bins, a peak's neighbours may be reassigned from it and it still be a sine.
    pub sine_test: f64,
    /// Every bin a partial, each side's its own, rather than the peaks that are sines.
    pub bins: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { floor: 80.0, layout: Layout::Four, sine_test: SINE_TEST, bins: false }
    }
}

/// How far, in octaves, two bands of bins cross over each side of their edge.
pub const CROSSOVER: f32 = 1.0 / 6.0;

/// A band of bins's share of a bin at `frequency` about an edge at `edge`, from 0 below the
/// crossover to 1 above, the band above's: the two shares add to 1.
fn above_edge(frequency: f32, edge: f32) -> f32 {
    let t = (frequency / edge).log2() / (2.0 * CROSSOVER);
    if t <= -0.5 {
        0.0
    } else if t >= 0.5 {
        1.0
    } else {
        0.5 + 0.5 * (std::f32::consts::PI * t).sin()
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
    /// Each peak's phase at its moment, in cycles of a sine.
    pub phase: Vec<f32>,
    /// Of bins only, each bin's reassigned time, how far from its moment its energy lies, in
    /// seconds: its group delay, which says how its phase and its neighbours' are bound together
    /// (the engine's resynthesis keeps that binding when moving the frequencies). Empty otherwise.
    pub delay: Vec<f32>,
    /// The most peaks at any moment.
    pub most_peaks: usize,
    /// Of a band analysed as its sound comes ([`Live`]): which moments it holds, the last so many,
    /// each in a place of its own of as many peaks as any may have. None for a recording's.
    rolling: Option<Rolling>,
}

/// The moments a band analysed as its sound comes holds: those from `from` up to `to`, moment k
/// at place k modulo `moments`, each place `most` peaks long and `lens` of them in use.
#[derive(Clone, Debug, Default)]
struct Rolling {
    moments: usize,
    most: usize,
    lens: Vec<u32>,
    from: isize,
    to: isize,
}

/// One moment's peaks in a band, in the order of their tracks.
#[derive(Clone, Copy, Debug)]
pub struct Moment<'a> {
    pub track: &'a [u32],
    pub frequency: &'a [f32],
    pub amplitude: &'a [f32],
    pub pan: &'a [f32],
    pub offset: &'a [f32],
    pub phase: &'a [f32],
    /// Empty but of bins.
    pub delay: &'a [f32],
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
        let range = match &self.rolling {
            Some(rolling) if k >= rolling.from && k < rolling.to => {
                let place = k as usize % rolling.moments;
                place * rolling.most..place * rolling.most + rolling.lens[place] as usize
            }
            None if k >= 0 && (k as usize) + 1 < self.starts.len() => {
                self.starts[k as usize] as usize..self.starts[k as usize + 1] as usize
            }
            _ => {
                return Moment {
                    track: &[],
                    frequency: &[],
                    amplitude: &[],
                    pan: &[],
                    offset: &[],
                    phase: &[],
                    delay: &[],
                };
            }
        };
        Moment {
            track: &self.track[range.clone()],
            frequency: &self.frequency[range.clone()],
            amplitude: &self.amplitude[range.clone()],
            pan: &self.pan[range.clone()],
            offset: &self.offset[range.clone()],
            phase: &self.phase[range.clone()],
            delay: if self.delay.is_empty() { &[] } else { &self.delay[range] },
        }
    }

    fn memory(&self) -> usize {
        self.starts.len() * 4 + self.track.len() * 24 + self.delay.len() * 4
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
    /// The noise, every [`NOISE_STEP`], each critical band's power on each side.
    pub noise: Vec<[[f32; 2]; NOISE_BANDS]>,
    /// Every bin a partial: then a track is a bin, and there is no noise.
    pub bins: bool,
    /// Of sound analysed as it comes ([`Live`]): each band's noise, moment by moment, the last so
    /// many, in the place of `noise`; and the rate. Empty for a recording's.
    rolling: Vec<RollingNoise>,
    rate: f64,
}

/// A band's noise as its sound comes: the power left in each of its critical bands, each side's,
/// at the moments from `from` up to `to`, moment k at place k modulo `moments`.
#[derive(Clone, Debug, Default)]
struct RollingNoise {
    /// Samples from one moment to the next, and the first critical band it holds and how many.
    hop: usize,
    first: usize,
    count: usize,
    moments: usize,
    values: Vec<[f32; 2]>,
    from: isize,
    to: isize,
}

impl RollingNoise {
    fn at(&self, k: usize, band: usize) -> [f32; 2] {
        if (k as isize) < self.from || (k as isize) >= self.to {
            return [0.0; 2];
        }
        self.values[(k % self.moments) * self.count + band]
    }
}

/// A peak as found, before it is joined.
#[derive(Clone, Copy, Debug, Default)]
struct Peak {
    frequency: f32,
    left: f32,
    right: f32,
    /// In seconds from its moment.
    offset: f32,
    /// At its moment, in cycles of a sine.
    phase: f32,
    /// The width of a bin of its band, in hertz, and the bin it was found at.
    bin: f32,
    at: usize,
    /// Whether it is a sine by its main lobe: only such a peak begins a track.
    sine: bool,
    /// For a bin, its side: 0 left or both, 1 right.
    side: u8,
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

impl Cut {
    /// The critical bands of noise whose middles lie in it, from and to.
    fn noise(&self) -> (usize, usize) {
        let middle = |band: usize| {
            let (low, high) = noise_edges(band);
            (low * high).sqrt()
        };
        let inside = |b: &usize| (self.lowest..self.highest).contains(&middle(*b));
        match ((0..NOISE_BANDS).find(inside), (0..NOISE_BANDS).rev().find(inside)) {
            (Some(from), Some(to)) => (from, to + 1),
            _ => (0, 0),
        }
    }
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
            // As many as it will hold, so that it is made once.
            let mut count = 1;
            let mut edge = 40.0f32;
            while edge < nyquist {
                count += 1;
                edge *= 2.0;
            }
            let mut cuts = Vec::with_capacity(count);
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
        self.bands.iter().map(Band::memory).sum::<usize>() + self.onsets.len() * 8 + self.noise.len() * NOISE_BANDS * 8
    }

    /// The most tracks heard at once in four moments of every band: what playing it sets aside.
    pub fn most_heard(&self) -> usize {
        self.bands.iter().map(|band| 4 * band.most_peaks).sum::<usize>().max(1)
    }

    /// The noise `seconds` in, each critical band's power on each side, read between its steps.
    pub fn noise_at(&self, seconds: f64, out: &mut [[f32; 2]; NOISE_BANDS]) {
        let along = seconds / NOISE_STEP;
        if !self.rolling.is_empty() {
            // As a recording's is kept: every step, each critical band read between its analysis
            // band's moments, and the steps about the time read between.
            if along < 0.0 {
                *out = [[0.0; 2]; NOISE_BANDS];
                return;
            }
            let below = along.floor() as usize;
            let share = (along - below as f64) as f32;
            *out = [[0.0; 2]; NOISE_BANDS];
            for rolling in &self.rolling {
                let step = |step: usize, band: usize| {
                    let along = step as f64 * NOISE_STEP * self.rate / rolling.hop as f64;
                    let below = along.floor() as usize;
                    let share = (along - below as f64) as f32;
                    let (x, y) = (rolling.at(below, band), rolling.at(below + 1, band));
                    [x[0] + (y[0] - x[0]) * share, x[1] + (y[1] - x[1]) * share]
                };
                for band in 0..rolling.count {
                    let (a, b) = (step(below, band), step(below + 1, band));
                    for side in 0..2 {
                        out[rolling.first + band][side] = a[side] + (b[side] - a[side]) * share;
                    }
                }
            }
            return;
        }
        if along < 0.0 || self.noise.is_empty() {
            *out = [[0.0; 2]; NOISE_BANDS];
            return;
        }
        let below = along.floor() as usize;
        let share = (along - below as f64) as f32;
        let at = |k: usize| self.noise.get(k).copied().unwrap_or([[0.0; 2]; NOISE_BANDS]);
        let (a, b) = (at(below), at(below + 1));
        for band in 0..NOISE_BANDS {
            for side in 0..2 {
                out[band][side] = a[band][side] + (b[band][side] - a[band][side]) * share;
            }
        }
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
        let stereo = channels.len() > 1;
        let hops: Vec<usize> = cuts.iter().map(|cut| (cut.window / 8).max(1)).collect();
        let moments: Vec<usize> = hops.iter().map(|&hop| frames.div_ceil(hop) + 1).collect();

        // Every band's moments, in pieces, taken by the threads as they come free.
        const PIECE: usize = 256;
        let tasks: Vec<(usize, usize)> = (0..cuts.len())
            .flat_map(|band| (0..moments[band].div_ceil(PIECE)).map(move |piece| (band, piece)))
            .collect();
        let threads = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .saturating_sub(5)
            .max(1)
            .min(tasks.len().max(1));
        let next = AtomicUsize::new(0);
        let mut found: Vec<Vec<Vec<Peak>>> = moments.iter().map(|&m| vec![Vec::new(); m]).collect();
        let mut noise: Vec<Vec<Vec<[f32; 2]>>> = moments.iter().map(|&m| vec![Vec::new(); m]).collect();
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
                            let looker =
                                lookers[band].get_or_insert_with(|| Looker::new(cuts[band], rate, settings.sine_test));
                            let range = piece * PIECE..((piece + 1) * PIECE).min(moments[band]);
                            let peaks: Vec<(Vec<Peak>, Vec<[f32; 2]>)> = range
                                .clone()
                                .map(|k| {
                                    if settings.bins {
                                        (looker.bins(left, right, k * hops[band], stereo), Vec::new())
                                    } else {
                                        looker.peaks(left, right, k * hops[band], hops[band])
                                    }
                                })
                                .collect();
                            done.push((band, range.start, peaks));
                        }
                        done
                    })
                })
                .collect();
            for worker in workers {
                for (band, start, peaks) in worker.join().expect("an analysis thread finishes") {
                    for (at, (moment, left_over)) in peaks.into_iter().enumerate() {
                        found[band][start + at] = moment;
                        noise[band][start + at] = left_over;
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
                // A peak under the floor is the noise's.
                let (from, to) = cuts[band].noise();
                let left_over = &mut noise[band][k];
                peaks.retain(|p| {
                    let keep = p.amplitude() >= least;
                    if !keep && to > from && !settings.bins {
                        let at = noise_band(p.frequency).clamp(from, to - 1) - from;
                        left_over[at][0] += 0.5 * p.left * p.left;
                        left_over[at][1] += 0.5 * p.right * p.right;
                    }
                    keep
                });
            }
        }

        let mut analysis = Analysis { seconds: frames as f64 / rate, bins: settings.bins, ..Analysis::default() };
        let mono: Vec<f32> = left.iter().zip(right).map(|(l, r)| 0.5 * (l + r)).collect();
        analysis.onsets = onsets(&mono, rate);
        if settings.bins {
            for (band, moments) in found.iter().enumerate() {
                let mut made = as_bins(moments, analysis.tracks, cuts[band].window / 2 + 1);
                made.hop = hops[band] as f64 / rate;
                made.lowest = cuts[band].lowest;
                made.window = cuts[band].window;
                analysis.tracks += 2 * (cuts[band].window / 2 + 1) as u32;
                analysis.bands.push(made);
            }
            return analysis;
        }
        for (band, moments) in found.iter().enumerate() {
            let attacks = Attacks {
                onsets: &analysis.onsets,
                hop: hops[band] as f64 / rate,
                window: cuts[band].window as f64 / rate,
            };
            let (mut joined, rejected) = join(moments, analysis.tracks, &attacks);
            // A peak that was no sine and went on with no track gives its power to the noise.
            let (from, to) = cuts[band].noise();
            if to > from {
                for (k, p) in rejected {
                    let at = noise_band(p.frequency).clamp(from, to - 1) - from;
                    noise[band][k][at][0] += 0.5 * p.left * p.left;
                    noise[band][k][at][1] += 0.5 * p.right * p.right;
                }
            }
            joined.hop = hops[band] as f64 / rate;
            joined.lowest = cuts[band].lowest;
            joined.window = cuts[band].window;
            analysis.tracks += joined_tracks(&joined, analysis.tracks);
            analysis.bands.push(joined);
        }
        // The noise every step, each critical band read between its analysis band's moments.
        let owners: Vec<Option<(usize, usize)>> = (0..NOISE_BANDS)
            .map(|b| {
                cuts.iter().enumerate().find_map(|(band, cut)| {
                    let (from, to) = cut.noise();
                    (from..to).contains(&b).then_some((band, b - from))
                })
            })
            .collect();
        let noise_steps = (analysis.seconds / NOISE_STEP).ceil() as usize + 1;
        analysis.noise = (0..noise_steps)
            .map(|step| {
                let t = step as f64 * NOISE_STEP;
                std::array::from_fn(|b| {
                    let Some((band, at)) = owners[b] else { return [0.0; 2] };
                    let along = t * rate / hops[band] as f64;
                    let below = along.floor() as usize;
                    let share = (along - below as f64) as f32;
                    let read = |k: usize| noise[band].get(k).and_then(|m| m.get(at)).copied().unwrap_or([0.0; 2]);
                    let (x, y) = (read(below), read(below + 1));
                    [x[0] + (y[0] - x[0]) * share, x[1] + (y[1] - x[1]) * share]
                })
            })
            .collect();
        analysis
    }
}

/// A band's bins, each a track by its side and its bin, numbered from `first`, `bins` to a side.
fn as_bins(found: &[Vec<Peak>], first: u32, bins: usize) -> Band {
    let mut band = Band { starts: Vec::with_capacity(found.len() + 1), ..Band::default() };
    band.starts.push(0);
    let mut moment: Vec<(u32, Peak)> = Vec::new();
    for peaks in found {
        moment.clear();
        moment.extend(peaks.iter().map(|p| (first + u32::from(p.side) * bins as u32 + p.at as u32, *p)));
        moment.sort_unstable_by_key(|(track, _)| *track);
        band.most_peaks = band.most_peaks.max(moment.len());
        for (track, p) in &moment {
            band.track.push(*track);
            band.frequency.push(p.frequency);
            band.amplitude.push(p.amplitude());
            band.pan.push(p.pan());
            band.offset.push(0.0);
            band.delay.push(p.offset);
            band.phase.push(p.phase);
        }
        band.starts.push(band.track.len() as u32);
    }
    band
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
    sine_test: f64,
    fft: ComplexFft,
    windows: [Vec<f32>; 3],
    data: [Vec<Complex>; 3],
    /// Each side's spectrum through each window, to half the length, and both sides' power.
    sides: [[Vec<Complex>; 3]; 2],
    decibels: Vec<f32>,
    /// What finding peaks works in, made once so that finding them allocates nothing: the peaks
    /// dropped as attacks ahead, which of the peaks are kept, each side's spectrum as the sines
    /// are taken from it, and the peaks in the order they are taken.
    ahead_of: Vec<Peak>,
    kept: Vec<bool>,
    left_over: [Vec<Complex>; 2],
    order: Vec<u32>,
}

impl Looker {
    fn new(cut: Cut, rate: f64, sine_test: f64) -> Self {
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
            sine_test,
            fft: ComplexFft::new(length.trailing_zeros(), Direction::Forward),
            windows,
            data: std::array::from_fn(|_| vec![Complex::ZERO; length]),
            sides: std::array::from_fn(|_| std::array::from_fn(|_| spectrum())),
            decibels: vec![0.0; half + 1],
            ahead_of: Vec::with_capacity(Self::most_peaks(&cut, rate)),
            kept: Vec::with_capacity(Self::most_peaks(&cut, rate)),
            left_over: std::array::from_fn(|_| Vec::with_capacity(half + 1)),
            order: Vec::with_capacity(Self::most_peaks(&cut, rate)),
        }
    }

    /// The most peaks a band cut so may have at a moment, those dropped as attacks ahead among
    /// them: a peak is louder than the bin below it and as loud as the one above, so no two of
    /// the band's bins side by side are both peaks.
    fn most_peaks(cut: &Cut, rate: f64) -> usize {
        let half = cut.window / 2;
        let bin = (rate / cut.window as f64) as f32;
        let first = ((cut.lowest / bin).floor() as usize).max(1);
        let last = ((cut.highest / bin).ceil() as usize).min(half - 1);
        (last + 1).saturating_sub(first).div_ceil(2) + 1
    }

    /// The most bins a band cut so gives at a moment, each side's its own: those within the band
    /// and its crossovers.
    fn most_bins(cut: &Cut, rate: f64) -> usize {
        let half = cut.window / 2;
        let bin = (rate / cut.window as f64) as f32;
        let wide = 2f32.powf(CROSSOVER);
        let low = if cut.lowest > 0.0 { cut.lowest / wide } else { 0.0 };
        let high = if cut.highest.is_finite() { cut.highest * wide } else { f32::INFINITY };
        let first = ((low / bin).ceil() as usize).max(1);
        let last = (if high.is_finite() { (high / bin).floor() as usize } else { half }).min(half - 1);
        2 * (last + 1).saturating_sub(first)
    }

    /// Bytes [`Looker::new`] allocates for a band cut so.
    fn memory(cut: &Cut, rate: f64) -> usize {
        let length = cut.window;
        let half = length / 2;
        let complex = std::mem::size_of::<Complex>();
        // The transform's turns and reversed places; three windows and their data; each side's
        // three spectra; the levels; and what finding peaks works in.
        half * complex
            + length * std::mem::size_of::<u32>()
            + 3 * length * std::mem::size_of::<f32>()
            + 3 * length * complex
            + 6 * (half + 1) * complex
            + (half + 1) * std::mem::size_of::<f32>()
            + Self::most_peaks(cut, rate)
                * (std::mem::size_of::<Peak>() + std::mem::size_of::<bool>() + std::mem::size_of::<u32>())
            + 2 * (half + 1) * complex
    }

    /// Bin `k` reassigned, each side weighed by its power: how far from it its energy lies in
    /// bins, and in samples from the centre; nothing where it hears nothing.
    fn reassigned(&self, k: usize) -> Option<(f64, f64)> {
        self.reassigned_of(k, 0..2)
    }

    /// The same, of the sides given.
    fn reassigned_of(&self, k: usize, sides: std::ops::Range<usize>) -> Option<(f64, f64)> {
        let length = self.cut.window as f64;
        let (mut shift, mut time, mut weight) = (0.0f64, 0.0f64, 0.0f64);
        for side in &self.sides[sides] {
            let h = side[0][k];
            let power = f64::from(h.re * h.re + h.im * h.im);
            if power <= 1e-30 {
                continue;
            }
            // x / h = x conj(h) / |h|^2
            let over = |x: Complex| {
                let (re, im) = (
                    f64::from(x.re) * f64::from(h.re) + f64::from(x.im) * f64::from(h.im),
                    f64::from(x.im) * f64::from(h.re) - f64::from(x.re) * f64::from(h.im),
                );
                (re / power, im / power)
            };
            shift += power * (-over(side[1][k]).1 * length / TAU);
            time += power * over(side[2][k]).0;
            weight += power;
        }
        (weight > 0.0).then(|| (shift / weight, time / weight))
    }

    /// Every bin of the moment centred on frame `centre` within the band and its crossovers, as a
    /// peak each, each side's its own where `stereo`: at its reassigned frequency, its level
    /// 2 |X(k)| / N times the band's share of it, and its phase at the moment. So the sines of all
    /// the bins of all the bands at their phases add to the recording at every moment's centre.
    fn bins(&mut self, left: &[f32], right: &[f32], centre: usize, stereo: bool) -> Vec<Peak> {
        let mut peaks = Vec::new();
        self.bins_into(left, right, centre, stereo, &mut peaks);
        peaks
    }

    /// As [`Looker::bins`], into `peaks`, which allocates nothing where it holds
    /// [`Looker::most_bins`].
    fn bins_into(&mut self, left: &[f32], right: &[f32], centre: usize, stereo: bool, peaks: &mut Vec<Peak>) {
        peaks.clear();
        self.transform(left, right, centre);
        let length = self.cut.window;
        let half = length / 2;
        let bin = (self.rate / length as f64) as f32;
        let wide = 2f32.powf(CROSSOVER);
        let low = if self.cut.lowest > 0.0 { self.cut.lowest / wide } else { 0.0 };
        let high = if self.cut.highest.is_finite() { self.cut.highest * wide } else { f32::INFINITY };
        let first = ((low / bin).ceil() as usize).max(1);
        let last = (if high.is_finite() { (high / bin).floor() as usize } else { half }).min(half - 1);
        let scale = 2.0 / length as f32;
        for k in first..=last {
            let nominal = k as f32 * bin;
            let mut share = 1.0;
            if self.cut.lowest > 0.0 {
                share *= above_edge(nominal, self.cut.lowest);
            }
            if self.cut.highest.is_finite() {
                share *= 1.0 - above_edge(nominal, self.cut.highest);
            }
            if share <= 0.0 {
                continue;
            }
            let sides: &[usize] = if stereo { &[0, 1] } else { &[0] };
            for &side in sides {
                let x = self.sides[side][0][k];
                let level = x.abs() * scale * share;
                if level <= 0.0 {
                    continue;
                }
                let Some((shift, time)) = self.reassigned_of(k, side..side + 1) else { continue };
                let frequency = (k as f64 + shift.clamp(-1.0, 1.0)) as f32 * bin;
                if frequency <= 0.0 {
                    continue;
                }
                let phase =
                    (f64::from(x.im).atan2(f64::from(x.re)) / TAU + 0.5 * k as f64 + 0.25).rem_euclid(1.0) as f32;
                let (l, r) = match (stereo, side) {
                    (false, _) => (level, level),
                    (true, 0) => (level, 0.0),
                    _ => (0.0, level),
                };
                // Its offset its reassigned time, kept as its delay; a bin is heard at its moment.
                let offset = (time / self.rate) as f32;
                peaks.push(Peak {
                    frequency,
                    left: l,
                    right: r,
                    offset,
                    phase,
                    bin,
                    at: k,
                    sine: true,
                    side: side as u8,
                });
            }
        }
    }

    /// The moment centred on frame `centre` transformed through each window, each side apart, and
    /// both sides' power together in dB.
    fn transform(&mut self, left: &[f32], right: &[f32], centre: usize) {
        let length = self.cut.window;
        let half = length / 2;
        let start = centre as isize - half as isize;
        for (data, window) in self.data.iter_mut().zip(&self.windows) {
            for (j, value) in data.iter_mut().enumerate() {
                let at = start + j as isize;
                let (l, r) = if at >= 0 && (at as usize) < left.len() {
                    (left[at as usize], right[at as usize])
                } else {
                    (0.0, 0.0)
                };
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
    }

    /// The peaks of the moment centred on frame `centre`, in rising frequency, `hop` samples from
    /// the next; and the noise they leave in the critical bands the band holds, each side's power.
    fn peaks(&mut self, left: &[f32], right: &[f32], centre: usize, hop: usize) -> (Vec<Peak>, Vec<[f32; 2]>) {
        let (from, to) = self.cut.noise();
        let (mut peaks, mut noise) = (Vec::new(), vec![[0.0f32; 2]; to - from]);
        self.peaks_into(left, right, centre, hop, MOST_PEAKS, &mut peaks, &mut noise);
        (peaks, noise)
    }

    /// As [`Looker::peaks`], at most `most` of them, into `peaks` and `noise`, which is as long
    /// as the critical bands the band holds: it allocates nothing where `peaks` holds
    /// [`Looker::most_peaks`].
    #[allow(clippy::too_many_arguments)]
    fn peaks_into(
        &mut self,
        left: &[f32],
        right: &[f32],
        centre: usize,
        hop: usize,
        most: usize,
        peaks: &mut Vec<Peak>,
        noise: &mut [[f32; 2]],
    ) {
        peaks.clear();
        self.transform(left, right, centre);
        let length = self.cut.window;
        let half = length / 2;
        let bin = (self.rate / length as f64) as f32;
        let scale = 4.0 / length as f32;
        let ahead = (0.5 * hop as f64 / self.rate) as f32;
        let first = ((self.cut.lowest / bin).floor() as usize).max(1);
        let last = ((self.cut.highest / bin).ceil() as usize).min(half - 1);
        // Peaks dropped as attacks ahead: not partials of this moment, nor its noise.
        self.ahead_of.clear();
        for k in first..=last {
            let (a, b, c) = (self.decibels[k - 1], self.decibels[k], self.decibels[k + 1]);
            if !(b > a && b >= c) {
                continue;
            }
            let Some((shift, time)) = self.reassigned(k) else { continue };
            // A sine's main lobe: the bins beside it reassigned to where it is. Noise's maxima
            // scatter, and are left to the noise.
            let sine = [k - 1, k + 1].iter().all(|&j| {
                self.sine_test >= NO_SINE_TEST
                    || (k as f32 + 0.5) * bin < SINE_TEST_ABOVE
                    || self
                        .reassigned(j)
                        .is_some_and(|(beside, _)| (j as f64 + beside - (k as f64 + shift)).abs() <= self.sine_test)
            });
            let shift = shift.clamp(-1.0, 1.0) as f32;
            let offset = (time / self.rate) as f32;
            let frequency = (k as f32 + shift) * bin;
            if frequency < self.cut.lowest || frequency >= self.cut.highest || frequency <= 0.0 {
                continue;
            }
            // The bin is `shift` from the sine, where Hann's window hears it at sinc(d) / (1 - d^2).
            let heard = hann_hears(shift);
            let level = |side: usize| self.sides[side][0][k].abs() * scale / heard;
            let (l, r) = (level(0), level(1));
            // Its phase at the moment, from its louder side: arg X(k) + pi k a cosine's.
            let louder = &self.sides[usize::from(r > l)][0][k];
            let phase =
                (f64::from(louder.im).atan2(f64::from(louder.re)) / TAU + 0.5 * k as f64 + 0.25).rem_euclid(1.0) as f32;
            let peak =
                Peak { frequency, left: l, right: r, offset: offset.max(-ahead), phase, bin, at: k, sine, side: 0 };
            if offset > ahead {
                self.ahead_of.push(peak);
            } else {
                peaks.push(peak);
            }
        }
        // Sidelobes: a peak with one within a few bins far louder than it.
        let louder = 10f32.powf(SIDELOBE_DB / 20.0);
        self.kept.clear();
        for at in 0..peaks.len() {
            let p = peaks[at];
            let reach = SIDELOBE_BINS * p.bin;
            let near = |q: &Peak| (q.frequency - p.frequency).abs() <= reach && q.amplitude() > louder * p.amplitude();
            let kept = !peaks[..at].iter().rev().take_while(|q| p.frequency - q.frequency <= reach).any(near)
                && !peaks[at + 1..].iter().take_while(|q| q.frequency - p.frequency <= reach).any(near);
            self.kept.push(kept);
        }
        let mut at = 0;
        peaks.retain(|_| {
            at += 1;
            self.kept[at - 1]
        });

        // The noise: the band's power less what each peak makes of it, by critical band.
        let (from, to) = self.cut.noise();
        noise.fill([0.0; 2]);
        if to > from {
            // Each side's spectrum, less each sine as its own bin says the bins about it are:
            // X(k0) (-1)^(k - k0) W(k - f) / W(k0 - f).
            // The loudest first, each from its bin as what was taken before left it: in a dense
            // spectrum a bin holds its neighbours' too, and each taken from the whole would take
            // them again. Peaks as loud are taken in their order, those kept before those ahead.
            let Self { sides, left_over, ahead_of, order, .. } = self;
            for side in 0..2 {
                left_over[side].clear();
                left_over[side].extend_from_slice(&sides[side][0]);
            }
            let peak = |at: u32| -> &Peak {
                let at = at as usize;
                if at < peaks.len() { &peaks[at] } else { &ahead_of[at - peaks.len()] }
            };
            order.clear();
            order.extend(0..(peaks.len() + ahead_of.len()) as u32);
            order.sort_unstable_by(|&a, &b| peak(b).amplitude().total_cmp(&peak(a).amplitude()).then(a.cmp(&b)));
            for &place in order.iter() {
                let p = peak(place);
                let at = p.frequency / bin;
                let own = hann_kernel(p.at as f32 - at);
                if own.abs() < 1e-3 {
                    continue;
                }
                let low = (at - 8.0).ceil().max(0.0) as usize;
                let high = ((at + 8.0).floor() as usize).min(half);
                for side in 0..2 {
                    let peak = left_over[side][p.at];
                    for k in low..=high {
                        let sign = if (k + p.at) % 2 == 0 { 1.0 } else { -1.0 };
                        let made = peak.scale(sign * hann_kernel(k as f32 - at) / own);
                        left_over[side][k] = left_over[side][k] - made;
                    }
                }
            }
            let power = 16.0 / (3.0 * (length as f32) * (length as f32));
            for k in first..=last {
                let band = noise_band(k as f32 * bin);
                if (from..to).contains(&band) {
                    for side in 0..2 {
                        // Never more than the bin held.
                        let (x, was) = (left_over[side][k], sides[side][0][k]);
                        let left = (x.re * x.re + x.im * x.im).min(was.re * was.re + was.im * was.im);
                        noise[band - from][side] += left * power;
                    }
                }
            }
        }

        if peaks.len() > most {
            // The loudest, those as loud the lower first, in rising frequency again.
            peaks.sort_unstable_by(|a, b| {
                b.amplitude().total_cmp(&a.amplitude()).then(a.frequency.total_cmp(&b.frequency))
            });
            peaks.truncate(most);
            peaks.sort_unstable_by(|a, b| {
                a.frequency.total_cmp(&b.frequency).then(b.amplitude().total_cmp(&a.amplitude()))
            });
        }
    }
}

/// A peak of a track as kept, before its moment is put in the order of its tracks.
#[derive(Clone, Copy, Debug, Default)]
struct Kept {
    track: u32,
    frequency: f32,
    amplitude: f32,
    pan: f32,
    offset: f32,
    phase: f32,
    /// The peak it was, where it was one and not a gap filled.
    peak: Option<Peak>,
}

/// A track that may yet be joined: where it was last, and how many moments ago.
#[derive(Clone, Copy, Debug, Default)]
struct Open {
    track: u32,
    last: Kept,
    moment: usize,
    /// Moments running it has gone on by peaks that were not sines.
    doubt: usize,
}

/// The attacks a band's tracks are begun at: the onsets, and the band's hop and window in seconds.
struct Attacks<'a> {
    onsets: &'a [f64],
    hop: f64,
    window: f64,
}

/// The share of a Hann window's area from `u` of the way along it to its end.
fn hann_after(u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    1.0 - (u - (TAU * u).sin() / TAU)
}

impl Attacks<'_> {
    /// Each track that begins within half a window after an attack begun at the attack: its
    /// levels at moments whose windows began before the attack raised by the share of the window
    /// that heard it, and its first peak's moved back to the attack, its phase carried back along
    /// its frequency, the moments between filled.
    fn begin(&self, moments: &mut [Vec<Kept>], first: u32, next: u32) {
        if self.onsets.is_empty() || self.hop <= 0.0 {
            return;
        }
        let mut starts: Vec<Option<(usize, usize)>> = vec![None; (next - first) as usize];
        for (k, moment) in moments.iter().enumerate() {
            for (i, kept) in moment.iter().enumerate() {
                let start = &mut starts[(kept.track - first) as usize];
                if start.is_none() {
                    *start = Some((k, i));
                }
            }
        }
        let half = 0.5 * self.window;
        for (k0, i0) in starts.into_iter().flatten() {
            let kept = moments[k0][i0];
            let begun = k0 as f64 * self.hop + f64::from(kept.offset);
            let before = self.onsets.partition_point(|&o| o <= begun);
            let Some(&onset) = before.checked_sub(1).and_then(|at| self.onsets.get(at)) else { continue };
            if begun - onset >= half {
                continue;
            }
            // Levels heard through part of a window raised by the part that heard them.
            let mut k = k0;
            while k < moments.len() && (k as f64 * self.hop - half) < onset {
                let u = (onset - (k as f64 * self.hop - half)) / self.window;
                let heard = hann_after(u).max(0.25) as f32;
                if let Some(at) = moments[k].iter_mut().find(|m| m.track == kept.track) {
                    at.amplitude /= heard;
                }
                k += 1;
            }
            // Begun at the attack.
            let first_peak = moments[k0][i0];
            let k_onset = ((onset / self.hop).round() as usize).min(k0);
            let offset = (onset - k_onset as f64 * self.hop) as f32;
            if k_onset == k0 {
                moments[k0][i0].offset = offset;
                continue;
            }
            for k in k_onset..k0 {
                let back = (k0 - k) as f64 * self.hop;
                let phase =
                    (f64::from(first_peak.phase) - f64::from(first_peak.frequency) * back).rem_euclid(1.0) as f32;
                moments[k].push(Kept {
                    offset: if k == k_onset { offset } else { 0.0 },
                    phase,
                    peak: None,
                    ..first_peak
                });
            }
        }
    }
}

/// One band's moments joined into tracks, numbered from `first`; and the peaks that were not
/// sines and went on with no track, by their moments, for the noise.
fn join(found: &[Vec<Peak>], first: u32, attacks: &Attacks<'_>) -> (Band, Vec<(usize, Peak)>) {
    let mut rejected = Vec::new();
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
                let doubted = !p.sine && open[j].doubt >= DOUBT;
                if !claimed[j] && !doubted && best.is_none_or(|(l, d, _)| (lost, distance) < (l, d)) {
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
            if j.is_none() && !p.sine {
                rejected.push((k, p));
                continue;
            }
            let doubt = match j {
                Some(j) if !p.sine => open[j].doubt + 1,
                _ => 0,
            };
            let track = match j {
                Some(j) => open[j].track,
                None => {
                    next += 1;
                    next - 1
                }
            };
            let kept = Kept {
                track,
                frequency: p.frequency,
                amplitude: p.amplitude(),
                pan: p.pan(),
                offset: p.offset,
                phase: p.phase,
                peak: Some(p),
            };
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
                        // Filled moments are never where a track begins, where phases are read.
                        phase: 0.0,
                        peak: None,
                    });
                }
            }
            moments[k].push(kept);
            still.push(Open { track, last: kept, moment: k, doubt });
        }
        for (j, o) in open.iter().enumerate() {
            if !claimed[j] {
                still.push(*o);
            }
        }
        open = still;
    }
    // Tracks with too few sines, or too short, are noise.
    let tracks = (next - first) as usize;
    let (mut sines, mut lasts, mut low) = (vec![0usize; tracks], vec![0usize; tracks], vec![false; tracks]);
    for kept in moments.iter().flatten() {
        let at = (kept.track - first) as usize;
        if kept.peak.is_some_and(|p| p.sine) {
            sines[at] += 1;
        }
        if lasts[at] == 0 {
            low[at] = kept.frequency < SINE_TEST_ABOVE;
        }
        lasts[at] += 1;
    }
    for (k, moment) in moments.iter_mut().enumerate() {
        moment.retain(|kept| {
            let at = (kept.track - first) as usize;
            let real = low[at] || (sines[at] >= SINES && lasts[at] >= LASTS);
            if let (false, Some(p)) = (real, kept.peak) {
                rejected.push((k, p));
            }
            real
        });
    }
    attacks.begin(&mut moments, first, next);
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
            band.phase.push(kept.phase);
        }
        band.starts.push(band.track.len() as u32);
    }
    (band, rejected)
}

/// The frames attacks are found in, and how far one is from the next, in samples.
const ONSET_LENGTH: usize = 1024;
const ONSET_HOP: usize = 256;

/// Where attacks begin in `mono`, by spectral flux.
fn onsets(mono: &[f32], rate: f64) -> Vec<f64> {
    const LENGTH: usize = ONSET_LENGTH;
    const HOP: usize = ONSET_HOP;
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
        Settings { floor: 80.0, layout, ..Settings::default() }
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

#[cfg(test)]
mod noise_and_phase {
    use super::{Analysis, NOISE_BANDS, Settings, noise_edges};

    const RATE: f64 = 48_000.0;

    /// White noise from -s to s, by a fixed draw: s^2 / 3 its power.
    fn white(s: f32, seconds: f64) -> Vec<f32> {
        let mut z: u64 = 0x1234_5678;
        (0..(RATE * seconds) as usize)
            .map(|_| {
                z ^= z << 13;
                z ^= z >> 7;
                z ^= z << 17;
                s * ((z >> 40) as f32 / (1u64 << 23) as f32 - 1.0)
            })
            .collect()
    }

    #[test]
    fn a_peak_keeps_the_phase_of_its_sine_at_its_moment() {
        let (hertz, phase) = (440.0f64, 0.3f64);
        let wave: Vec<f32> = (0..48_000)
            .map(|n| (0.5 * (std::f64::consts::TAU * (hertz * n as f64 / RATE + phase)).sin()) as f32)
            .collect();
        let analysis = Analysis::of(&[&wave], RATE, &Settings::default());
        for band in &analysis.bands {
            for k in [band.moments() / 3, band.moments() / 2] {
                let moment = band.at(k as isize);
                for i in 0..moment.len() {
                    let expected = (hertz * k as f64 * band.hop + phase).rem_euclid(1.0);
                    let off = (f64::from(moment.phase[i]) - expected + 0.5).rem_euclid(1.0) - 0.5;
                    assert!(off.abs() < 0.01, "phase {} where {expected} was expected", moment.phase[i]);
                }
            }
        }
    }

    #[test]
    fn white_noise_is_noise_not_partials_and_its_power_is_kept() {
        // Power s^2 / 3 spread evenly to half the rate: each critical band holds its share, and
        // hardly anything is taken for a partial.
        // Strict, so that noise is noise; at the default some 40 percent of it is short partials.
        let wave = white(0.5, 2.0);
        let analysis = Analysis::of(&[&wave], RATE, &Settings { sine_test: 0.25, ..Settings::default() });
        let mut heard = [[0.0f32; 2]; NOISE_BANDS];
        let mut total_by_band = [0.0f64; NOISE_BANDS];
        let steps = 100;
        for step in 0..steps {
            analysis.noise_at(0.5 + step as f64 * 0.01, &mut heard);
            for band in 0..NOISE_BANDS {
                total_by_band[band] += f64::from(heard[band][0]) / steps as f64;
            }
        }
        let power = 0.25 / 3.0;
        for band in [10, 20, 30, 38] {
            let (low, high) = noise_edges(band);
            let expected = power * f64::from(high - low) / 24_000.0;
            let ratio = total_by_band[band] / expected;
            assert!((0.7..1.3).contains(&ratio), "band {band}, {low} to {high} Hz: {ratio} of its share");
        }
        // Peaks kept: few, and quiet beside the noise.
        let peaks: usize = analysis.bands.iter().map(|b| b.at((1.0 / b.hop) as isize).len()).sum();
        assert!(peaks < 20, "{peaks} peaks taken from noise");
    }

    #[test]
    fn a_sine_in_noise_is_a_partial_and_the_noise_beside_it() {
        let noise = white(0.05, 1.0);
        let wave: Vec<f32> = noise
            .iter()
            .enumerate()
            .map(|(n, x)| x + 0.5 * (std::f64::consts::TAU * 1000.0 * n as f64 / RATE).sin() as f32)
            .collect();
        let analysis = Analysis::of(&[&wave], RATE, &Settings::default());
        let band = analysis.bands.iter().find(|b| b.lowest <= 1000.0 && b.window > 0 && b.lowest >= 800.0).unwrap();
        let moment = band.at((0.5 / band.hop) as isize);
        let sine = (0..moment.len()).find(|&i| (moment.frequency[i] - 1000.0).abs() < 2.0).expect("the sine");
        assert!((moment.amplitude[sine] - 0.5).abs() < 0.02, "{}", moment.amplitude[sine]);
        // The noise in the sine's critical band is about the noise's share, not the sine's power.
        let mut heard = [[0.0f32; 2]; NOISE_BANDS];
        analysis.noise_at(0.5, &mut heard);
        let at = super::noise_band(1000.0);
        let (low, high) = noise_edges(at);
        let expected = 0.0025 / 3.0 * f64::from(high - low) / 24_000.0;
        assert!(f64::from(heard[at][0]) < 3.0 * expected, "{} where about {expected}", heard[at][0]);
    }
}

#[cfg(test)]
mod bins {
    use super::{Analysis, Settings};

    const RATE: f64 = 48_000.0;

    /// The recording at `t` seconds, as the sines of every bin of every band at their phases
    /// make it, for a time that is a moment in every band.
    fn rebuilt(analysis: &Analysis, t: f64) -> (f64, f64) {
        let (mut left, mut right) = (0.0, 0.0);
        for band in &analysis.bands {
            let moment = band.at((t / band.hop).round() as isize);
            for i in 0..moment.len() {
                let x = f64::from(moment.amplitude[i]) * (std::f64::consts::TAU * f64::from(moment.phase[i])).sin();
                let pan = f64::from(moment.pan[i]);
                left += x * (1.0 - pan.max(0.0));
                right += x * (1.0 + pan.min(0.0));
            }
        }
        (left, right)
    }

    fn noise(seconds: f64, seed: u64) -> Vec<f32> {
        let mut z = seed;
        (0..(RATE * seconds) as usize)
            .map(|_| {
                z ^= z << 13;
                z ^= z >> 7;
                z ^= z << 17;
                0.3 * ((z >> 40) as f32 / (1u64 << 23) as f32 - 1.0)
            })
            .collect()
    }

    #[test]
    fn the_bins_add_to_the_recording_at_every_moment() {
        // Noise on the left, a chord across a crossover on the right: rebuilt at moments common to
        // every band, each side within a small part of its size.
        let left = noise(1.0, 0x1357);
        let right: Vec<f32> = (0..48_000)
            .map(|n| {
                let t = n as f64 / RATE;
                [190.0, 200.0, 795.0, 3300.0].iter().map(|f| 0.2 * (std::f64::consts::TAU * f * t).sin()).sum::<f64>()
                    as f32
            })
            .collect();
        let analysis =
            Analysis::of(&[&left, &right], RATE, &Settings { bins: true, floor: 120.0, ..Settings::default() });
        let longest = analysis.bands.iter().map(|b| b.hop).fold(0.0, f64::max);
        let (mut worst_left, mut worst_right) = (0.0f64, 0.0f64);
        for k in 2..6 {
            let t = k as f64 * longest * 3.0;
            let n = (t * RATE).round() as usize;
            let (l, r) = rebuilt(&analysis, t);
            worst_left = worst_left.max((l - f64::from(left[n])).abs());
            worst_right = worst_right.max((r - f64::from(right[n])).abs());
        }
        assert!(worst_left < 0.01 && worst_right < 0.01, "out by {worst_left} left and {worst_right} right");
    }
}

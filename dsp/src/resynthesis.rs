//! Resynthesis: a recording analysed into partials, sines each with a frequency, a level, and a
//! place between left and right, joined from one moment to the next into tracks (McAulay and
//! Quatieri's sinusoidal model). Made off the audio thread, once for a recording, and read as it
//! plays (docs/engine/partials.md, section 10.10).
//!
//! The recording is looked at every hop, a quarter of the shortest window, through four windows
//! at once, each for a band: the longer the window, the finer it tells frequencies apart and the
//! more it smears in time, so the lows are seen through a long one and the highs through a short
//! one.
//!
//! ```text
//! band            window        at 48 kHz
//! below 200 Hz    170 ms        8192 samples, 5.9 Hz a bin
//! 200 to 800      85 ms         4096
//! 800 to 3200     43 ms         2048
//! above 3200      21 ms         1024, 46.9 Hz a bin
//! hop             a quarter of the shortest: 256 samples, 5.3 ms
//! ```
//!
//! Each window is Hann's. Left and right are transformed together, left the real part and right
//! the imaginary, and told apart after by the transform's symmetry:
//!
//! ```text
//! X_left(k)  = (Z(k) + conj(Z(N - k))) / 2
//! X_right(k) = (Z(k) - conj(Z(N - k))) / 2i
//! ```
//!
//! A peak is a bin louder, left and right together, than both its neighbours, placed between
//! bins by a parabola through the three in dB, d bins from the bin; its level on each side is
//! that side's bin over what Hann's window hears of a sine d bins off, a sine's peak being
//! 4 |X| / N under it:
//!
//! ```text
//! level = 4 |X(k)| / (N H(d)),   H(d) = sinc(d) / (1 - d^2)
//! ``` Its amplitude is the
//! louder side and its pan the balance the render undoes:
//!
//! ```text
//! amplitude = max(left, right)
//! pan       = right / left - 1    where left is louder
//!           = 1 - left / right    otherwise
//! ```
//!
//! A peak is kept where it is above -100 dB, above the floor below the loudest peak at that hop,
//! and not where a peak within six bins is 30 dB louder: Hann's sidelobes, -31 dB at 2.5 bins and
//! falling, are not partials. At most [`MOST_PEAKS`] are kept at a hop, the loudest.
//!
//! Peaks are joined into tracks hop by hop, the loudest first, each to the nearest peak of the
//! hop before not yet joined, within three quarters of a bin of its band or 1.5 percent, the
//! larger; a peak joined to none begins a track. Each hop's peaks are kept in the order of their
//! tracks, so two hops are read together in one pass.
//!
//! The hops are worked out on as many threads as the machine has less five, so the analysis
//! leaves room for what else runs, a screen reader above all; the tracks are joined on one. The
//! result is the same whatever the threads.

use std::f64::consts::TAU;

use crate::fft::{Complex, ComplexFft, Direction};

/// The most peaks kept at a hop: as many as a render may hold.
pub const MOST_PEAKS: usize = 8192;

/// The bands, each its lowest frequency and its window's length in seconds.
const BANDS: [(f32, f64); 4] = [(0.0, 0.170), (200.0, 0.085), (800.0, 0.043), (3200.0, 0.021)];

/// The quietest a peak may be, as an amplitude: -100 dB.
const QUIETEST: f32 = 1e-5;

/// A sidelobe: within so many bins of a peak louder by so many dB.
const SIDELOBE_BINS: f32 = 6.0;
const SIDELOBE_DB: f32 = 30.0;

/// How far a track may move from one hop to the next: so much of a bin of its band, or so much of
/// its frequency, the larger.
const JOIN_BINS: f32 = 0.75;
const JOIN_SHARE: f32 = 0.015;

/// A recording analysed: every hop's peaks, each of a track, in the order of their tracks.
#[derive(Clone, Debug, Default)]
pub struct Analysis {
    /// Seconds from one hop to the next; hop k looks at the recording about k hops in.
    pub hop: f64,
    /// Where each hop's peaks begin, and after the last, where they end.
    starts: Vec<u32>,
    pub track: Vec<u32>,
    pub frequency: Vec<f32>,
    pub amplitude: Vec<f32>,
    pub pan: Vec<f32>,
    /// The most peaks at any hop.
    pub most_peaks: usize,
    /// How many tracks there are.
    pub tracks: u32,
}

/// One hop's peaks, in the order of their tracks.
#[derive(Clone, Copy, Debug)]
pub struct Hop<'a> {
    pub track: &'a [u32],
    pub frequency: &'a [f32],
    pub amplitude: &'a [f32],
    pub pan: &'a [f32],
}

impl Hop<'_> {
    pub fn len(&self) -> usize {
        self.track.len()
    }

    pub fn is_empty(&self) -> bool {
        self.track.is_empty()
    }
}

/// A peak as found, before it is joined.
#[derive(Clone, Copy, Debug)]
struct Peak {
    frequency: f32,
    left: f32,
    right: f32,
    /// The width of a bin of its band, in hertz.
    bin: f32,
}

impl Peak {
    fn amplitude(&self) -> f32 {
        self.left.max(self.right)
    }
}

impl Analysis {
    /// How many hops there are.
    pub fn hops(&self) -> usize {
        self.starts.len().saturating_sub(1)
    }

    /// Hop `k`'s peaks; none past the last.
    pub fn at(&self, k: usize) -> Hop<'_> {
        if k + 1 >= self.starts.len() {
            return Hop { track: &[], frequency: &[], amplitude: &[], pan: &[] };
        }
        let range = self.starts[k] as usize..self.starts[k + 1] as usize;
        Hop {
            track: &self.track[range.clone()],
            frequency: &self.frequency[range.clone()],
            amplitude: &self.amplitude[range.clone()],
            pan: &self.pan[range],
        }
    }

    /// Bytes it holds.
    pub fn memory(&self) -> usize {
        self.starts.len() * 4 + self.track.len() * 16
    }

    /// A recording of one channel or two, at `rate`, analysed, its peaks kept down to `floor` dB
    /// below the loudest at each hop.
    pub fn of(channels: &[&[f32]], rate: f64, floor: f32) -> Self {
        let frames = channels.first().map_or(0, |c| c.len());
        let (left, right) = match channels {
            [] => (&[][..], &[][..]),
            [mono] => (*mono, *mono),
            [left, right, ..] => (*left, *right),
        };
        let windows: Vec<usize> = BANDS.iter().map(|&(_, seconds)| 1usize << (rate * seconds).log2().round() as u32).collect();
        let hop = (windows[3] / 4).max(1);
        let hops = frames.div_ceil(hop) + 1;
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).saturating_sub(5).max(1).min(hops.max(1));
        let each = hops.div_ceil(threads);
        let floor = 10f32.powf(-floor.abs() / 20.0);
        let mut found: Vec<Vec<Peak>> = Vec::with_capacity(hops);
        std::thread::scope(|scope| {
            let workers: Vec<_> = (0..threads)
                .map(|t| {
                    let windows = &windows;
                    scope.spawn(move || {
                        let mut looker = Looker::new(windows, rate);
                        (t * each..((t + 1) * each).min(hops))
                            .map(|k| looker.peaks(left, right, k * hop, floor))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            for worker in workers {
                found.extend(worker.join().expect("an analysis thread finishes"));
            }
        });
        let mut analysis = join(&found);
        analysis.hop = hop as f64 / rate;
        analysis
    }
}

/// What looks at the recording about one hop: a transform and a window for each band.
struct Looker {
    bands: Vec<Band>,
    rate: f64,
}

struct Band {
    fft: ComplexFft,
    window: Vec<f32>,
    data: Vec<Complex>,
    /// Left and right, and their power together, for each bin to half the length.
    left: Vec<Complex>,
    right: Vec<Complex>,
    decibels: Vec<f32>,
    lowest: f32,
    highest: f32,
}

impl Looker {
    fn new(windows: &[usize], rate: f64) -> Self {
        let bands = windows
            .iter()
            .enumerate()
            .map(|(at, &length)| {
                let half = length / 2;
                Band {
                    fft: ComplexFft::new(length.trailing_zeros(), Direction::Forward),
                    window: (0..length).map(|n| (0.5 - 0.5 * (TAU * n as f64 / length as f64).cos()) as f32).collect(),
                    data: vec![Complex::ZERO; length],
                    left: vec![Complex::ZERO; half + 1],
                    right: vec![Complex::ZERO; half + 1],
                    decibels: vec![0.0; half + 1],
                    lowest: BANDS[at].0,
                    highest: BANDS.get(at + 1).map_or(f32::INFINITY, |b| b.0),
                }
            })
            .collect();
        Self { bands, rate }
    }

    /// The peaks of the hop centred on frame `centre`, in rising frequency.
    fn peaks(&mut self, left: &[f32], right: &[f32], centre: usize, floor: f32) -> Vec<Peak> {
        let mut peaks = Vec::new();
        for band in &mut self.bands {
            band.peaks(left, right, centre, self.rate, &mut peaks);
        }
        let loudest = peaks.iter().map(Peak::amplitude).fold(0.0, f32::max);
        let least = (loudest * floor).max(QUIETEST);
        // Sidelobes: a peak with one within a few bins far louder than it.
        let kept: Vec<bool> = (0..peaks.len())
            .map(|at| {
                let p = peaks[at];
                if p.amplitude() < least {
                    return false;
                }
                let reach = SIDELOBE_BINS * p.bin;
                let louder = 10f32.powf(SIDELOBE_DB / 20.0) * p.amplitude();
                let near = |q: &Peak| (q.frequency - p.frequency).abs() <= reach && q.amplitude() > louder;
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

impl Band {
    fn peaks(&mut self, left: &[f32], right: &[f32], centre: usize, rate: f64, out: &mut Vec<Peak>) {
        let length = self.data.len();
        let half = length / 2;
        let start = centre as isize - half as isize;
        for (n, value) in self.data.iter_mut().enumerate() {
            let at = start + n as isize;
            let (l, r) = if at >= 0 && (at as usize) < left.len() {
                (left[at as usize], right[at as usize])
            } else {
                (0.0, 0.0)
            };
            *value = Complex::new(l * self.window[n], r * self.window[n]);
        }
        self.fft.run(&mut self.data);
        for k in 0..=half {
            let z = self.data[k];
            let w = self.data[(length - k) % length].conj();
            let l = (z + w).scale(0.5);
            let d = z - w;
            // (z - w) / 2i: divided by i is turned back a quarter.
            let r = Complex::new(d.im, -d.re).scale(0.5);
            self.left[k] = l;
            self.right[k] = r;
            self.decibels[k] = 10.0 * (l.re * l.re + l.im * l.im + r.re * r.re + r.im * r.im + 1e-30).log10();
        }
        let bin = (rate / length as f64) as f32;
        let scale = 4.0 / length as f32;
        let first = ((self.lowest / bin).floor() as usize).max(1);
        let last = ((self.highest / bin).ceil() as usize).min(half - 1);
        for k in first..=last {
            let (a, b, c) = (self.decibels[k - 1], self.decibels[k], self.decibels[k + 1]);
            if !(b > a && b >= c) {
                continue;
            }
            let bend = a - 2.0 * b + c;
            let shift = if bend < 0.0 { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) } else { 0.0 };
            let frequency = (k as f32 + shift) * bin;
            if frequency < self.lowest || frequency >= self.highest {
                continue;
            }
            // The bin is `shift` from the sine, where Hann's window hears it at sinc(d) / (1 - d^2).
            let heard = if shift == 0.0 {
                1.0
            } else {
                let d = std::f32::consts::PI * shift;
                d.sin() / d / (1.0 - shift * shift)
            };
            let side = |spectrum: &[Complex]| spectrum[k].abs() * scale / heard;
            out.push(Peak { frequency, left: side(&self.left), right: side(&self.right), bin });
        }
    }
}

/// Every hop's peaks joined into tracks.
fn join(found: &[Vec<Peak>]) -> Analysis {
    let mut analysis = Analysis { starts: Vec::with_capacity(found.len() + 1), ..Analysis::default() };
    analysis.starts.push(0);
    // The hop before: its peaks in rising frequency, and each one's track.
    let mut before: &[Peak] = &[];
    let mut before_tracks: Vec<u32> = Vec::new();
    let mut tracks: Vec<u32> = Vec::new();
    let mut claimed: Vec<bool> = Vec::new();
    let mut order: Vec<usize> = Vec::new();
    let mut hop: Vec<(u32, usize)> = Vec::new();
    for peaks in found {
        order.clear();
        order.extend(0..peaks.len());
        order.sort_by(|&a, &b| peaks[b].amplitude().total_cmp(&peaks[a].amplitude()).then(a.cmp(&b)));
        claimed.clear();
        claimed.resize(before.len(), false);
        tracks.clear();
        tracks.resize(peaks.len(), u32::MAX);
        for &at in &order {
            let p = peaks[at];
            let reach = (JOIN_BINS * p.bin).max(JOIN_SHARE * p.frequency);
            let near = before.partition_point(|q| q.frequency < p.frequency);
            let mut best: Option<(f32, usize)> = None;
            let mut look = |j: usize| {
                let distance = (before[j].frequency - p.frequency).abs();
                if distance > reach {
                    return false;
                }
                if !claimed[j] && best.is_none_or(|(d, _)| distance < d) {
                    best = Some((distance, j));
                }
                true
            };
            for j in near..before.len() {
                if !look(j) {
                    break;
                }
            }
            for j in (0..near).rev() {
                if !look(j) {
                    break;
                }
            }
            tracks[at] = match best {
                Some((_, j)) => {
                    claimed[j] = true;
                    before_tracks[j]
                }
                None => {
                    analysis.tracks += 1;
                    analysis.tracks - 1
                }
            };
        }
        hop.clear();
        hop.extend(tracks.iter().enumerate().map(|(at, &track)| (track, at)));
        hop.sort_unstable();
        for &(track, at) in &hop {
            let p = peaks[at];
            let amplitude = p.amplitude();
            let pan = if amplitude <= 0.0 {
                0.0
            } else if p.left >= p.right {
                p.right / p.left - 1.0
            } else {
                1.0 - p.left / p.right
            };
            analysis.track.push(track);
            analysis.frequency.push(p.frequency);
            analysis.amplitude.push(amplitude);
            analysis.pan.push(pan);
        }
        analysis.most_peaks = analysis.most_peaks.max(peaks.len());
        analysis.starts.push(analysis.track.len() as u32);
        before = peaks;
        before_tracks.clone_from(&tracks);
    }
    analysis
}

#[cfg(test)]
mod tests {
    use super::Analysis;

    const RATE: f64 = 48_000.0;

    fn sine(hertz: f64, amplitude: f32, seconds: f64) -> Vec<f32> {
        (0..(RATE * seconds) as usize)
            .map(|n| amplitude * (std::f64::consts::TAU * hertz * n as f64 / RATE).sin() as f32)
            .collect()
    }

    /// The peak nearest `hertz` at the hop in the middle.
    fn middle(analysis: &Analysis, hertz: f32) -> (f32, f32, f32, u32) {
        let hop = analysis.at(analysis.hops() / 2);
        let at = (0..hop.len())
            .min_by(|&a, &b| (hop.frequency[a] - hertz).abs().total_cmp(&(hop.frequency[b] - hertz).abs()))
            .expect("a peak");
        (hop.frequency[at], hop.amplitude[at], hop.pan[at], hop.track[at])
    }

    #[test]
    fn a_sine_in_each_band_is_found_at_its_frequency_and_level() {
        for hertz in [55.0, 440.0, 1500.0, 9000.0] {
            let wave = sine(hertz, 0.5, 1.0);
            let analysis = Analysis::of(&[&wave], RATE, 80.0);
            let (frequency, amplitude, pan, _) = middle(&analysis, hertz as f32);
            assert!((frequency / hertz as f32 - 1.0).abs() < 2e-3, "{frequency} for {hertz}");
            assert!((amplitude - 0.5).abs() < 0.01, "{amplitude} for {hertz}");
            assert!(pan.abs() < 1e-3);
            assert_eq!(analysis.at(analysis.hops() / 2).len(), 1, "no sidelobes at {hertz}");
        }
    }

    #[test]
    fn a_sine_is_one_track_from_hop_to_hop() {
        let wave = sine(440.0, 0.5, 1.0);
        let analysis = Analysis::of(&[&wave], RATE, 80.0);
        let track = middle(&analysis, 440.0).3;
        let hops = analysis.hops();
        for k in hops / 4..3 * hops / 4 {
            assert_eq!(analysis.at(k).track, [track], "hop {k}");
        }
    }

    #[test]
    fn left_and_right_are_told_apart_as_a_pan() {
        let (a, b) = (sine(440.0, 0.5, 1.0), sine(1000.0, 0.4, 1.0));
        let left: Vec<f32> = a.iter().zip(&b).map(|(a, b)| a + b).collect();
        let right: Vec<f32> = a.iter().zip(&b).map(|(a, b)| 0.5 * a + b).collect();
        let analysis = Analysis::of(&[&left, &right], RATE, 80.0);
        let (_, amplitude, pan, _) = middle(&analysis, 440.0);
        assert!((amplitude - 0.5).abs() < 0.01 && (pan + 0.5).abs() < 0.01, "{amplitude} at {pan}");
        let (_, amplitude, pan, _) = middle(&analysis, 1000.0);
        assert!((amplitude - 0.4).abs() < 0.01 && pan.abs() < 0.01, "{amplitude} at {pan}");
    }
}

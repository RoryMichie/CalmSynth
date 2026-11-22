//! Sound analysed as it comes: the analysis a recording is given whole, made a moment at a time
//! from sound still arriving, and read a fixed time behind it, the latency
//! (docs/engine/partials.md, section 10.13).
//!
//! Nothing here is new analysis: each step is the recording's ([`Analysis::of`]), done as soon as
//! the sound it needs has come, and what it gives is the same, peak for peak. What a recording
//! has that sound arriving does not is the future, and each step waits for as much of it as it
//! looks at:
//!
//! * **a moment's peaks,** or bins, for half its window to come; and half its band's hop more,
//!   so that the bands' transforms fall in different frames and their work is spread;
//! * **the floor,** for every band's peaks within 20 ms after it;
//! * **joining,** for nothing: a peak is joined to the tracks before it;
//! * **which tracks are noise,** for [`DECIDED`] moments after a track begins, by when a track
//!   still going has shown itself a partial, and one that has not has ended;
//! * **attacks,** for the onsets, found 0.1 s behind the sound, and for [`BACK`] moments, as far
//!   as a track is moved back to its attack;
//! * **bridging,** for the two moments a track may be lost.
//!
//! So the latency is 5 windows of the lowest band and a little for sines and noise, and one
//! window and a little for bins, which wait only for the floor ([`Live::latency`]). What is read
//! is kept for as long as the latency in rings, each band's moments in places of their own, and
//! nothing is allocated once it is made.
//!
//! One thing differs from a recording's: an onset is a peak of the flux above a share of the
//! loudest flux of the whole recording, and here of the loudest so far.
//!
//! Tracks are numbered by their band, the top four bits, and in the order they begin; after 2^28
//! in one band, days of sound, the analysis begins again.

use super::{
    Analysis, Band, Complex, ComplexFft, Cut, DOUBT, Direction, GAP, JOIN_BINS, JOIN_SHARE, Kept, LASTS, LOUDEST_REACH,
    LOUDEST_STEP, Looker, ONSET_HOP, ONSET_LENGTH, Open, Peak, QUIETEST, Rolling, RollingNoise, SINE_TEST_ABOVE, SINES,
    Settings, cuts, hann_after, noise_band,
};
use std::f64::consts::TAU;

/// How many moments after a track begins it is said to be a partial or noise. A track still
/// joined 22 moments on has had its third sine, as it may go on by peaks that are not sines for
/// eight moments running and be lost for two; one that is not has ended, and is known to have
/// four moments later. So nothing is decided otherwise than a recording's whole length would.
const DECIDED: usize = 26;
/// How many moments a track's last peak may be after its first and it be noise yet.
const SPAN: usize = 22;
/// How many moments back a track may be begun, at its attack: half a window and half a hop.
const BACK: usize = 5;
/// Samples spare in the latency, a frame of the engine's.
const SPARE: usize = 64;
/// How many onsets are kept, and for how long behind what is read, in seconds beyond a window.
const ONSETS: usize = 256;
/// The bits of a track's number that count it within its band.
const COUNT_BITS: u32 = 28;
const COUNT: u32 = (1 << COUNT_BITS) - 1;

/// A band's moments, the last so many, each in a place of its own.
struct Moments<T> {
    items: Box<[T]>,
    lens: Box<[u32]>,
    most: usize,
}

impl<T: Copy + Default> Moments<T> {
    fn new(moments: usize, most: usize) -> Self {
        Self {
            items: vec![T::default(); moments * most].into_boxed_slice(),
            lens: vec![0; moments].into_boxed_slice(),
            most,
        }
    }

    fn memory(moments: usize, most: usize) -> usize {
        moments * most * std::mem::size_of::<T>() + moments * std::mem::size_of::<u32>()
    }

    fn place(&self, k: usize) -> usize {
        k % self.lens.len()
    }

    fn at(&self, k: usize) -> &[T] {
        let place = self.place(k);
        &self.items[place * self.most..place * self.most + self.lens[place] as usize]
    }

    fn at_mut(&mut self, k: usize) -> &mut [T] {
        let place = self.place(k);
        &mut self.items[place * self.most..place * self.most + self.lens[place] as usize]
    }

    /// The whole of moment `k`'s place, and how much of it is in use.
    fn whole(&mut self, k: usize) -> (&mut [T], &mut u32) {
        let place = self.place(k);
        (&mut self.items[place * self.most..(place + 1) * self.most], &mut self.lens[place])
    }

    /// Adds to moment `k`, unless its place is full.
    fn push(&mut self, k: usize, item: T) {
        let (items, len) = self.whole(k);
        if (*len as usize) < items.len() {
            items[*len as usize] = item;
            *len += 1;
        }
    }

    fn forget(&mut self) {
        self.lens.fill(0);
    }
}

/// What is known of a track until it is decided: how many of its peaks were sines, how many
/// moments it has lasted, and whether it began below where every track is a partial.
#[derive(Clone, Copy, Debug, Default)]
struct Record {
    sines: u8,
    lasts: u8,
    low: bool,
}

impl Record {
    fn real(&self) -> bool {
        self.low || (usize::from(self.sines) >= SINES && usize::from(self.lasts) >= LASTS)
    }
}

/// One band as its sound comes.
struct Stream {
    hop: usize,
    window: usize,
    looker: Looker,
    /// The critical bands of noise it holds, from and to.
    noise: (usize, usize),
    /// Its tracks' first number; for bins, how many to a side.
    first: u32,
    side: u32,
    /// The peaks of the moments found and not yet joined, and what a moment's are found in.
    found: Moments<Peak>,
    scratch: Vec<Peak>,
    /// The peaks of the moments joined and not yet given, by their tracks.
    kept: Moments<Kept>,
    /// The next moment to find, to join, to decide, and to give.
    finds: usize,
    joins: usize,
    decides: usize,
    gives: usize,
    /// Joining: the tracks that may yet be joined, and what joining a moment works in.
    open: Vec<Open>,
    still: Vec<Open>,
    claimed: Vec<bool>,
    order: Vec<u32>,
    joined: Vec<(u32, u32)>,
    /// How many tracks have begun; how many had when each moment was joined; and each track's
    /// record, until it is decided.
    next: u32,
    born: Box<[u32]>,
    records: Box<[Record]>,
}

/// How a band's rings are sized.
struct Sizes {
    most_found: usize,
    most_kept: usize,
    found: usize,
    kept: usize,
    given: usize,
    noise: usize,
    records: usize,
}

impl Sizes {
    fn of(cut: &Cut, lags: &Lags, rate: f64, bins: bool) -> Self {
        let hop = (cut.window / 8).max(1);
        let most_found = if bins { Looker::most_bins(cut, rate) } else { Looker::most_peaks(cut, rate) };
        // Beside a moment's own peaks, those of tracks bridged across it and begun back at it.
        let most_kept = most_found + (most_found / 4).max(8);
        let found = (lags.joined + SPARE).div_ceil(hop) + 4;
        let kept = if bins { 0 } else { DECIDED + BACK + lags.onsets.div_ceil(hop) + 8 };
        let given = lags.latency.div_ceil(hop) + 8;
        Self {
            most_found,
            most_kept,
            found,
            kept,
            given,
            noise: given + found + kept,
            records: if bins { 0 } else { (kept * most_found).next_power_of_two() },
        }
    }
}

/// How far behind the sound each step is, in samples.
struct Lags {
    /// A moment joined: every band's peaks within the floor's reach after it found.
    joined: usize,
    /// The onsets.
    onsets: usize,
    /// What is read.
    latency: usize,
}

impl Lags {
    fn of(cuts: &[Cut], rate: f64, bins: bool) -> Self {
        let window = cuts.iter().map(|cut| cut.window).max().unwrap_or(64);
        let hop = (window / 8).max(1);
        let step = (rate * LOUDEST_STEP).ceil() as usize;
        let found = window / 2 + hop / 2;
        let joined = found + (LOUDEST_REACH + 2) * step;
        let onsets = ONSET_HOP * (reach(rate) + 2);
        // What is read looks two moments ahead of where it is, and the noise a step.
        let latency = if bins {
            // Bins are given once joined; and their phases, moved, ask whether an onset is within
            // half a window of the moment after.
            (joined + 2 * hop).max(onsets + 2 * hop + window / 2) + step + SPARE
        } else {
            (joined + DECIDED * hop).max(onsets + hop) + (BACK + 2) * hop + step + SPARE
        };
        Self { joined, onsets, latency }
    }
}

/// How many frames of flux each side of one its median is taken over.
fn reach(rate: f64) -> usize {
    ((0.1 * rate) as usize / ONSET_HOP).max(1)
}

/// Onsets found as the sound comes, as a recording's are: by spectral flux, a peak of it above
/// 1.5 times the median about it and a share of the loudest so far, the sound's power rising.
struct Detector {
    fft: ComplexFft,
    window: Box<[f32]>,
    data: Box<[Complex]>,
    before: Box<[f32]>,
    /// The flux and the power of the last frames, frame k at place k modulo their length.
    flux: Box<[f32]>,
    energy: Box<[f32]>,
    sorted: Vec<f32>,
    /// The next frame to hear and the next to judge; the last onset; the loudest flux so far.
    next: usize,
    judged: usize,
    last: Option<usize>,
    loudest: f32,
    reach: usize,
    apart: usize,
}

impl Detector {
    fn new(rate: f64) -> Self {
        let reach = reach(rate);
        let kept = (2 * reach + 4).next_power_of_two();
        Self {
            fft: ComplexFft::new(ONSET_LENGTH.trailing_zeros(), Direction::Forward),
            window: (0..ONSET_LENGTH)
                .map(|j| (0.5 - 0.5 * (TAU * j as f64 / ONSET_LENGTH as f64).cos()) as f32)
                .collect(),
            data: vec![Complex::ZERO; ONSET_LENGTH].into_boxed_slice(),
            before: vec![0.0; ONSET_LENGTH / 2].into_boxed_slice(),
            flux: vec![0.0; kept].into_boxed_slice(),
            energy: vec![0.0; kept].into_boxed_slice(),
            sorted: Vec::with_capacity(2 * reach + 1),
            next: 0,
            judged: 1,
            last: None,
            loudest: 0.0,
            reach,
            apart: (0.05 * rate) as usize / ONSET_HOP,
        }
    }

    fn memory(rate: f64) -> usize {
        let reach = reach(rate);
        let kept = (2 * reach + 4).next_power_of_two();
        let (float, complex) = (std::mem::size_of::<f32>(), std::mem::size_of::<Complex>());
        ONSET_LENGTH / 2 * complex
            + ONSET_LENGTH * std::mem::size_of::<u32>()
            + ONSET_LENGTH * float
            + ONSET_LENGTH * complex
            + ONSET_LENGTH / 2 * float
            + 2 * kept * float
            + (2 * reach + 1) * float
    }

    fn forget(&mut self) {
        self.before.fill(0.0);
        self.next = 0;
        self.judged = 1;
        self.last = None;
        self.loudest = 0.0;
    }

    /// Hears what has come, `written` samples in all, the last of them in `left` and `right`,
    /// and adds the onsets it finds, in seconds, to `onsets`.
    fn hear(&mut self, written: usize, left: &[f32], right: &[f32], rate: f64, onsets: &mut Vec<f64>) {
        let mask = left.len() - 1;
        let kept = self.flux.len() - 1;
        while written >= self.next * ONSET_HOP + ONSET_LENGTH / 2 {
            let k = self.next;
            for (j, value) in self.data.iter_mut().enumerate() {
                let at = (k * ONSET_HOP + j) as isize - ONSET_LENGTH as isize / 2;
                let x = if at >= 0 { 0.5 * (left[at as usize & mask] + right[at as usize & mask]) } else { 0.0 };
                *value = Complex::new(x * self.window[j], 0.0);
            }
            self.fft.run(&mut self.data);
            let (mut sum, mut power) = (0.0, 0.0);
            for (bin, last) in self.before.iter_mut().enumerate() {
                let size = self.data[bin].abs();
                let level = (1.0 + 100.0 * size).ln();
                sum += (level - *last).max(0.0);
                *last = level;
                power += size * size;
            }
            self.flux[k & kept] = sum;
            self.energy[k & kept] = power;
            self.loudest = self.loudest.max(sum);
            self.next += 1;
        }
        while self.judged + self.reach < self.next {
            let k = self.judged;
            self.judged += 1;
            let flux = |at: usize| self.flux[at & kept];
            if !(flux(k) > flux(k - 1) && flux(k) >= flux(k + 1)) {
                continue;
            }
            self.sorted.clear();
            self.sorted.extend((k.saturating_sub(self.reach)..k + self.reach + 1).map(|at| self.flux[at & kept]));
            self.sorted.sort_unstable_by(f32::total_cmp);
            let median = self.sorted[self.sorted.len() / 2];
            let rising = self.energy[k & kept] > 1.2 * self.energy[k.saturating_sub(2) & kept];
            if rising && flux(k) > 1.5 * median + 0.05 * self.loudest && self.last.is_none_or(|l| k - l >= self.apart) {
                if onsets.len() == onsets.capacity() {
                    onsets.remove(0);
                }
                onsets.push((k * ONSET_HOP) as f64 / rate);
                self.last = Some(k);
            }
        }
    }

    /// The sample before which every onset is known.
    fn known(&self) -> usize {
        self.judged * ONSET_HOP
    }
}

/// Sound analysed as it comes.
pub struct Live {
    analysis: Analysis,
    /// How its bands are cut: kept, as nothing made with a module is freed while it lives.
    #[allow(dead_code)]
    cuts: Vec<Cut>,
    streams: Vec<Stream>,
    rate: f64,
    bins: bool,
    mono: bool,
    floor: f32,
    /// The last of the sound, sample n at place n modulo its length, and a window of it in order.
    left: Box<[f32]>,
    right: Box<[f32]>,
    linear: [Box<[f32]>; 2],
    written: usize,
    /// The loudest peak of any band in each step of the floor's, step s at place s modulo its
    /// length; and how many steps have been begun.
    loudest: Box<[f32]>,
    steps: usize,
    detector: Detector,
    latency: usize,
    longest: usize,
}

/// The step of the floor's a band's moment `k` is in, as a recording's.
fn step_of(k: usize, hop: usize, rate: f64) -> usize {
    ((k * hop) as f64 / rate / LOUDEST_STEP) as usize
}

fn input_length(window: usize) -> usize {
    (2 * window).max(4 * ONSET_LENGTH).next_power_of_two()
}

fn loudest_length(lags: &Lags, rate: f64) -> usize {
    let step = (rate * LOUDEST_STEP).floor().max(1.0) as usize;
    (lags.joined / step + 2 * LOUDEST_REACH + 16).next_power_of_two()
}

impl Live {
    /// How many samples behind the sound what is read is: the latency.
    pub fn latency(rate: f64, settings: &Settings) -> usize {
        Lags::of(&cuts(settings.layout, rate), rate, settings.bins).latency
    }

    /// Bytes [`Live::new`] allocates.
    pub fn memory(rate: f64, settings: &Settings) -> usize {
        let cuts = cuts(settings.layout, rate);
        let lags = Lags::of(&cuts, rate, settings.bins);
        let window = cuts.iter().map(|cut| cut.window).max().unwrap_or(64);
        let float = std::mem::size_of::<f32>();
        let mut bytes = cuts.len()
            * (std::mem::size_of::<Cut>()
                + std::mem::size_of::<Stream>()
                + std::mem::size_of::<Band>()
                + if settings.bins { 0 } else { std::mem::size_of::<RollingNoise>() });
        bytes += 2 * input_length(window) * float + 2 * window * float;
        bytes += loudest_length(&lags, rate) * float;
        bytes += Detector::memory(rate) + ONSETS * std::mem::size_of::<f64>();
        for cut in &cuts {
            let sizes = Sizes::of(cut, &lags, rate, settings.bins);
            bytes += Looker::memory(cut, rate);
            bytes += Moments::<Peak>::memory(sizes.found, sizes.most_found);
            bytes += sizes.most_found * std::mem::size_of::<Peak>();
            // What is given: six fields a peak, the bins' delays, and each moment's length.
            let fields = if settings.bins { 7 } else { 6 };
            bytes += sizes.given * sizes.most_kept * fields * float + sizes.given * std::mem::size_of::<u32>();
            if !settings.bins {
                bytes += Moments::<Kept>::memory(sizes.kept, sizes.most_kept);
                let (from, to) = cut.noise();
                bytes += sizes.noise * (to - from) * std::mem::size_of::<[f32; 2]>();
                let open = (GAP + 2) * sizes.most_found;
                bytes += 2 * open * std::mem::size_of::<Open>() + open * std::mem::size_of::<bool>();
                bytes += sizes.most_found * (std::mem::size_of::<u32>() + std::mem::size_of::<(u32, u32)>());
                bytes += sizes.kept * std::mem::size_of::<u32>() + sizes.records * std::mem::size_of::<Record>();
            }
        }
        bytes
    }

    /// An analysis of sound at `rate`, yet to come. With `mono`, the two sides are heard as one,
    /// their mean, which as bins is half the partials.
    pub fn new(rate: f64, settings: &Settings, mono: bool) -> Self {
        let bins = settings.bins;
        let cuts = cuts(settings.layout, rate);
        let lags = Lags::of(&cuts, rate, bins);
        let window = cuts.iter().map(|cut| cut.window).max().unwrap_or(64);
        let mut first = 0u32;
        let streams: Vec<Stream> = cuts
            .iter()
            .enumerate()
            .map(|(at, cut)| {
                let sizes = Sizes::of(cut, &lags, rate, bins);
                let side = (cut.window / 2 + 1) as u32;
                let numbered = if bins { first } else { (at as u32) << COUNT_BITS };
                first += 2 * side;
                let open = if bins { 0 } else { (GAP + 2) * sizes.most_found };
                let joining = if bins { 0 } else { sizes.most_found };
                Stream {
                    hop: (cut.window / 8).max(1),
                    window: cut.window,
                    looker: Looker::new(*cut, rate, settings.sine_test),
                    noise: if bins { (0, 0) } else { cut.noise() },
                    first: numbered,
                    side,
                    found: Moments::new(sizes.found, sizes.most_found),
                    scratch: Vec::with_capacity(sizes.most_found),
                    kept: Moments::new(sizes.kept, if bins { 0 } else { sizes.most_kept }),
                    finds: 0,
                    joins: 0,
                    decides: 0,
                    gives: 0,
                    open: Vec::with_capacity(open),
                    still: Vec::with_capacity(open),
                    claimed: Vec::with_capacity(open),
                    order: Vec::with_capacity(joining),
                    joined: Vec::with_capacity(joining),
                    next: 0,
                    born: vec![0; sizes.kept].into_boxed_slice(),
                    records: vec![Record::default(); sizes.records].into_boxed_slice(),
                }
            })
            .collect();
        let bands: Vec<Band> = cuts
            .iter()
            .map(|cut| {
                let sizes = Sizes::of(cut, &lags, rate, bins);
                let slots = sizes.given * sizes.most_kept;
                Band {
                    hop: (cut.window / 8).max(1) as f64 / rate,
                    lowest: cut.lowest,
                    window: cut.window,
                    starts: Vec::new(),
                    track: vec![0; slots],
                    frequency: vec![0.0; slots],
                    amplitude: vec![0.0; slots],
                    pan: vec![0.0; slots],
                    offset: vec![0.0; slots],
                    phase: vec![0.0; slots],
                    delay: if bins { vec![0.0; slots] } else { Vec::new() },
                    most_peaks: sizes.most_kept,
                    rolling: Some(Rolling {
                        moments: sizes.given,
                        most: sizes.most_kept,
                        lens: vec![0; sizes.given],
                        from: 0,
                        to: 0,
                    }),
                }
            })
            .collect();
        let rolling: Vec<RollingNoise> = if bins {
            Vec::new()
        } else {
            cuts.iter()
                .map(|cut| {
                    let sizes = Sizes::of(cut, &lags, rate, bins);
                    let (from, to) = cut.noise();
                    RollingNoise {
                        hop: (cut.window / 8).max(1),
                        first: from,
                        count: to - from,
                        moments: sizes.noise,
                        values: vec![[0.0; 2]; sizes.noise * (to - from)],
                        from: 0,
                        to: 0,
                    }
                })
                .collect()
        };
        let analysis = Analysis {
            bands,
            tracks: 0,
            seconds: f64::MAX,
            onsets: Vec::with_capacity(ONSETS),
            noise: Vec::new(),
            bins,
            rolling,
            rate,
        };
        let input = input_length(window);
        Self {
            analysis,
            streams,
            rate,
            bins,
            mono,
            floor: 10f32.powf(-settings.floor.abs() / 20.0),
            left: vec![0.0; input].into_boxed_slice(),
            right: vec![0.0; input].into_boxed_slice(),
            linear: [vec![0.0; window].into_boxed_slice(), vec![0.0; window].into_boxed_slice()],
            written: 0,
            loudest: vec![0.0; loudest_length(&lags, rate)].into_boxed_slice(),
            steps: 0,
            detector: Detector::new(rate),
            latency: lags.latency,
            longest: window,
            cuts,
        }
    }

    /// How many samples behind the sound what is read is, as [`Live::latency`] says.
    pub fn late(&self) -> usize {
        self.latency
    }

    /// The longest of its bands' windows, in samples.
    pub fn window(&self) -> usize {
        self.longest
    }

    /// An analysis with nothing in it, of the bands a live one at `rate` has, each with its
    /// window, its hop, and the most peaks a moment of it may hold: what sizes a player.
    pub fn outline(rate: f64, settings: &Settings) -> Analysis {
        let cuts = cuts(settings.layout, rate);
        let lags = Lags::of(&cuts, rate, settings.bins);
        let bands = cuts
            .iter()
            .map(|cut| Band {
                hop: (cut.window / 8).max(1) as f64 / rate,
                lowest: cut.lowest,
                window: cut.window,
                most_peaks: Sizes::of(cut, &lags, rate, settings.bins).most_kept,
                ..Band::default()
            })
            .collect();
        Analysis { bands, bins: settings.bins, ..Analysis::default() }
    }

    /// The analysis as it stands: its bands hold the moments about [`Live::position`], and its
    /// onsets and noise those about it.
    pub fn analysis(&self) -> &Analysis {
        &self.analysis
    }

    /// Where what is read is, in seconds of the sound since it began: the latency behind the
    /// last sample heard, and below 0 until as much has come.
    pub fn position(&self) -> f64 {
        (self.written as f64 - 1.0 - self.latency as f64) / self.rate
    }

    /// Whether every band holds the moments about [`Live::position`] that reading there looks at:
    /// always, by the latency.
    pub fn ready(&self) -> bool {
        let at = self.position();
        self.analysis.bands.iter().all(|band| {
            let k = (at / band.hop).floor() as isize;
            let rolling = band.rolling.as_ref().expect("a band of sound as it comes");
            k + 2 < rolling.to && (k - 1).max(0) >= rolling.from
        })
    }

    /// Forgets everything heard: as it was made.
    pub fn forget(&mut self) {
        self.left.fill(0.0);
        self.right.fill(0.0);
        self.written = 0;
        self.steps = 0;
        self.detector.forget();
        self.analysis.onsets.clear();
        for band in &mut self.analysis.bands {
            if let Some(rolling) = &mut band.rolling {
                (rolling.from, rolling.to) = (0, 0);
            }
        }
        for rolling in &mut self.analysis.rolling {
            (rolling.from, rolling.to) = (0, 0);
        }
        for stream in &mut self.streams {
            stream.found.forget();
            stream.kept.forget();
            (stream.finds, stream.joins, stream.decides, stream.gives) = (0, 0, 0, 0);
            stream.open.clear();
            stream.next = 0;
        }
    }

    /// Hears a sample of each side.
    #[inline]
    pub fn hear(&mut self, left: f32, right: f32) {
        let at = self.written & (self.left.len() - 1);
        (self.left[at], self.right[at]) = if self.mono {
            let mean = 0.5 * (left + right);
            (mean, mean)
        } else {
            (left, right)
        };
        self.written += 1;
    }

    /// Does what analysis the sound heard so far allows. Called at least every [`SPARE`]
    /// samples, what [`Live::position`] reads is there; it allocates nothing. Says whether the
    /// analysis began again, its tracks' numbers run out.
    pub fn advance(&mut self) -> bool {
        // Onsets long past what is read are let go.
        let old = self.position() - (self.longest as f64 / self.rate) - 0.5;
        let Self { analysis, streams, left, right, linear, loudest, detector, .. } = self;
        let (rate, written, bins) = (self.rate, self.written, self.bins);
        let gone = analysis.onsets.partition_point(|&onset| onset < old);
        if gone > 0 {
            analysis.onsets.drain(..gone);
        }
        detector.hear(written, left, right, rate, &mut analysis.onsets);

        // Each band's moments whose windows have come, and half a hop more.
        let mask = left.len() - 1;
        let steps_mask = loudest.len() - 1;
        for (at, stream) in streams.iter_mut().enumerate() {
            let (hop, window) = (stream.hop, stream.window);
            while written >= stream.finds * hop + window / 2 + hop / 2 {
                let k = stream.finds;
                stream.finds += 1;
                let start = (k * hop) as isize - (window / 2) as isize;
                for j in 0..window {
                    let n = start + j as isize;
                    let heard = n >= 0;
                    linear[0][j] = if heard { left[n as usize & mask] } else { 0.0 };
                    linear[1][j] = if heard { right[n as usize & mask] } else { 0.0 };
                }
                let (l, r) = (&linear[0][..window], &linear[1][..window]);
                if bins {
                    stream.looker.bins_into(l, r, window / 2, !self.mono, &mut stream.scratch);
                } else {
                    let noise = &mut analysis.rolling[at];
                    let place = (k % noise.moments) * noise.count;
                    let most = stream.found.most;
                    stream.looker.peaks_into(
                        l,
                        r,
                        window / 2,
                        hop,
                        most,
                        &mut stream.scratch,
                        &mut noise.values[place..place + noise.count],
                    );
                    noise.to = k as isize + 1;
                    noise.from = (noise.to - noise.moments as isize).max(0);
                }
                let (items, len) = stream.found.whole(k);
                let n = stream.scratch.len().min(items.len());
                items[..n].copy_from_slice(&stream.scratch[..n]);
                *len = n as u32;
                // The loudest of any band in its step.
                let step = step_of(k, hop, rate);
                while self.steps <= step {
                    loudest[self.steps & steps_mask] = 0.0;
                    self.steps += 1;
                }
                let most = stream.scratch.iter().map(Peak::amplitude).fold(0.0, f32::max);
                loudest[step & steps_mask] = loudest[step & steps_mask].max(most);
            }
        }
        // The steps every band has found all its moments of.
        let complete = streams.iter().map(|stream| step_of(stream.finds, stream.hop, rate)).min().unwrap_or(0);
        while self.steps < complete {
            loudest[self.steps & steps_mask] = 0.0;
            self.steps += 1;
        }

        let mut exhausted = false;
        for (at, stream) in streams.iter_mut().enumerate() {
            let band = &mut analysis.bands[at];
            // The floor, and joining: each moment whose steps about it are complete.
            while stream.joins < stream.finds {
                let k = stream.joins;
                let step = step_of(k, stream.hop, rate);
                if step + LOUDEST_REACH >= complete {
                    break;
                }
                stream.joins += 1;
                let about = (step.saturating_sub(LOUDEST_REACH)..=step + LOUDEST_REACH)
                    .map(|s| loudest[s & steps_mask])
                    .fold(0.0, f32::max);
                let least = (about * self.floor).max(QUIETEST);
                let (from, to) = stream.noise;
                let (items, len) = stream.found.whole(k);
                let mut kept = 0;
                for at_peak in 0..*len as usize {
                    let p = items[at_peak];
                    if p.amplitude() >= least {
                        items[kept] = p;
                        kept += 1;
                    } else if to > from {
                        // A peak under the floor is the noise's.
                        analysis.rolling[at].add(k, noise_band(p.frequency).clamp(from, to - 1) - from, &p);
                    }
                }
                *len = kept as u32;
                if bins {
                    stream.give_bins(k, band);
                } else {
                    stream.join(k, &mut analysis.rolling[at]);
                }
            }
            if bins {
                continue;
            }
            // Which tracks are noise, attacks, and what is given: a moment whose tracks have
            // had their time, the onsets before it known.
            while stream.decides + DECIDED < stream.joins
                && stream.decides * stream.hop + stream.hop / 2 + 1 < detector.known()
            {
                let s = stream.decides;
                stream.decides += 1;
                stream.decide(s, &analysis.onsets, rate, &mut analysis.rolling[at]);
                if s >= BACK {
                    stream.give(s - BACK, band);
                }
            }
            exhausted |= stream.next >= COUNT;
        }

        if exhausted {
            self.forget();
        }
        exhausted
    }
}

impl RollingNoise {
    /// Gives a peak's power to critical band `band` of moment `k`.
    fn add(&mut self, k: usize, band: usize, peak: &Peak) {
        if (k as isize) < self.from || (k as isize) >= self.to {
            return;
        }
        let at = &mut self.values[(k % self.moments) * self.count + band];
        at[0] += 0.5 * peak.left * peak.left;
        at[1] += 0.5 * peak.right * peak.right;
    }
}

impl Band {
    /// Begins moment `k` of a band of sound as it comes, of `len` peaks: where its first is.
    fn roll(&mut self, k: usize, len: usize) -> usize {
        let rolling = self.rolling.as_mut().expect("a band of sound as it comes");
        let place = k % rolling.moments;
        rolling.lens[place] = len as u32;
        rolling.to = k as isize + 1;
        rolling.from = (rolling.to - rolling.moments as isize).max(0);
        place * rolling.most
    }
}

impl Stream {
    /// Moment `k`'s bins given: each a track by its side and its bin.
    fn give_bins(&mut self, k: usize, band: &mut Band) {
        let (first, side) = (self.first, self.side);
        let bins = self.found.at_mut(k);
        bins.sort_unstable_by_key(|p| (p.side, p.at));
        let len = bins.len().min(band.most_peaks);
        let start = band.roll(k, len);
        for (at, p) in bins[..len].iter().enumerate() {
            band.track[start + at] = first + u32::from(p.side) * side + p.at as u32;
            band.frequency[start + at] = p.frequency;
            band.amplitude[start + at] = p.amplitude();
            band.pan[start + at] = p.pan();
            band.offset[start + at] = 0.0;
            band.delay[start + at] = p.offset;
            band.phase[start + at] = p.phase;
        }
    }

    /// Moment `k` given, in the order of its tracks.
    fn give(&mut self, k: usize, band: &mut Band) {
        let kept = self.kept.at_mut(k);
        kept.sort_unstable_by_key(|kept| kept.track);
        let len = kept.len().min(band.most_peaks);
        let start = band.roll(k, len);
        for (at, kept) in kept[..len].iter().enumerate() {
            band.track[start + at] = kept.track;
            band.frequency[start + at] = kept.frequency;
            band.amplitude[start + at] = kept.amplitude;
            band.pan[start + at] = kept.pan;
            band.offset[start + at] = kept.offset;
            band.phase[start + at] = kept.phase;
        }
        self.gives = k + 1;
    }

    /// A peak kept at moment `k`, counted to its track where that is not yet decided.
    fn keep(&mut self, k: usize, kept: Kept) {
        let count = kept.track & COUNT;
        if count >= self.born[self.decides % self.born.len()] {
            let record = &mut self.records[count as usize & (self.records.len() - 1)];
            if record.lasts == 0 {
                record.low = kept.frequency < SINE_TEST_ABOVE;
            }
            record.lasts = record.lasts.saturating_add(1);
            if kept.peak.is_some_and(|p| p.sine) {
                record.sines = record.sines.saturating_add(1);
            }
        }
        self.kept.push(k, kept);
    }

    /// Moment `k`'s peaks joined to the tracks before it, as a recording's are: the loudest
    /// first, each to the nearest of the tracks heard at the moment before or lost within the
    /// two before that. A peak that is no sine and joins none is the noise's.
    fn join(&mut self, k: usize, noise: &mut RollingNoise) {
        let moments = self.born.len();
        self.born[k % moments] = self.next;
        *self.kept.whole(k).1 = 0;
        // Tracks lost too long ago are let go; the rest, in rising frequency, may be joined.
        self.open.retain(|o| k - o.moment <= GAP + 1);
        self.open.sort_unstable_by(|a, b| a.last.frequency.total_cmp(&b.last.frequency).then(a.track.cmp(&b.track)));
        self.claimed.clear();
        self.claimed.resize(self.open.len(), false);
        let (from, to) = self.noise;
        let Self { found, open, claimed, order, joined, .. } = self;
        let peaks = found.at(k);
        order.clear();
        order.extend(0..peaks.len() as u32);
        order.sort_unstable_by(|&a, &b| {
            peaks[b as usize].amplitude().total_cmp(&peaks[a as usize].amplitude()).then(a.cmp(&b))
        });
        joined.clear();
        const NONE: u32 = u32::MAX;
        for &at in order.iter() {
            let p = peaks[at as usize];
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
            joined.push((at, best.map_or(NONE, |(_, _, j)| j as u32)));
        }
        self.still.clear();
        for place in 0..self.joined.len() {
            let (at, j) = self.joined[place];
            let p = self.found.at(k)[at as usize];
            let j = (j != NONE).then_some(j as usize);
            if j.is_none() && !p.sine {
                if to > from {
                    noise.add(k, noise_band(p.frequency).clamp(from, to - 1) - from, &p);
                }
                continue;
            }
            let doubt = match j {
                Some(j) if !p.sine => self.open[j].doubt + 1,
                _ => 0,
            };
            let track = match j {
                Some(j) => self.open[j].track,
                None => {
                    // A track begins: its record, anew.
                    let count = self.next;
                    self.next += 1;
                    self.records[count as usize & (self.records.len() - 1)] = Record::default();
                    self.first | (count & COUNT)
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
                let (was, lost) = (self.open[j].last, k - self.open[j].moment);
                for g in 1..lost {
                    let share = g as f32 / lost as f32;
                    let filled = Kept {
                        track,
                        frequency: was.frequency * (kept.frequency / was.frequency).powf(share),
                        amplitude: was.amplitude + (kept.amplitude - was.amplitude) * share,
                        pan: was.pan + (kept.pan - was.pan) * share,
                        offset: 0.0,
                        phase: 0.0,
                        peak: None,
                    };
                    self.keep(self.open[j].moment + g, filled);
                }
            }
            self.keep(k, kept);
            if self.still.len() < self.still.capacity() {
                self.still.push(Open { track, last: kept, moment: k, doubt });
            }
        }
        for (j, o) in self.open.iter().enumerate() {
            if !self.claimed[j] && self.still.len() < self.still.capacity() {
                self.still.push(*o);
            }
        }
        std::mem::swap(&mut self.open, &mut self.still);
    }

    /// The tracks begun at moment `s` decided: those with too few sines, or too short, are
    /// noise, their peaks its; the rest, where they began within half a window after an attack,
    /// are begun at it, as a recording's are.
    fn decide(&mut self, s: usize, onsets: &[f64], rate: f64, noise: &mut RollingNoise) {
        let moments = self.born.len();
        let (low, high) = (self.born[s % moments], self.born[(s + 1) % moments]);
        if low == high {
            return;
        }
        let (from, to) = self.noise;
        let records = self.records.len() - 1;
        for k in s..=(s + SPAN).min(self.joins - 1) {
            let Self { kept, records: record, .. } = self;
            let (items, len) = kept.whole(k);
            let mut left = 0;
            for at in 0..*len as usize {
                let kept = items[at];
                let count = kept.track & COUNT;
                if count >= low && count < high && !record[count as usize & records].real() {
                    if let (Some(p), true) = (kept.peak, to > from) {
                        noise.add(k, noise_band(p.frequency).clamp(from, to - 1) - from, &p);
                    }
                    continue;
                }
                items[left] = kept;
                left += 1;
            }
            *len = left as u32;
        }
        for at in 0..self.kept.at(s).len() {
            let count = self.kept.at(s)[at].track & COUNT;
            if count >= low && count < high {
                self.begin(s, at, onsets, rate);
            }
        }
    }

    /// The track whose first peak is the `at`-th of moment `s` begun at its attack, where it
    /// began within half a window after one: its levels at moments whose windows began before
    /// the attack raised by the share of the window that heard it, and its first peak moved back
    /// to the attack, its phase carried back along its frequency, the moments between filled.
    fn begin(&mut self, s: usize, at: usize, onsets: &[f64], rate: f64) {
        let (hop, window) = (self.hop as f64 / rate, self.window as f64 / rate);
        let kept = self.kept.at(s)[at];
        let begun = s as f64 * hop + f64::from(kept.offset);
        let before = onsets.partition_point(|&o| o <= begun);
        let Some(&onset) = before.checked_sub(1).and_then(|at| onsets.get(at)) else { return };
        let half = 0.5 * window;
        if begun - onset >= half {
            return;
        }
        let mut k = s;
        while k < self.joins && (k as f64 * hop - half) < onset {
            let u = (onset - (k as f64 * hop - half)) / window;
            let heard = hann_after(u).max(0.25) as f32;
            if let Some(found) = self.kept.at_mut(k).iter_mut().find(|m| m.track == kept.track) {
                found.amplitude /= heard;
            }
            k += 1;
        }
        let first_peak = self.kept.at(s)[at];
        let reached = ((onset / hop).round() as usize).min(s);
        // No further back than what is yet to be given, which by [`BACK`] it never is.
        let k_onset = reached.max(self.gives);
        let offset = if k_onset == reached { (onset - k_onset as f64 * hop) as f32 } else { 0.0 };
        if k_onset == s {
            self.kept.at_mut(s)[at].offset = offset;
            return;
        }
        for k in k_onset..s {
            let back = (s - k) as f64 * hop;
            let phase = (f64::from(first_peak.phase) - f64::from(first_peak.frequency) * back).rem_euclid(1.0) as f32;
            self.kept
                .push(k, Kept { offset: if k == k_onset { offset } else { 0.0 }, phase, peak: None, ..first_peak });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Analysis, Layout, NOISE_BANDS, Settings};
    use super::{COUNT, Live};

    const RATE: f64 = 48_000.0;

    /// Two and a half seconds, left and right: silence, then a chord struck at once and dying
    /// away, a quieter note joining it, a sine gliding, and hiss throughout the notes.
    fn sound() -> (Vec<f32>, Vec<f32>) {
        let mut z: u64 = 0x5eed_1234;
        let mut noise = move || {
            z ^= z << 13;
            z ^= z >> 7;
            z ^= z << 17;
            (z >> 40) as f32 / (1u64 << 23) as f32 - 1.0
        };
        let (mut left, mut right) = (Vec::new(), Vec::new());
        let mut glide = 0.0f64;
        for n in 0..120_000 {
            let t = n as f64 / RATE;
            let sine = |hertz: f64, from: f64| {
                if t < from { 0.0 } else { (std::f64::consts::TAU * hertz * (t - from)).sin() }
            };
            let chord = (-(t - 0.3).max(0.0) / 0.8).exp()
                * (0.3 * sine(110.0, 0.3)
                    + 0.25 * sine(523.0, 0.3)
                    + 0.2 * sine(2093.0, 0.3)
                    + 0.1 * sine(7040.0, 0.3));
            let joining = 0.08 * sine(880.0, 1.2);
            glide += (900.0 + 600.0 * t) / RATE;
            let gliding = if t >= 0.3 { 0.05 * (std::f64::consts::TAU * glide).sin() } else { 0.0 };
            let hiss = if t >= 0.3 { 0.01 * noise() } else { 0.0 };
            left.push((chord + joining + gliding) as f32 + hiss);
            right.push((0.5 * chord + joining) as f32 + 0.5 * hiss);
        }
        (left, right)
    }

    /// Every moment a live analysis of `left` and `right` gives, band by band, each peak's track
    /// within its band, frequency, amplitude, pan, offset, phase, and delay; the noise every
    /// 10 ms of what was read; and the onsets.
    #[allow(clippy::type_complexity)]
    fn live(
        left: &[f32],
        right: &[f32],
        settings: &Settings,
    ) -> (Vec<Vec<Vec<(u32, [f32; 6])>>>, Vec<(f64, [[f32; 2]; NOISE_BANDS])>, Vec<f64>) {
        let mut live = Live::new(RATE, settings, false);
        assert_eq!(live.latency, Live::latency(RATE, settings));
        let bands = live.analysis().bands.len();
        let mut given: Vec<Vec<Vec<(u32, [f32; 6])>>> = vec![Vec::new(); bands];
        let (mut noise, mut onsets) = (Vec::new(), Vec::new());
        for n in 0..left.len() {
            live.hear(left[n], right[n]);
            // Frames a little uneven, as a note played again makes them.
            if n % 64 == 0 || n % 1000 == 7 {
                assert!(!live.advance());
                if live.position() >= 0.0 {
                    assert!(live.ready(), "not ready {n} samples in");
                }
                for (at, band) in live.analysis().bands.iter().enumerate() {
                    let to = band.rolling.as_ref().unwrap().to as usize;
                    while given[at].len() < to {
                        let moment = band.at(given[at].len() as isize);
                        given[at].push(
                            (0..moment.len())
                                .map(|i| {
                                    (
                                        moment.track[i],
                                        [
                                            moment.frequency[i],
                                            moment.amplitude[i],
                                            moment.pan[i],
                                            moment.offset[i],
                                            moment.phase[i],
                                            moment.delay.get(i).copied().unwrap_or(0.0),
                                        ],
                                    )
                                })
                                .collect(),
                        );
                    }
                }
                for onset in &live.analysis().onsets {
                    if onsets.last().is_none_or(|last| onset > last) {
                        onsets.push(*onset);
                    }
                }
                if n % 640 == 0 && live.position() >= 0.0 {
                    let mut heard = [[0.0f32; 2]; NOISE_BANDS];
                    live.analysis().noise_at(live.position(), &mut heard);
                    noise.push((live.position(), heard));
                }
            }
        }
        (given, noise, onsets)
    }

    fn same(settings: &Settings) {
        let (left, right) = sound();
        let whole = Analysis::of(&[&left, &right], RATE, settings);
        let (given, noise, onsets) = live(&left, &right, settings);
        assert!(!whole.onsets.is_empty() && onsets == whole.onsets, "{onsets:?} live, {:?} whole", whole.onsets);
        let mut first = 0u32;
        let (mut peaks, mut moments) = (0, 0);
        for (at, band) in whole.bands.iter().enumerate() {
            assert!(given[at].len() > 20, "band {at} gave {} moments", given[at].len());
            for (k, moment) in given[at].iter().enumerate() {
                let was = band.at(k as isize);
                assert_eq!(moment.len(), was.len(), "band {at}, moment {k}");
                for (i, (track, fields)) in moment.iter().enumerate() {
                    let numbered = if settings.bins { *track } else { (track & COUNT) + first };
                    assert_eq!(numbered, was.track[i], "band {at}, moment {k}, peak {i}");
                    let expected = [
                        was.frequency[i],
                        was.amplitude[i],
                        was.pan[i],
                        was.offset[i],
                        was.phase[i],
                        was.delay.get(i).copied().unwrap_or(0.0),
                    ];
                    assert_eq!(fields.map(f32::to_bits), expected.map(f32::to_bits), "band {at}, moment {k}, peak {i}");
                }
                peaks += moment.len();
                moments += 1;
            }
            first += band.track.iter().map(|&t| t + 1 - first).max().unwrap_or(0);
        }
        assert!(peaks > 10_000, "{peaks} peaks in {moments} moments");
        if !settings.bins {
            assert!(noise.len() > 50);
            let mut any = false;
            for (seconds, heard) in &noise {
                let mut expected = [[0.0f32; 2]; NOISE_BANDS];
                whole.noise_at(*seconds, &mut expected);
                // To a few parts in a million: the peaks that are noise give their power in
                // another order, as their tracks are decided.
                for band in 0..NOISE_BANDS {
                    for side in 0..2 {
                        let (was, is) = (expected[band][side], heard[band][side]);
                        assert!((was - is).abs() <= 1e-5 * was.abs(), "the noise {seconds} s in: {is} for {was}");
                    }
                }
                any |= heard.iter().any(|band| band[0] > 0.0);
            }
            assert!(any, "no noise was heard");
        }
    }

    #[test]
    fn sound_as_it_comes_is_analysed_as_a_recording_of_it_is_in_four_bands() {
        same(&Settings::default());
    }

    #[test]
    fn sound_as_it_comes_is_analysed_as_a_recording_of_it_is_in_octaves() {
        same(&Settings { layout: Layout::Octaves { cycles: 4.0 }, ..Settings::default() });
    }

    #[test]
    fn sound_as_it_comes_is_analysed_as_a_recording_of_it_is_as_bins() {
        same(&Settings { bins: true, ..Settings::default() });
    }

    #[test]
    fn forgotten_it_hears_as_it_did_at_first() {
        let (left, right) = sound();
        let settings = Settings::default();
        let mut live = Live::new(RATE, &settings, false);
        let heard = |live: &mut Live| {
            let mut sum = 0.0f64;
            for n in 0..60_000 {
                live.hear(left[n], right[n]);
                if n % 64 == 0 {
                    live.advance();
                }
            }
            for band in &live.analysis().bands {
                let k = (live.position() / band.hop) as isize;
                sum += band.at(k).amplitude.iter().map(|a| f64::from(*a)).sum::<f64>();
            }
            sum
        };
        let first = heard(&mut live);
        live.forget();
        assert!(live.position() < 0.0);
        assert_eq!(heard(&mut live), first);
        assert!(first > 0.0);
    }
}

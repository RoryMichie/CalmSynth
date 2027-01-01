//! The instruments of a recording that plays several, a jingle's bass, lead, chords, and drums,
//! each taken out by itself to be modelled alone (docs/cli/separate.md). Nothing is learnt: each
//! is found from what its partials do.
//!
//! The recording is read in windows of about 70 ms, an eighth of one apart. What holds still
//! through time and what holds still across frequency are told apart first, by medians each way
//! (Fitzgerald, 2010): a tone's partials are lines along time, a hit is a line up the spectrum.
//!
//! In what holds still, every window's notes are found one at a time, the loudest first: the
//! pitch whose harmonics stand highest, each heard as the square root of its level so that one
//! loud partial does not make a note of its own, and taken out before the next is looked for
//! (Klapuri, 2006). A pitch whose harmonics are all at even, or all at third, places of another
//! is that one an octave or a twelfth down, and is passed over. A harmonic far louder than those
//! around it is shared: the note takes only what its neighbours say it has, and leaves the rest
//! to a note above whose partial falls there too.
//!
//! Notes of one window are joined to those of the next within a semitone, a new one begun where
//! it is struck again; and notes are gathered into instruments by how alike they are: the balance
//! of their first eight harmonics in dB against their loudest, and of their harmonics in bands a
//! third of an octave wide, where an instrument's body keeps its colour whatever the note; how far
//! apart they lie, in octaves; how fast they die and begin; and a note that begins as another
//! ends, near it in pitch, is nearer still, as a line one instrument plays. The pairs alike are joined first, and the joining
//! stops where the nearest two left differ by more than [`APART`].
//!
//! Hits are found where the spectrum that holds still across frequency rises, and gathered by
//! the shape of their spectra in a third of an octave; each kind's mean spectrum is then held
//! fixed while its loudness through time is fitted to the hits (non-negative factorisation with
//! its spectra given), so that a kick under a hat is still a kick.
//!
//! Each instrument is heard through a mask on both channels' spectra: each of its partials
//! where its notes put it, as a window's lobe, its share of what is there; its hits' share of
//! what is struck. Everything no instrument takes is the rest, and the instruments and the rest
//! add up to the recording.

use std::f64::consts::PI;

use crate::imitate::fft;

/// The longest recording taken apart, in seconds.
pub const MOST_SECONDS: f64 = 90.0;
/// How unalike two gatherings of notes may be and still be one instrument.
const APART: f64 = 1.2;
/// The most instruments of tones, and of hits.
const MOST_TONES: usize = 5;
const MOST_HITS: usize = 4;
/// The most notes in one window.
const MOST_VOICES: usize = 8;
/// Harmonics a note is heard by, and those its balance is compared by.
const HARMONICS: usize = 20;
const BALANCE: usize = 8;
/// A note's quietest level, in dB below the recording's loudest partial.
const FLOOR_DB: f64 = 55.0;
/// The shortest note kept, in windows.
const SHORTEST: usize = 3;
/// Bands a note's tone colour is compared in.
const BANDS: usize = 24;

/// What an instrument plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Bass,
    Lead,
    Chords,
    Tone,
    Kick,
    Snare,
    Hats,
    Drum,
    Rest,
}

impl Role {
    fn name(self) -> &'static str {
        match self {
            Role::Bass => "Bass",
            Role::Lead => "Lead",
            Role::Chords => "Chords",
            Role::Tone => "Tone",
            Role::Kick => "Kick",
            Role::Snare => "Snare",
            Role::Hats => "Hats",
            Role::Drum => "Drum",
            Role::Rest => "Everything else",
        }
    }
}

/// One instrument taken out: its name, what it plays, how much of the recording's power it has,
/// how many notes or hits, its lowest and highest notes, and its sound.
pub struct Part {
    pub name: String,
    pub role: Role,
    pub share: f64,
    pub notes: usize,
    pub lowest: Option<u8>,
    pub highest: Option<u8>,
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

impl Part {
    /// A line saying it: "Bass, C2 to A2, 24 notes, 31 percent of the sound".
    pub fn said(&self) -> String {
        let mut said = self.name.clone();
        match (self.lowest, self.highest) {
            (Some(low), Some(high)) if low == high => said += &format!(", {}", crate::imitate::key_name(low)),
            (Some(low), Some(high)) => {
                said += &format!(", {} to {}", crate::imitate::key_name(low), crate::imitate::key_name(high));
            }
            _ => {}
        }
        if self.notes > 0 {
            let what =
                if matches!(self.role, Role::Kick | Role::Snare | Role::Hats | Role::Drum) { "hit" } else { "note" };
            said += &format!(", {} {what}{}", self.notes, if self.notes == 1 { "" } else { "s" });
        }
        let percent = (self.share * 100.0).round();
        if percent < 1.0 {
            said += ", under 1 percent of the sound";
        } else {
            said += &format!(", {percent} percent of the sound");
        }
        said
    }
}

/// The windows the recording is read in.
struct Grid {
    size: usize,
    hop: usize,
    bins: usize,
    frames: usize,
    bin: f64,
    rate: f64,
    window: Vec<f64>,
}

impl Grid {
    fn new(rate: f64, length: usize) -> Self {
        let size = ((0.07 * rate) as usize).next_power_of_two().max(256);
        let hop = size / 8;
        let window = (0..size).map(|j| 0.5 - 0.5 * (2.0 * PI * j as f64 / size as f64).cos()).collect();
        Self { size, hop, bins: size / 2 + 1, frames: length.div_ceil(hop) + 1, bin: rate / size as f64, rate, window }
    }

    /// The first sample of window `t`, which may be before the recording.
    fn first(&self, t: usize) -> isize {
        (t * self.hop) as isize - (self.size / 2) as isize
    }

    /// Window `t` of `x`, transformed.
    fn transform(&self, x: &[f32], t: usize, re: &mut [f64], im: &mut [f64]) {
        let first = self.first(t);
        for j in 0..self.size {
            let at = first + j as isize;
            re[j] = if at >= 0 && (at as usize) < x.len() { f64::from(x[at as usize]) * self.window[j] } else { 0.0 };
            im[j] = 0.0;
        }
        fft(re, im);
    }

    fn magnitudes(&self, x: &[f32]) -> Vec<f32> {
        let mut re = vec![0.0; self.size];
        let mut im = vec![0.0; self.size];
        let mut out = vec![0.0f32; self.frames * self.bins];
        for t in 0..self.frames {
            self.transform(x, t, &mut re, &mut im);
            for b in 0..self.bins {
                out[t * self.bins + b] = (re[b] * re[b] + im[b] * im[b]).sqrt() as f32;
            }
        }
        out
    }
}

/// The median of `values`, which it reorders.
fn median(values: &mut [f32]) -> f32 {
    let middle = values.len() / 2;
    *values.select_nth_unstable_by(middle, f32::total_cmp).1
}

/// What holds still through time and what holds still across frequency: each bin's median over
/// about 100 ms, shorter than a fast note, and each window's over about 180 Hz.
fn still(grid: &Grid, magnitudes: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let (frames, bins) = (grid.frames, grid.bins);
    let along = ((0.1 * grid.rate / grid.hop as f64) as usize / 2).max(2);
    let across = ((180.0 / grid.bin) as usize / 2).max(2);
    let mut held = vec![0.0f32; frames * bins];
    let mut struck = vec![0.0f32; frames * bins];
    let mut scratch = Vec::with_capacity(2 * along.max(across) + 1);
    for b in 0..bins {
        for t in 0..frames {
            scratch.clear();
            for u in t.saturating_sub(along)..(t + along + 1).min(frames) {
                scratch.push(magnitudes[u * bins + b]);
            }
            held[t * bins + b] = median(&mut scratch);
        }
    }
    for t in 0..frames {
        let row = &magnitudes[t * bins..(t + 1) * bins];
        for b in 0..bins {
            scratch.clear();
            scratch.extend_from_slice(&row[b.saturating_sub(across)..(b + across + 1).min(bins)]);
            struck[t * bins + b] = median(&mut scratch);
        }
    }
    (held, struck)
}

/// The share of a bin that holds still through time, from the two medians.
fn held_share(held: f32, struck: f32) -> f64 {
    let (h, s) = (f64::from(held).powi(2), f64::from(struck).powi(2));
    if h + s <= 0.0 { 0.5 } else { h / (h + s) }
}

// ---------------------------------------------------------------------------------------------
// Notes.

struct Peak {
    hertz: f64,
    level: f64,
}

/// A window's peaks over `floor` and 10 dB over the median of the spectrum about them, placed
/// by the parabola through their log magnitudes.
fn peaks(row: &[f64], bin: f64, floor: f64) -> Vec<Peak> {
    let mut found = Vec::new();
    let reach = ((90.0 / bin) as usize).max(4);
    let mut about: Vec<f32> = Vec::with_capacity(2 * reach + 1);
    for b in 2..row.len().saturating_sub(2) {
        let m = row[b];
        if m > floor && m > row[b - 1] && m >= row[b + 1] {
            about.clear();
            about.extend(row[b.saturating_sub(reach)..(b + reach + 1).min(row.len())].iter().map(|v| *v as f32));
            if m < 3.16 * f64::from(median(&mut about)) {
                continue;
            }
            let (a, c) = (row[b - 1].max(1e-30).ln(), row[b + 1].max(1e-30).ln());
            let l = m.ln();
            let bend = a - 2.0 * l + c;
            let p = if bend < 0.0 { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) } else { 0.0 };
            found.push(Peak { hertz: (b as f64 + p) * bin, level: (l - 0.25 * (a - c) * p).exp() });
        }
    }
    found
}

/// One note of one window: its pitch, and its harmonics' levels, 0 where it has none.
#[derive(Clone)]
struct Voice {
    hertz: f64,
    levels: Vec<f64>,
    level: f64,
}

/// The lowest and highest pitch looked for, and the steps between, in octaves.
const LOWEST: f64 = 30.0;
const HIGHEST: f64 = 2100.0;
const STEP: f64 = 1.0 / 60.0;

/// A window's notes, the loudest first.
fn voices(peaks: &[Peak], bin: f64, top: f64, floor: f64) -> Vec<Voice> {
    if peaks.is_empty() {
        return Vec::new();
    }
    let bins = (top / bin) as usize + 8;
    // Each bin's peak, the loudest where two reach it.
    let mut at = vec![usize::MAX; bins];
    for (i, p) in peaks.iter().enumerate() {
        let centre = (p.hertz / bin).round() as isize;
        for b in centre - 1..=centre + 1 {
            if b >= 0 && (b as usize) < bins {
                let slot = &mut at[b as usize];
                if *slot == usize::MAX || peaks[*slot].level < p.level {
                    *slot = i;
                }
            }
        }
    }
    let mut left: Vec<f64> = peaks.iter().map(|p| p.level).collect();
    // Which peak is harmonic `k` of `f0`, if any: the nearest within a fiftieth of where it falls.
    let find = |f0: f64, k: usize| -> Option<usize> {
        let want = k as f64 * f0;
        let reach = (0.02 * want).max(bin);
        let lo = ((want - reach) / bin).floor().max(0.0) as usize;
        let hi = (((want + reach) / bin).ceil() as usize).min(bins - 1);
        let mut best: Option<(usize, f64)> = None;
        for b in lo..=hi {
            let i = at[b];
            if i != usize::MAX {
                let off = (peaks[i].hertz - want).abs();
                if off <= reach && best.is_none_or(|(_, o)| off < o) {
                    best = Some((i, off));
                }
            }
        }
        best.map(|(i, _)| i)
    };
    let candidates: Vec<f64> =
        (0..).map(|i| LOWEST * (i as f64 * STEP).exp2()).take_while(|&f| f <= HIGHEST.min(top)).collect();
    let mut found: Vec<Voice> = Vec::new();
    let mut first: Option<f64> = None;
    let mut tries = 0;
    while found.len() < MOST_VOICES && tries < 3 * MOST_VOICES {
        tries += 1;
        let mut best: Option<(f64, f64)> = None;
        for &f0 in &candidates {
            if found.iter().any(|v| (12.0 * (f0 / v.hertz).log2()).abs() < 0.6) {
                continue;
            }
            // A note has one of its first three harmonics, or it is not there.
            if (1..=3).all(|k| find(f0, k).is_none_or(|i| left[i] <= floor)) {
                continue;
            }
            let count = ((top / f0) as usize).clamp(1, HARMONICS);
            let (mut all, mut by2, mut by3) = (0.0, 0.0, 0.0);
            for k in 1..=count {
                if let Some(i) = find(f0, k) {
                    let heard = left[i].max(0.0).sqrt() / (k as f64).powf(0.25);
                    all += heard;
                    if k % 2 == 0 {
                        by2 += heard;
                    }
                    if k % 3 == 0 {
                        by3 += heard;
                    }
                }
            }
            // All at even places, or at third places: the note an octave or a twelfth up.
            if all <= 0.0 || by2 > 0.8 * all || by3 > 0.8 * all {
                continue;
            }
            if best.is_none_or(|(_, s)| all > s) {
                best = Some((f0, all));
            }
        }
        let Some((f0, salience)) = best else { break };
        match first {
            None => first = Some(salience),
            Some(f) if salience < 0.2 * f => break,
            Some(_) => {}
        }
        // The pitch, from where its harmonics are.
        let count = ((top / f0) as usize).clamp(1, HARMONICS);
        let matched: Vec<Option<usize>> = (1..=count).map(|k| find(f0, k)).collect();
        let (mut num, mut den) = (0.0, 0.0);
        for (j, m) in matched.iter().enumerate() {
            if let Some(i) = *m {
                let k = (j + 1) as f64;
                num += left[i] * k * peaks[i].hertz;
                den += left[i] * k * k;
            }
        }
        let hertz = if den > 0.0 { num / den } else { f0 };
        let raw: Vec<f64> = matched.iter().map(|m| m.map_or(0.0, |i| left[i].max(0.0))).collect();
        let mut levels = vec![0.0; count];
        for k in 0..count {
            if raw[k] <= 0.0 {
                continue;
            }
            // A harmonic far over its neighbours two either side is shared with a note above.
            let near: Vec<f64> =
                (k.saturating_sub(2)..(k + 3).min(count)).filter(|&j| j != k && raw[j] > 0.0).map(|j| raw[j]).collect();
            let around = if near.is_empty() { 0.0 } else { near.iter().sum::<f64>() / near.len() as f64 };
            let take = if k == 0 || around <= 0.0 { raw[k] } else { raw[k].min(1.4 * around) };
            levels[k] = take;
            if let Some(i) = matched[k] {
                left[i] -= take;
            }
        }
        let level = levels.iter().map(|l| l * l).sum::<f64>().sqrt();
        let strongest = levels.iter().copied().fold(0.0, f64::max);
        if strongest <= floor {
            break;
        }
        // A note without its first or second harmonic is what others and noise leave.
        if levels[0].max(levels.get(1).copied().unwrap_or(0.0)) < 0.1 * strongest {
            continue;
        }
        found.push(Voice { hertz, levels, level });
    }
    found
}

/// One note through time: the windows it sounds in, and its voice in each.
struct Note {
    frames: Vec<(usize, Voice)>,
    instrument: usize,
}

impl Note {
    fn last(&self) -> &(usize, Voice) {
        self.frames.last().expect("a note has a window")
    }

    fn key(&self) -> f64 {
        let mut keys: Vec<f64> = self.frames.iter().map(|(_, v)| 69.0 + 12.0 * (v.hertz / 440.0).log2()).collect();
        keys.sort_by(f64::total_cmp);
        keys[keys.len() / 2]
    }

    fn energy(&self) -> f64 {
        self.frames.iter().map(|(_, v)| v.level * v.level).sum()
    }

    /// Its first harmonics' levels in dB against its loudest, weighed by loudness; None above
    /// where it has harmonics.
    fn balance(&self) -> [Option<f64>; BALANCE] {
        let mut sums = [0.0; BALANCE];
        let mut weights = [0.0; BALANCE];
        for (_, v) in &self.frames {
            let loudest = v.levels.iter().copied().fold(0.0, f64::max);
            if loudest <= 0.0 {
                continue;
            }
            let w = v.level * v.level;
            for k in 0..BALANCE.min(v.levels.len()) {
                sums[k] += w * (20.0 * (v.levels[k] / loudest).max(1e-3).log10()).max(-50.0);
                weights[k] += w;
            }
        }
        std::array::from_fn(|k| (weights[k] > 0.0).then(|| sums[k] / weights[k]))
    }

    /// Its harmonics' levels in dB against its loudest, in bands a third of an octave wide from
    /// 50 Hz, weighed by loudness: where its tone colour lies, whatever its pitch.
    fn envelope(&self) -> [Option<f64>; BANDS] {
        let mut sums = [0.0; BANDS];
        let mut weights = [0.0; BANDS];
        for (_, v) in &self.frames {
            let loudest = v.levels.iter().copied().fold(0.0, f64::max);
            if loudest <= 0.0 {
                continue;
            }
            let w = v.level * v.level;
            for (k, level) in v.levels.iter().enumerate() {
                let band = (3.0 * ((k + 1) as f64 * v.hertz / 50.0).log2()).floor();
                if band < 0.0 || band >= BANDS as f64 {
                    continue;
                }
                let band = band as usize;
                sums[band] += w * (20.0 * (level / loudest).max(1e-3).log10()).max(-50.0);
                weights[band] += w;
            }
        }
        std::array::from_fn(|k| (weights[k] > 0.0).then(|| sums[k] / weights[k]))
    }

    /// How fast it dies after its loudest, in dB a second, and how long it took to get there.
    fn shape(&self, seconds: f64) -> (f64, f64) {
        let peak = (0..self.frames.len())
            .max_by(|&a, &b| self.frames[a].1.level.total_cmp(&self.frames[b].1.level))
            .unwrap_or(0);
        let rise = (self.frames[peak].0 - self.frames[0].0) as f64 * seconds;
        let after = &self.frames[peak..];
        if after.len() < 3 {
            return (0.0, rise);
        }
        let points: Vec<(f64, f64)> =
            after.iter().map(|(t, v)| (*t as f64 * seconds, 20.0 * v.level.max(1e-30).log10())).collect();
        let n = points.len() as f64;
        let (mx, my) = (points.iter().map(|p| p.0).sum::<f64>() / n, points.iter().map(|p| p.1).sum::<f64>() / n);
        let (mut sxy, mut sxx) = (0.0, 0.0);
        for (x, y) in &points {
            sxy += (x - mx) * (y - my);
            sxx += (x - mx) * (x - mx);
        }
        ((if sxx > 0.0 { sxy / sxx } else { 0.0 }).clamp(-200.0, 20.0), rise)
    }
}

/// The notes of every window, joined through time.
fn notes(grid: &Grid, magnitudes: &[f32], held: &[f32], struck: &[f32]) -> Vec<Note> {
    let bins = grid.bins;
    let loudest = magnitudes.iter().copied().fold(0.0f32, f32::max) as f64;
    let floor = loudest * 10f64.powf(-FLOOR_DB / 20.0);
    let top = 0.45 * grid.rate;
    let each: Vec<Vec<Voice>> = crate::fit::in_parallel(grid.frames, |t| {
        let row: Vec<f64> = (0..bins)
            .map(|b| f64::from(magnitudes[t * bins + b]) * held_share(held[t * bins + b], struck[t * bins + b]))
            .collect();
        voices(&peaks(&row, grid.bin, floor), grid.bin, top, floor)
    });
    let mut done: Vec<Note> = Vec::new();
    let mut open: Vec<Note> = Vec::new();
    for (t, mut found) in each.into_iter().enumerate() {
        found.sort_by(|a, b| b.level.total_cmp(&a.level));
        let mut taken = vec![false; open.len()];
        let mut started = Vec::new();
        for voice in found {
            let mut best: Option<(usize, f64)> = None;
            for (i, note) in open.iter().enumerate() {
                let (last, was) = note.last();
                let apart = (12.0 * (voice.hertz / was.hertz).log2()).abs();
                if !taken[i] && t - last <= 3 && apart < 0.8 && best.is_none_or(|(_, a)| apart < a) {
                    best = Some((i, apart));
                }
            }
            match best {
                // Struck again: much louder than a window ago.
                Some((i, _)) if open[i].last().0 == t - 1 && voice.level > 2.5 * open[i].last().1.level => {
                    taken[i] = true;
                    let ended = std::mem::replace(&mut open[i], Note { frames: vec![(t, voice)], instrument: 0 });
                    done.push(ended);
                }
                Some((i, _)) => {
                    taken[i] = true;
                    open[i].frames.push((t, voice));
                }
                None => started.push(Note { frames: vec![(t, voice)], instrument: 0 }),
            }
        }
        let (still_open, ended): (Vec<Note>, Vec<Note>) = open.into_iter().partition(|n| t - n.last().0 <= 3);
        done.extend(ended);
        open = still_open;
        open.extend(started);
    }
    done.extend(open);
    done.retain(|n| n.frames.len() >= SHORTEST);
    done.sort_by_key(|n| n.frames[0].0);
    done
}

/// How far apart two sets of levels in dB are, where they both have them.
fn levels_apart(a: &[Option<f64>], b: &[Option<f64>], tilt: f64) -> Option<f64> {
    let (mut sum, mut count) = (0.0, 0.0);
    for k in 0..a.len().min(b.len()) {
        if let (Some(x), Some(y)) = (a[k], b[k]) {
            let w = 1.0 / (1.0 + tilt * k as f64);
            sum += w * (x.max(-30.0) - y.max(-30.0)).abs().min(15.0);
            count += w;
        }
    }
    (count >= 1.5).then(|| sum / count / 9.0)
}

/// How unalike two notes are, where 1 is as far as one instrument's notes go.
fn unlike(a: &Features, b: &Features) -> f64 {
    let by_harmonic = levels_apart(&a.balance, &b.balance, 0.25);
    let by_band = levels_apart(&a.envelope, &b.envelope, 0.0);
    // Alike either way is alike: a synthesizer's notes keep their balance by harmonic, an
    // instrument's by where its body rings; half the nearer and half the mean.
    let timbre = match (by_harmonic, by_band) {
        (Some(h), Some(f)) => 0.5 * h.min(f) + 0.25 * (h + f),
        (Some(h), None) => h,
        (None, Some(f)) => f,
        (None, None) => 1.0,
    };
    let register = (a.key - b.key).abs() / 24.0;
    let decay = ((a.decay - b.decay).abs() / 60.0).min(1.0);
    let rise = ((a.rise - b.rise).abs() / 0.15).min(1.0);
    let mut d = timbre + 0.5 * register + 0.25 * decay + 0.15 * rise;
    // One after the other, near in pitch: a line one instrument plays.
    let follows = |x: &Features, y: &Features| y.start >= x.end.saturating_sub(1) && y.start <= x.end + 3;
    if (follows(a, b) || follows(b, a)) && (a.key - b.key).abs() <= 7.0 {
        d *= 0.7;
    }
    d
}

struct Features {
    balance: [Option<f64>; BALANCE],
    envelope: [Option<f64>; BANDS],
    start: usize,
    end: usize,
    key: f64,
    decay: f64,
    rise: f64,
    weight: f64,
}

/// Gathers notes into instruments, the alike first, until the nearest two left differ by more
/// than [`APART`] or there are [`MOST_TONES`] or fewer with the quiet ones put where they are
/// nearest; sets each note's instrument, and says how many.
fn gather(notes: &mut [Note], seconds: f64) -> usize {
    if notes.is_empty() {
        return 0;
    }
    let features: Vec<Features> = notes
        .iter()
        .map(|n| {
            let (decay, rise) = n.shape(seconds);
            Features {
                balance: n.balance(),
                envelope: n.envelope(),
                start: n.frames[0].0,
                end: n.last().0,
                key: n.key(),
                decay,
                rise,
                weight: n.energy().sqrt(),
            }
        })
        .collect();
    let count = notes.len();
    let mut d = vec![0.0f64; count * count];
    for i in 0..count {
        for j in i + 1..count {
            let v = unlike(&features[i], &features[j]);
            d[i * count + j] = v;
            d[j * count + i] = v;
        }
    }
    let mut members: Vec<Vec<usize>> = (0..count).map(|i| vec![i]).collect();
    let mut weight: Vec<f64> = features.iter().map(|f| f.weight).collect();
    let mut alive: Vec<bool> = vec![true; count];
    let total: f64 = weight.iter().sum();
    loop {
        let living = alive.iter().filter(|a| **a).count();
        if living <= 1 {
            break;
        }
        let mut best: Option<(usize, usize, f64)> = None;
        for i in 0..count {
            if !alive[i] {
                continue;
            }
            for j in i + 1..count {
                if alive[j] && best.is_none_or(|(_, _, v)| d[i * count + j] < v) {
                    best = Some((i, j, d[i * count + j]));
                }
            }
        }
        let Some((i, j, nearest)) = best else { break };
        if nearest > APART {
            // Past alike: the quiet ones still go where they are nearest, and there are no
            // more than MOST_TONES.
            let quiet = (0..count).filter(|&k| alive[k]).min_by(|&a, &b| weight[a].total_cmp(&weight[b]));
            let Some(q) = quiet else { break };
            if weight[q] >= 0.03 * total && living <= MOST_TONES {
                break;
            }
            let Some(into) = (0..count)
                .filter(|&k| alive[k] && k != q)
                .min_by(|&a, &b| d[q * count + a].total_cmp(&d[q * count + b]))
            else {
                break;
            };
            merge(&mut d, &mut members, &mut weight, &mut alive, count, into, q);
            continue;
        }
        merge(&mut d, &mut members, &mut weight, &mut alive, count, i, j);
    }
    let mut instrument = 0;
    for i in 0..count {
        if alive[i] {
            for &n in &members[i] {
                notes[n].instrument = instrument;
            }
            instrument += 1;
        }
    }
    instrument
}

/// `b` joins `a`, its distance to every other the mean of theirs by weight.
fn merge(
    d: &mut [f64],
    members: &mut [Vec<usize>],
    weight: &mut [f64],
    alive: &mut [bool],
    count: usize,
    a: usize,
    b: usize,
) {
    let (wa, wb) = (weight[a], weight[b]);
    let w = (wa + wb).max(1e-30);
    for k in 0..count {
        if alive[k] && k != a && k != b {
            let v = (wa * d[a * count + k] + wb * d[b * count + k]) / w;
            d[a * count + k] = v;
            d[k * count + a] = v;
        }
    }
    let moved = std::mem::take(&mut members[b]);
    members[a].extend(moved);
    weight[a] = wa + wb;
    alive[b] = false;
}

// ---------------------------------------------------------------------------------------------
// Hits.

/// Each kind of hit: its spectrum, bin by bin, and its loudness in every window; and how many
/// hits it has.
struct Hits {
    spectra: Vec<Vec<f64>>,
    loudness: Vec<Vec<f64>>,
    counts: Vec<usize>,
    onsets: Vec<Vec<usize>>,
}

/// Bands a third of an octave wide from 40 Hz, as bins.
fn bands(grid: &Grid) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut low = 40.0;
    while low < 0.45 * grid.rate {
        let high = low * 2f64.powf(1.0 / 3.0);
        let (a, b) = ((low / grid.bin) as usize, ((high / grid.bin) as usize).max((low / grid.bin) as usize + 1));
        out.push((a.min(grid.bins - 1), b.min(grid.bins)));
        low = high;
    }
    out
}

fn hits(grid: &Grid, magnitudes: &[f32], held: &[f32], struck: &[f32]) -> Option<Hits> {
    let (frames, bins) = (grid.frames, grid.bins);
    let hit: Vec<f64> =
        (0..frames * bins).map(|i| f64::from(magnitudes[i]) * (1.0 - held_share(held[i], struck[i]))).collect();
    let all: f64 = magnitudes.iter().map(|m| f64::from(*m).powi(2)).sum();
    let struck_power: f64 = hit.iter().map(|m| m * m).sum();
    if all <= 0.0 || struck_power < 0.04 * all {
        return None;
    }
    // Where it rises: the sum of the rises of its log magnitudes, a peak over the median about it.
    let loudest = hit.iter().copied().fold(0.0, f64::max).max(1e-30);
    let squash = |m: f64| (1.0 + 1000.0 * m / loudest).ln();
    let rise: Vec<f64> = (0..frames)
        .map(|t| {
            if t == 0 {
                return 0.0;
            }
            (0..bins).map(|b| (squash(hit[t * bins + b]) - squash(hit[(t - 1) * bins + b])).max(0.0)).sum()
        })
        .collect();
    let mut onsets = Vec::new();
    let reach = 10;
    let most = rise.iter().copied().fold(0.0, f64::max);
    for t in 1..frames.saturating_sub(1) {
        let mut about: Vec<f32> =
            rise[t.saturating_sub(reach)..(t + reach + 1).min(frames)].iter().map(|v| *v as f32).collect();
        let m = f64::from(median(&mut about));
        if rise[t] > rise[t - 1]
            && rise[t] >= rise[t + 1]
            && rise[t] > 1.5 * m + 0.05 * most
            && onsets.last().is_none_or(|&last: &usize| t - last >= 3)
        {
            onsets.push(t);
        }
    }
    if onsets.is_empty() {
        return None;
    }
    let bands = bands(grid);
    // Each hit's spectrum in bands, its first three windows, in dB against its loudest band.
    let shapes: Vec<Vec<f64>> = onsets
        .iter()
        .map(|&t| {
            let power: Vec<f64> = bands
                .iter()
                .map(|&(a, b)| {
                    (t..(t + 3).min(frames))
                        .map(|u| (a..b).map(|k| hit[u * bins + k].powi(2)).sum::<f64>())
                        .sum::<f64>()
                        / (b - a) as f64
                })
                .collect();
            let top = power.iter().copied().fold(0.0, f64::max).max(1e-30);
            power.iter().map(|p| (10.0 * (p / top).max(1e-6).log10()).max(-40.0)).collect()
        })
        .collect();
    let strength: Vec<f64> = onsets.iter().map(|&t| rise[t]).collect();
    // Gathered as the notes are: the alike first, until the nearest differ by 7 dB a band.
    let count = onsets.len();
    let mut members: Vec<Vec<usize>> = (0..count).map(|i| vec![i]).collect();
    let mut centre: Vec<Vec<f64>> = shapes.clone();
    let mut weight = strength.clone();
    let mut alive = vec![true; count];
    let apart = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f64>() / a.len() as f64;
    loop {
        let living: Vec<usize> = (0..count).filter(|&i| alive[i]).collect();
        if living.len() <= 1 {
            break;
        }
        let mut best: Option<(usize, usize, f64)> = None;
        for (x, &i) in living.iter().enumerate() {
            for &j in &living[x + 1..] {
                let v = apart(&centre[i], &centre[j]);
                if best.is_none_or(|(_, _, b)| v < b) {
                    best = Some((i, j, v));
                }
            }
        }
        let Some((i, j, v)) = best else { break };
        if v > 7.0 && living.len() <= MOST_HITS {
            break;
        }
        let w = (weight[i] + weight[j]).max(1e-30);
        let other = centre[j].clone();
        for (c, o) in centre[i].iter_mut().zip(other) {
            *c = (*c * weight[i] + o * weight[j]) / w;
        }
        weight[i] = w;
        let moved = std::mem::take(&mut members[j]);
        members[i].extend(moved);
        alive[j] = false;
    }
    let kinds: Vec<Vec<usize>> = (0..count).filter(|&i| alive[i]).map(|i| members[i].clone()).collect();
    // Each kind's spectrum: the mean of its hits' first three windows.
    let mut spectra: Vec<Vec<f64>> = kinds
        .iter()
        .map(|kind| {
            let mut s = vec![0.0; bins];
            for &h in kind {
                let t = onsets[h];
                for u in t..(t + 3).min(frames) {
                    for (b, v) in s.iter_mut().enumerate() {
                        *v += hit[u * bins + b];
                    }
                }
            }
            let sum: f64 = s.iter().sum::<f64>().max(1e-30);
            s.iter_mut().for_each(|v| *v /= sum);
            s
        })
        .collect();
    for s in &mut spectra {
        s.iter_mut().for_each(|v| *v = v.max(1e-12));
    }
    // Its loudness through time: begun on its hits and falling, then fitted with the spectra held.
    let kinds_count = kinds.len();
    let mut loudness = vec![vec![1e-9; frames]; kinds_count];
    for (c, kind) in kinds.iter().enumerate() {
        for &h in kind {
            let t = onsets[h];
            let at_onset: f64 = (0..bins).map(|b| hit[t * bins + b]).sum();
            for u in t..(t + 30).min(frames) {
                loudness[c][u] += at_onset * 0.8f64.powi((u - t) as i32);
            }
        }
    }
    for _ in 0..40 {
        for t in 0..frames {
            let row = &hit[t * bins..(t + 1) * bins];
            let model: Vec<f64> = (0..bins)
                .map(|b| (0..kinds_count).map(|c| spectra[c][b] * loudness[c][t]).sum::<f64>().max(1e-30))
                .collect();
            for c in 0..kinds_count {
                let num: f64 = (0..bins).map(|b| spectra[c][b] * row[b] / model[b]).sum();
                let den: f64 = spectra[c].iter().sum();
                loudness[c][t] *= num / den.max(1e-30);
            }
        }
    }
    let each_onsets = kinds.iter().map(|kind| kind.iter().map(|&h| onsets[h]).collect()).collect();
    Some(Hits { spectra, loudness, counts: kinds.iter().map(Vec::len).collect(), onsets: each_onsets })
}

/// What a kind of hit is, by where its spectrum's power is centred.
fn hit_role(spectrum: &[f64], bin: f64) -> Role {
    let (mut num, mut den) = (0.0, 0.0);
    for (b, v) in spectrum.iter().enumerate() {
        num += v * v * b as f64 * bin;
        den += v * v;
    }
    let centre = if den > 0.0 { num / den } else { 0.0 };
    if centre < 250.0 {
        Role::Kick
    } else if centre > 5000.0 {
        Role::Hats
    } else if centre > 700.0 {
        Role::Snare
    } else {
        Role::Drum
    }
}

// ---------------------------------------------------------------------------------------------
// Taking them apart.

/// How much of the bins about a partial it claims, `d` bins from it: all of its window's main
/// lobe, and a little past it where a note beginning or gliding spreads it.
const CLAIM: f64 = 3.0;
fn lobe(d: f64) -> f64 {
    let d = d.abs();
    if d <= 1.0 {
        1.0
    } else if d >= CLAIM {
        0.0
    } else {
        0.5 + 0.5 * (PI * (d - 1.0) / (CLAIM - 1.0)).cos()
    }
}

/// Takes the recording apart into its instruments, the most of the sound first and the rest
/// last; the instruments and the rest add up to the recording.
pub fn separate(left: &[f32], right: &[f32], rate: u32, said: &mut dyn FnMut(&str)) -> Result<Vec<Part>, String> {
    let rate_f = f64::from(rate);
    let length = left.len().min(right.len());
    if length == 0 {
        return Err("the recording is empty".into());
    }
    if length as f64 / rate_f > MOST_SECONDS {
        return Err(format!("the recording is longer than {MOST_SECONDS} seconds; cut it down first"));
    }
    let mid: Vec<f32> = left.iter().zip(right).map(|(l, r)| 0.5 * (l + r)).collect();
    let grid = Grid::new(rate_f, length);
    said("Reading its spectrum.");
    let magnitudes = grid.magnitudes(&mid);
    let (held, struck) = still(&grid, &magnitudes);
    said("Finding its notes.");
    let mut found = notes(&grid, &magnitudes, &held, &struck);
    let seconds = grid.hop as f64 / rate_f;
    said("Gathering them into instruments.");
    let tones = gather(&mut found, seconds);
    said("Finding its hits.");
    let hits = hits(&grid, &magnitudes, &held, &struck);
    let drums = hits.as_ref().map_or(0, |h| h.spectra.len());
    // Each window's notes, by instrument.
    let bins = grid.bins;
    let mut sounding: Vec<Vec<(usize, &Voice)>> = vec![Vec::new(); grid.frames];
    for note in &found {
        for (t, v) in &note.frames {
            sounding[*t].push((note.instrument, v));
        }
    }
    let parts = tones + drums + 1;
    said("Taking them apart.");
    // Each part's mask in window t.
    let masks = |t: usize| -> Vec<Vec<f64>> {
        let mut m = vec![vec![0.0; bins]; parts];
        let row = &magnitudes[t * bins..(t + 1) * bins];
        let mut expected = vec![vec![0.0; bins]; tones];
        for &(c, v) in &sounding[t] {
            for (k, level) in v.levels.iter().enumerate() {
                if *level <= 0.0 {
                    continue;
                }
                let centre = (k + 1) as f64 * v.hertz / grid.bin;
                let lo = (centre - CLAIM).ceil().max(0.0) as usize;
                let hi = ((centre + CLAIM).floor() as usize).min(bins - 1);
                for b in lo..=hi {
                    expected[c][b] += level * lobe(b as f64 - centre);
                }
            }
        }
        for b in 0..bins {
            let there = f64::from(row[b]);
            // The tones take as much of a bin as their partials say there is of them there, twice
            // over, shared by the square of each's; the hits as much of what is left as theirs
            // say; the rest what neither says.
            let squares: f64 = (0..tones).map(|c| expected[c][b].powi(2)).sum();
            let said: f64 = (0..tones).map(|c| expected[c][b]).sum();
            let mut taken = 0.0;
            if squares > 0.0 && there > 0.0 {
                let all = (2.0 * said / there).min(1.0);
                for c in 0..tones {
                    let s = all * expected[c][b].powi(2) / squares;
                    m[c][b] = s;
                    taken += s;
                }
            }
            if let Some(h) = &hits {
                let model: f64 = (0..drums).map(|c| h.spectra[c][b] * h.loudness[c][t]).sum();
                if model > 0.0 && there > 0.0 {
                    let left = (1.0 - taken).max(0.0) * (2.0 * model / there).min(1.0);
                    for c in 0..drums {
                        let s = left * h.spectra[c][b] * h.loudness[c][t] / model;
                        m[tones + c][b] = s;
                        taken += s;
                    }
                }
            }
            m[parts - 1][b] = (1.0 - taken).max(0.0);
        }
        m
    };
    // Each part heard through its masks on both channels, window by window, added back together.
    let mut out: Vec<[Vec<f64>; 2]> = (0..parts).map(|_| [vec![0.0; length], vec![0.0; length]]).collect();
    let mut norm = vec![0.0; length];
    let (n, hop) = (grid.size, grid.hop);
    let mut re = vec![0.0; n];
    let mut im = vec![0.0; n];
    let mut pr = vec![0.0; n];
    let mut pi = vec![0.0; n];
    for t in 0..grid.frames {
        let m = masks(t);
        let first = grid.first(t);
        for j in 0..n {
            let at = first + j as isize;
            if at >= 0 && (at as usize) < length {
                norm[at as usize] += grid.window[j] * grid.window[j];
            }
        }
        for (channel, x) in [left, right].into_iter().enumerate() {
            grid.transform(x, t, &mut re, &mut im);
            for (p, mask) in m.iter().enumerate() {
                if mask.iter().all(|v| *v == 0.0) {
                    continue;
                }
                for b in 0..n {
                    let k = if b < bins { b } else { n - b };
                    pr[b] = re[b] * mask[k];
                    pi[b] = -im[b] * mask[k];
                }
                fft(&mut pr, &mut pi);
                let o = &mut out[p][channel];
                for j in 0..n {
                    let at = first + j as isize;
                    if at >= 0 && (at as usize) < length {
                        o[at as usize] += pr[j] / n as f64 * grid.window[j];
                    }
                }
            }
        }
        let _ = hop;
    }
    let total: f64 = left.iter().chain(right).map(|s| f64::from(*s).powi(2)).sum::<f64>().max(1e-30);
    let heard: Vec<(Vec<f32>, Vec<f32>, f64)> = out
        .into_iter()
        .map(|[l, r]| {
            let l: Vec<f32> = l.iter().zip(&norm).map(|(v, w)| if *w > 1e-9 { (v / w) as f32 } else { 0.0 }).collect();
            let r: Vec<f32> = r.iter().zip(&norm).map(|(v, w)| if *w > 1e-9 { (v / w) as f32 } else { 0.0 }).collect();
            let power: f64 = l.iter().chain(&r).map(|s| f64::from(*s).powi(2)).sum();
            (l, r, power / total)
        })
        .collect();
    // Names: the lowest tone the bass where it lies low, one that plays several notes at once
    // chords, the loudest left the lead.
    let mut roles = vec![Role::Tone; tones];
    let mut counts = vec![0usize; tones];
    let mut ranges: Vec<(Option<u8>, Option<u8>)> = vec![(None, None); tones];
    let mut keys: Vec<Vec<f64>> = vec![Vec::new(); tones];
    let mut windows = vec![0usize; tones];
    let mut busy: Vec<std::collections::HashSet<usize>> = vec![Default::default(); tones];
    for note in &found {
        let c = note.instrument;
        counts[c] += 1;
        keys[c].push(note.key());
        windows[c] += note.frames.len();
        busy[c].extend(note.frames.iter().map(|(t, _)| *t));
    }
    for c in 0..tones {
        let mut k = keys[c].clone();
        k.sort_by(f64::total_cmp);
        if !k.is_empty() {
            let key = |x: f64| x.round().clamp(0.0, 127.0) as u8;
            ranges[c] = (Some(key(k[0])), Some(key(k[k.len() - 1])));
        }
    }
    let middle = |c: usize| {
        let mut k = keys[c].clone();
        k.sort_by(f64::total_cmp);
        k.get(k.len() / 2).copied().unwrap_or(60.0)
    };
    if let Some(low) = (0..tones).min_by(|&a, &b| middle(a).total_cmp(&middle(b)))
        && middle(low) < 52.0
    {
        roles[low] = Role::Bass;
    }
    for c in 0..tones {
        if roles[c] == Role::Tone && !busy[c].is_empty() && windows[c] as f64 / busy[c].len() as f64 >= 1.6 {
            roles[c] = Role::Chords;
        }
    }
    // The lead: the loudest left above the middle of the keyboard, or the loudest left.
    let lead = (0..tones)
        .filter(|&c| roles[c] == Role::Tone && middle(c) >= 57.0)
        .max_by(|&a, &b| heard[a].2.total_cmp(&heard[b].2))
        .or_else(|| (0..tones).filter(|&c| roles[c] == Role::Tone).max_by(|&a, &b| heard[a].2.total_cmp(&heard[b].2)));
    if let Some(lead) = lead {
        roles[lead] = Role::Lead;
    }
    // A tone whose notes nearly all begin on one kind of hit, and are short, is that hit's own
    // pitch, a tuned kick's or tom's: it is heard with it.
    let mut heard = heard;
    let mut folded = vec![false; tones];
    if let Some(h) = &hits {
        for c in 0..tones {
            let mine: Vec<&Note> = found.iter().filter(|n| n.instrument == c).collect();
            if mine.len() < 3
                || roles[c] == Role::Bass
                    && mine.iter().map(|n| n.frames.len()).sum::<usize>() as f64 / mine.len() as f64 * seconds > 0.2
            {
                continue;
            }
            let best = (0..drums)
                .map(|d| {
                    (d, mine.iter().filter(|n| h.onsets[d].iter().any(|&o| n.frames[0].0.abs_diff(o) <= 2)).count())
                })
                .max_by_key(|&(_, on)| on);
            let short = mine.iter().map(|n| n.frames.len()).sum::<usize>() as f64 / mine.len() as f64 * seconds < 0.25;
            if let Some((d, on)) = best
                && short
                && on as f64 >= 0.7 * mine.len() as f64
            {
                let (l, r, _) = std::mem::take(&mut heard[c]);
                let into = &mut heard[tones + d];
                into.0.iter_mut().zip(&l).for_each(|(a, b)| *a += b);
                into.1.iter_mut().zip(&r).for_each(|(a, b)| *a += b);
                into.2 = into.0.iter().chain(&into.1).map(|s| f64::from(*s).powi(2)).sum::<f64>() / total;
                folded[c] = true;
            }
        }
    }
    let mut parts_out: Vec<Part> = Vec::new();
    let mut quiet: Vec<(Vec<f32>, Vec<f32>)> = Vec::new();
    for (p, (l, r, share)) in heard.into_iter().enumerate() {
        if p < tones && folded[p] {
            continue;
        }
        let (role, notes, lowest, highest) = if p < tones {
            (roles[p], counts[p], ranges[p].0, ranges[p].1)
        } else if p < tones + drums {
            let h = hits.as_ref().expect("hits where there are drums");
            (hit_role(&h.spectra[p - tones], grid.bin), h.counts[p - tones], None, None)
        } else {
            (Role::Rest, 0, None, None)
        };
        // The rest, where it is next to nothing, is left out; so is a tone or a hit that is,
        // which goes to the rest.
        if share < 0.005 && role != Role::Rest {
            quiet.push((l, r));
            continue;
        }
        if role == Role::Rest {
            let (mut l, mut r) = (l, r);
            for (ql, qr) in &quiet {
                l.iter_mut().zip(ql).for_each(|(a, b)| *a += b);
                r.iter_mut().zip(qr).for_each(|(a, b)| *a += b);
            }
            let power: f64 = l.iter().chain(&r).map(|s| f64::from(*s).powi(2)).sum::<f64>() / total;
            if power >= 0.02 {
                parts_out.push(Part {
                    name: role.name().into(),
                    role,
                    share: power,
                    notes,
                    lowest,
                    highest,
                    left: l,
                    right: r,
                });
            }
            continue;
        }
        // Another tone is named by where it lies.
        let name = if role == Role::Tone {
            let m = middle(p);
            (if m < 48.0 {
                "Low tone"
            } else if m < 67.0 {
                "Middle tone"
            } else {
                "High tone"
            })
            .to_string()
        } else {
            role.name().into()
        };
        parts_out.push(Part { name, role, share, notes, lowest, highest, left: l, right: r });
    }
    parts_out.sort_by(|a, b| (a.role == Role::Rest).cmp(&(b.role == Role::Rest)).then(b.share.total_cmp(&a.share)));
    // Two of a name are numbered.
    let names: Vec<String> = parts_out.iter().map(|p| p.name.clone()).collect();
    for (i, part) in parts_out.iter_mut().enumerate() {
        let same = names.iter().filter(|n| **n == names[i]).count();
        if same > 1 {
            let nth = names[..=i].iter().filter(|n| **n == names[i]).count();
            part.name = format!("{} {nth}", names[i]);
        }
    }
    Ok(parts_out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44100;

    fn key_hz(key: f64) -> f64 {
        440.0 * ((key - 69.0) / 12.0).exp2()
    }

    /// A band-limited wave of harmonics `levels(k)` at `hertz`, from `start` for `length`
    /// seconds, with a short fade each end, added to `x`.
    fn add_tone(x: &mut [f32], hertz: f64, start: f64, length: f64, level: f64, levels: &dyn Fn(usize) -> f64) {
        let rate = f64::from(RATE);
        let (a, n) = ((start * rate) as usize, (length * rate) as usize);
        let count = ((0.45 * rate / hertz) as usize).max(1);
        for j in 0..n {
            if a + j >= x.len() {
                break;
            }
            let time = j as f64 / rate;
            let fade = (j as f64 / (0.005 * rate)).min(1.0).min((n - j) as f64 / (0.005 * rate));
            let mut s = 0.0;
            for k in 1..=count {
                s += levels(k) * (2.0 * PI * k as f64 * hertz * time).sin();
            }
            x[a + j] += (level * fade * s) as f32;
        }
    }

    fn correlation(a: &[f32], b: &[f32]) -> f64 {
        let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
        for (x, y) in a.iter().zip(b) {
            ab += f64::from(*x) * f64::from(*y);
            aa += f64::from(*x).powi(2);
            bb += f64::from(*y).powi(2);
        }
        ab / (aa * bb).sqrt().max(1e-30)
    }

    /// How far a part is from what it should be, in dB of signal over error.
    fn clean(part: &[f32], truth: &[f32]) -> f64 {
        let signal: f64 = truth.iter().map(|s| f64::from(*s).powi(2)).sum();
        let error: f64 = part.iter().zip(truth).map(|(p, t)| (f64::from(*p) - f64::from(*t)).powi(2)).sum();
        10.0 * (signal / error.max(1e-30)).log10()
    }

    fn jingle() -> (Vec<f32>, Vec<f32>, Vec<f32>) {
        let seconds = 4.0;
        let n = (seconds * f64::from(RATE)) as usize;
        let (mut bass, mut lead, mut drums) = (vec![0.0f32; n], vec![0.0f32; n], vec![0.0f32; n]);
        // A saw bass, a square lead (odd harmonics), each a note an eighth of a bar.
        let bass_keys = [36.0, 36.0, 43.0, 41.0, 36.0, 39.0, 43.0, 41.0];
        let lead_keys = [72.0, 76.0, 79.0, 84.0, 83.0, 79.0, 76.0, 74.0];
        for (i, key) in bass_keys.iter().chain(&bass_keys).enumerate() {
            add_tone(&mut bass, key_hz(*key), i as f64 * 0.25, 0.24, 0.12, &|k| 1.0 / k as f64);
        }
        for (i, key) in lead_keys.iter().chain(&lead_keys).enumerate() {
            add_tone(&mut lead, key_hz(*key), i as f64 * 0.25 + 0.02, 0.2, 0.08, &|k| {
                if k % 2 == 1 { 1.0 / k as f64 } else { 0.0 }
            });
        }
        // Noise hats on the off beats, a falling sine kick on the beats.
        let mut seed = 12345u32;
        for i in 0..16 {
            let a = (i as f64 * 0.25 * f64::from(RATE)) as usize;
            if i % 2 == 0 {
                let mut phase = 0.0;
                for j in 0..(0.15 * f64::from(RATE)) as usize {
                    let time = j as f64 / f64::from(RATE);
                    phase += 2.0 * PI * (50.0 + 100.0 * (-time * 30.0).exp()) / f64::from(RATE);
                    drums[a + j] += (0.5 * (-time * 20.0).exp() * phase.sin()) as f32;
                }
            } else {
                let mut last = 0.0f64;
                for j in 0..(0.06 * f64::from(RATE)) as usize {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let white = f64::from(seed >> 8) / f64::from(1u32 << 24) * 2.0 - 1.0;
                    let high = white - last;
                    last = white;
                    let time = j as f64 / f64::from(RATE);
                    drums[a + j] += (0.15 * (-time * 60.0).exp() * high) as f32;
                }
            }
        }
        (bass, lead, drums)
    }

    #[test]
    #[ignore]
    fn show_the_jingle_s_notes() {
        let (bass, lead, drums) = jingle();
        let mix: Vec<f32> = (0..bass.len()).map(|j| bass[j] + lead[j] + drums[j]).collect();
        let grid = Grid::new(f64::from(RATE), mix.len());
        let magnitudes = grid.magnitudes(&mix);
        let (held, struck) = still(&grid, &magnitudes);
        let mut found = notes(&grid, &magnitudes, &held, &struck);
        let seconds = grid.hop as f64 / f64::from(RATE);
        gather(&mut found, seconds);
        for n in &found {
            let f: Vec<String> = n.balance().iter().map(|b| b.map_or("-".into(), |v| format!("{v:.0}"))).collect();
            let (decay, rise) = n.shape(seconds);
            println!(
                "{:5.2}s {:3} win key {:5.1} inst {} energy {:.2e} decay {decay:.0} rise {rise:.2} bal {}",
                n.frames[0].0 as f64 * seconds,
                n.frames.len(),
                n.key(),
                n.instrument,
                n.energy(),
                f.join(" ")
            );
        }
    }

    #[test]
    fn a_jingle_s_bass_lead_and_drums_are_taken_apart_and_add_up_to_it() {
        let (bass, lead, drums) = jingle();
        let n = bass.len();
        let mix: Vec<f32> = (0..n).map(|j| bass[j] + lead[j] + drums[j]).collect();
        let parts = separate(&mix, &mix, RATE, &mut |_| {}).expect("taken apart");
        let power = |x: &[f32]| x.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>();
        let all = power(&mix);
        let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| f64::from(*x) * f64::from(*y)).sum::<f64>();
        let said: Vec<String> = parts
            .iter()
            .map(|p| {
                format!(
                    "{} [bass {:.2} lead {:.2} drums {:.2}]",
                    p.said(),
                    dot(&p.left, &bass) / power(&bass),
                    dot(&p.left, &lead) / power(&lead),
                    dot(&p.left, &drums) / power(&drums)
                )
            })
            .chain(std::iter::once(format!(
                "truth: bass {:.2} lead {:.2} drums {:.2}",
                power(&bass) / all,
                power(&lead) / all,
                power(&drums) / all
            )))
            .collect();
        // They add up to the recording.
        let mut sum = vec![0.0f32; n];
        for p in &parts {
            for (s, v) in sum.iter_mut().zip(&p.left) {
                *s += v;
            }
        }
        assert!(clean(&sum, &mix) > 40.0, "{:.1} dB: {said:?}", clean(&sum, &mix));
        let find =
            |role: Role| parts.iter().find(|p| p.role == role).unwrap_or_else(|| panic!("no {role:?}: {said:?}"));
        let b = find(Role::Bass);
        let l = find(Role::Lead);
        assert!(clean(&b.left, &bass) > 6.0, "bass {:.1} dB: {said:?}", clean(&b.left, &bass));
        assert!(clean(&l.left, &lead) > 8.0, "lead {:.1} dB: {said:?}", clean(&l.left, &lead));
        assert_eq!(b.lowest, Some(36), "{said:?}");
        assert_eq!(l.highest, Some(84), "{said:?}");
        // The drums: every hit part together is near them.
        let mut hit = vec![0.0f32; n];
        for p in parts.iter().filter(|p| matches!(p.role, Role::Kick | Role::Snare | Role::Hats | Role::Drum)) {
            for (s, v) in hit.iter_mut().zip(&p.left) {
                *s += v;
            }
        }
        assert!(correlation(&hit, &drums) > 0.75, "drums {:.2}: {said:?}", correlation(&hit, &drums));
        assert!(parts.iter().any(|p| p.role == Role::Kick), "{said:?}");
        assert!(parts.iter().any(|p| p.role == Role::Hats), "{said:?}");
    }

    #[test]
    fn one_instrument_is_one_part() {
        let n = 2 * RATE as usize;
        let mut x = vec![0.0f32; n];
        for (i, key) in [60.0, 64.0, 67.0, 72.0, 67.0, 64.0, 60.0, 55.0].iter().enumerate() {
            add_tone(&mut x, key_hz(*key), i as f64 * 0.25, 0.24, 0.2, &|k| 1.0 / (k * k) as f64);
        }
        let parts = separate(&x, &x, RATE, &mut |_| {}).expect("taken apart");
        let said: Vec<String> = parts.iter().map(Part::said).collect();
        let tonal: Vec<&Part> = parts.iter().filter(|p| !matches!(p.role, Role::Rest)).collect();
        assert_eq!(tonal.len(), 1, "{said:?}");
        assert!(tonal[0].share > 0.85, "{said:?}");
    }
}

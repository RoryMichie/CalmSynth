//! The notes of a recording that plays several: a jingle, a buzzer of two tones, a chime. Each is
//! found where it begins, and made a stretch of its own in two tables: its tones, sines followed
//! from where it begins until they have died, through the notes after it; and what is left while
//! it is the newest, its strike and its breath, band by band. Both are read by
//! wavetable (additive), and the notes played as they came make the recording again
//! (docs/cli/imitate.md, section 6.3).
//!
//! What a note's tones leave, their beginnings smeared, their levels misread, is in what is left,
//! so an error in the tones moves sound from one note to its neighbour and never loses it.

use std::f64::consts::TAU;

use calmsynth_dsp::fft::{Complex, ComplexFft, Direction};
use calmsynth_dsp::files::MOST_FRAMES;
use calmsynth_dsp::wavetable::Wavetable;

/// The most notes: a key each, from C4 up.
pub const MOST_NOTES: usize = 48;
/// The shortest and longest the tables' frames are apart, in seconds.
const FRAME: f64 = 0.003;
const LONGEST_FRAME: f64 = 0.008;
/// Notes begin at least this far apart, in seconds.
const APART: f64 = 0.045;
/// The most tones begun by one note.
const MOST_TONES: usize = 40;
/// Silent frames after each note, which its end goes round.
const REST: usize = 3;

/// One note: where it begins in the recording and how long its stretch lasts, in seconds; its
/// first frame and the first silent one after it; and its pitch as heard, where it has one.
#[derive(Clone, Debug)]
pub struct Note {
    pub start: f64,
    pub length: f64,
    pub first: usize,
    pub silent: usize,
    pub hertz: Option<f64>,
    /// The note alone, as its stretch of the tables plays it, at the recording's rate.
    pub sound: Vec<f32>,
}

/// A recording's notes, and the tables they are in.
#[derive(Clone, Debug)]
pub struct Notes {
    pub notes: Vec<Note>,
    /// Seconds from one frame to the next, and how many frames.
    pub frame: f64,
    pub frames: usize,
    pub tones: Table,
    pub rest: Table,
}

/// A table, and where its partials sit: `lowest` hertz, each `ratio` over the last up to partial
/// `bend`, and from there each `step` hertz over the last.
#[derive(Clone, Debug)]
pub struct Table {
    pub table: std::sync::Arc<Wavetable>,
    pub places: Places,
}

#[derive(Clone, Copy, Debug)]
pub struct Places {
    pub lowest: f64,
    pub ratio: f64,
    pub bend: usize,
    pub step: f64,
    pub count: usize,
}

impl Places {
    fn new(lowest: f64, highest: f64, ratio: f64, step: f64) -> Self {
        let turn = step / (ratio - 1.0);
        let bend = 1 + ((turn / lowest).ln() / ratio.ln()).ceil().max(0.0) as usize;
        let mut places = Self { lowest, ratio, bend, step, count: 1 };
        while places.hertz(places.count) < highest && places.count < 1000 {
            places.count += 1;
        }
        places
    }

    /// Where partial `at`, from 0, sits.
    pub fn hertz(&self, at: usize) -> f64 {
        let n = at + 1;
        let geometric = self.lowest * self.ratio.powi(n.min(self.bend) as i32 - 1);
        geometric + n.saturating_sub(self.bend) as f64 * self.step
    }

    /// As a ratio formula of the partial's number, over `root` hertz.
    pub fn formula(&self, root: f64) -> String {
        format!(
            "{} * {} ^ (min(n, {}) - 1) + max(n - {}, 0) * {}",
            self.lowest / root,
            self.ratio,
            self.bend,
            self.bend,
            self.step / root
        )
    }
}

/// Where notes begin, in seconds: where the spectrum, in compressed levels, rises all at once.
pub fn onsets(x: &[f64], rate: f64) -> Vec<f64> {
    let bits = (0.023 * rate).log2().round() as u32;
    let size = 1usize << bits;
    let hop = (0.004 * rate).round().max(1.0) as usize;
    let fft = ComplexFft::new(bits, Direction::Forward);
    let window: Vec<f64> = (0..size).map(|n| 0.5 - 0.5 * (TAU * (n as f64 + 0.5) / size as f64).cos()).collect();
    // From before its first sample, so that a note it begins with rises too.
    let count = x.len() / hop + 1;
    let spectra: Vec<Vec<f64>> = (0..count)
        .map(|j| {
            let from = (j * hop) as isize - size as isize / 2;
            let mut data: Vec<Complex> = (0..size as isize)
                .map(|n| {
                    let s = usize::try_from(from + n).ok().and_then(|n| x.get(n)).copied().unwrap_or(0.0);
                    Complex::new((s * window[n as usize]) as f32, 0.0)
                })
                .collect();
            fft.run(&mut data);
            data[1..size / 2].iter().map(|c| f64::from(c.abs())).collect()
        })
        .collect();
    let loudest = spectra.iter().flatten().copied().fold(0.0, f64::max);
    if loudest <= 0.0 {
        return Vec::new();
    }
    let levels: Vec<Vec<f64>> = spectra.iter().map(|s| s.iter().map(|v| (200.0 * v / loudest).ln_1p()).collect()).collect();
    const LAG: usize = 3;
    let silent = vec![0.0; size / 2 - 1];
    let flux: Vec<f64> = (0..count)
        .map(|j| {
            let before = if j >= LAG { &levels[j - LAG] } else { &silent };
            let last = before.len() - 1;
            // Against the loudest of its neighbours before: a vibrato is no note.
            levels[j]
                .iter()
                .enumerate()
                .map(|(k, v)| (v - before[k.saturating_sub(1)].max(before[k]).max(before[(k + 1).min(last)])).max(0.0))
                .sum()
        })
        .collect();
    let most = flux.iter().copied().fold(0.0, f64::max);
    let apart = (APART * rate / hop as f64) as usize;
    let around = (0.2 * rate / hop as f64) as usize;
    if std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some() {
        let said: Vec<String> = flux.iter().enumerate().map(|(j, f)| format!("{:.3}:{f:.0}", (j * hop) as f64 / rate)).collect();
        eprintln!("rises: {}", said.join(" "));
    }
    let mut found = Vec::new();
    for j in 0..count {
        let near = &flux[j.saturating_sub(apart)..(j + apart + 1).min(count)];
        let mut local = flux[j.saturating_sub(around)..(j + around + 1).min(count)].to_vec();
        local.sort_by(f64::total_cmp);
        let usual = local[local.len() / 2];
        if flux[j] > 0.0 && flux[j] >= near.iter().copied().fold(0.0, f64::max) && flux[j] > 0.1 * most + 1.5 * usual {
            // It rose between the frame before and this one's middle.
            let at = ((j as f64 - 0.5 * LAG as f64) * hop as f64 / rate).max(0.0);
            // A recording cut off rises too, in a click that is no note.
            let ends = x.len() as f64 / rate - at < APART;
            if !ends && found.last().is_none_or(|&last: &f64| at - last >= 0.8 * APART) {
                found.push(at);
            }
        }
    }
    // It begins with a note, though one too soft to be found by its rise.
    match found.first_mut() {
        Some(first) if *first < APART => *first = 0.0,
        Some(_) => found.insert(0, 0.0),
        None => {}
    }
    found
}

/// One tone, from the note that began it on: its level and its phase beside its hertz at every
/// [`super::HOP_SECONDS`] of the recording.
struct Tone {
    note: usize,
    hertz: f64,
    levels: Vec<f64>,
    phases: Vec<f64>,
}

/// A value read every [`super::HOP_SECONDS`], at `seconds`, in a line between.
fn at(values: &[f64], seconds: f64) -> f64 {
    let place = (seconds / super::HOP_SECONDS).max(0.0);
    let below = (place as usize).min(values.len().saturating_sub(1));
    let above = (below + 1).min(values.len().saturating_sub(1));
    values.get(below).map_or(0.0, |v| v + (values[above] - v) * (place - below as f64).clamp(0.0, 1.0))
}

/// The tones in `x` over these seconds, the loudest first: peaks that stand out of the spectrum
/// about them.
fn peaks(x: &[f64], rate: f64, from: f64, to: f64) -> Vec<(f64, f64)> {
    let (a, b) = ((from * rate) as usize, ((to * rate) as usize).min(x.len()));
    if b < a + 64 {
        return Vec::new();
    }
    let length = b - a;
    let bits = ((8 * length) as f64).log2().ceil().max((rate / 2.0).log2()) as u32;
    let size = 1usize << bits;
    let mut data = vec![Complex::ZERO; size];
    for (n, d) in data[..length].iter_mut().enumerate() {
        let window = 0.5 - 0.5 * (TAU * (n as f64 + 0.5) / length as f64).cos();
        *d = Complex::new((x[a + n] * window) as f32, 0.0);
    }
    ComplexFft::new(bits, Direction::Forward).run(&mut data);
    let levels: Vec<f64> = data[..size / 2].iter().map(|c| f64::from(c.abs())).collect();
    let bin = rate / size as f64;
    let loudest = levels.iter().copied().fold(0.0, f64::max);
    // The main lobe of the window is this many bins to its first null.
    let lobe = (2.0 / (to - from) / bin) as usize;
    let wide = (6 * lobe).max(4);
    let mut found: Vec<(f64, f64)> = Vec::new();
    for k in 1..levels.len() - 1 {
        let hertz = k as f64 * bin;
        if levels[k] < 0.006 * loudest || levels[k] < levels[k - 1] || levels[k] <= levels[k + 1] || !(45.0..12_000.0).contains(&hertz) {
            continue;
        }
        if levels[k.saturating_sub(lobe / 2)..(k + lobe / 2).min(levels.len())].iter().any(|v| *v > levels[k]) {
            continue;
        }
        let mut about: Vec<f64> = levels[k.saturating_sub(wide)..(k + wide).min(levels.len())].iter().step_by((lobe / 8).max(1)).copied().collect();
        about.sort_by(f64::total_cmp);
        if levels[k] < 4.0 * about[about.len() / 2] {
            continue;
        }
        let (l, c, r) = (levels[k - 1].max(1e-12).ln(), levels[k].max(1e-12).ln(), levels[k + 1].max(1e-12).ln());
        let bend = l - 2.0 * c + r;
        let off = if bend < 0.0 { (0.5 * (l - r) / bend).clamp(-0.5, 0.5) } else { 0.0 };
        found.push(((k as f64 + off) * bin, levels[k]));
    }
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    found.truncate(MOST_TONES);
    found
}

/// The pitch `x` sounds at between two moments, in hertz, by its tones.
pub fn pitch_between(x: &[f64], rate: f64, from: f64, to: f64) -> Option<f64> {
    pitch_of(&peaks(x, rate, from, to))
}

/// A tone of `hertz` measured in `x`, over a width that tells it from what is `apart` hertz off.
fn measured(x: &[f64], hertz: f64, apart: f64, rate: f64) -> (Vec<f64>, Vec<f64>) {
    let cycles: Vec<f64> = (0..x.len()).map(|n| hertz * n as f64 / rate).collect();
    let width = (1.0 / apart.max(1.0)).clamp(0.005, 0.02).max(1.0 / hertz);
    super::track::harmonic(x, &cycles, 1, (width * rate) as usize, rate)
}

fn take_out(x: &mut [f64], tone: &Tone, rate: f64) {
    let last = tone.levels.iter().rposition(|v| *v > 0.0).unwrap_or(0);
    let first = tone.levels.iter().position(|v| *v > 0.0).unwrap_or(0).saturating_sub(1);
    let sample = |j: usize| (j as f64 * super::HOP_SECONDS * rate) as usize;
    let end = sample(last + 2).min(x.len());
    for (n, s) in x.iter_mut().enumerate().take(end).skip(sample(first)) {
        let t = n as f64 / rate;
        *s -= at(&tone.levels, t) * (TAU * (tone.hertz * t + at(&tone.phases, t)).fract()).sin();
    }
}

/// The pitch a note's tones make, as it is heard: the hertz whose harmonics hold the most of
/// them, one of its tones or a small share of one.
fn pitch_of(tones: &[(f64, f64)]) -> Option<f64> {
    let loudest = tones.iter().map(|t| t.1).fold(0.0, f64::max);
    let mut best: Option<(f64, f64)> = None;
    for &(hertz, _) in tones.iter().filter(|t| t.1 > 0.2 * loudest) {
        for share in 1..=3 {
            let f0 = hertz / f64::from(share);
            // Of a chord, the note its loudest tone is in.
            let of_loudest = tones.iter().filter(|t| t.1 >= loudest).any(|t| {
                let k = (t.0 / f0).round();
                (1.0..=10.0).contains(&k) && (t.0 / (k * f0)).log2().abs() < 0.02
            });
            if f0 < 45.0 || !of_loudest {
                continue;
            }
            let score: f64 = (1..=10)
                .map(|k| {
                    let place = f0 * f64::from(k);
                    let held = tones.iter().filter(|t| (t.0 / place).log2().abs() < 0.02).map(|t| t.1).fold(0.0, f64::max);
                    // A harmonic that is not there counts against it.
                    if held > 0.03 * loudest { held * 0.85f64.powi(k - 1) } else { -0.05 * loudest }
                })
                .sum();
            if best.is_none_or(|b| score > b.1 * 1.02) {
                best = Some((f0, score));
            }
        }
    }
    let f0 = best?.0;
    // By all its harmonics, the louder and the higher telling it finer.
    let (sum, weight) = (1..=10).fold((0.0, 0.0), |(sum, weight), k| {
        let k = f64::from(k);
        tones
            .iter()
            .filter(|t| (t.0 / (k * f0)).log2().abs() < 0.02 && t.1 > 0.03 * loudest)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or((sum, weight), |t| (sum + t.1 * k * t.0 / k, weight + t.1 * k))
    });
    Some(if weight > 0.0 { sum / weight } else { f0 })
}

/// Splits a recording into its notes, begun at `starts`.
pub fn split(x: &[f64], rate: f64, starts: &[f64]) -> Result<Notes, String> {
    let seconds = x.len() as f64 / rate;
    let hops = (seconds / super::HOP_SECONDS) as usize + 2;
    let ends: Vec<f64> = (0..starts.len()).map(|k| starts.get(k + 1).copied().unwrap_or(seconds)).collect();
    let mut left = x.to_vec();
    let mut tones: Vec<Tone> = Vec::new();
    let mut pitches = Vec::new();
    for (k, (&start, &end)) in starts.iter().zip(&ends).enumerate() {
        let (a, b) = ((start / super::HOP_SECONDS).ceil() as usize, ((end / super::HOP_SECONDS).ceil() as usize).min(hops));
        // Those still sounding, loudest first: each goes on into this note while it is no louder
        // than it was, and ends where it is struck again.
        let mut sounding: Vec<usize> = (0..tones.len()).filter(|&i| a > 0 && tones[i].levels.get(a - 1).is_some_and(|v| *v > 0.0)).collect();
        sounding.sort_by(|&i, &j| tones[j].levels[a - 1].total_cmp(&tones[i].levels[a - 1]));
        for i in sounding {
            let before = tones[i].levels[a - 1];
            let (levels, phases) = measured(&left, tones[i].hertz, 60.0, rate);
            let from = (a + 6).min(b.saturating_sub(1));
            let after = levels[from.min(levels.len() - 1)..(from + 12).min(b).min(levels.len()).max(from.min(levels.len() - 1) + 1)]
                .iter()
                .copied()
                .fold(0.0, f64::max);
            let loudest = tones[i].levels.iter().copied().fold(0.0, f64::max);
            let struck = after > 1.2 * before;
            let mut extension = Tone { note: tones[i].note, hertz: tones[i].hertz, levels: vec![0.0; hops], phases: vec![0.0; hops] };
            let mut held = before;
            for j in a..b.min(levels.len()) {
                // Never louder than it was, and gone 55 dB under its loudest.
                held = if struck { held * 0.6 } else { levels[j].min(held * 1.01) };
                if held < 0.0018 * loudest {
                    break;
                }
                extension.levels[j] = held;
                extension.phases[j] = if struck { tones[i].phases[a - 1] } else { phases[j] };
            }
            // The phase it had, by whole cycles, so a line between the two is no spin.
            let turn = (extension.phases[a.min(hops - 1)] - tones[i].phases[a - 1]).round();
            for p in &mut extension.phases[a..b.min(hops)] {
                *p -= turn;
            }
            take_out(&mut left, &extension, rate);
            for j in a..b.min(hops) {
                tones[i].levels[j] = extension.levels[j];
                tones[i].phases[j] = extension.phases[j];
            }
        }
        // And those it begins.
        let window_from = start + 0.004f64.min(0.1 * (end - start));
        let found: Vec<f64> = peaks(&left, rate, window_from, end.min(window_from + 0.1)).into_iter().map(|p| p.0).collect();
        let mut heard = Vec::new();
        for (i, &hertz) in found.iter().enumerate() {
            let apart = found.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, f)| (f - hertz).abs()).fold(200.0, f64::min);
            let (levels, phases) = measured(&left, hertz, apart, rate);
            let mut tone = Tone { note: k, hertz, levels: vec![0.0; hops], phases: vec![0.0; hops] };
            for j in a..b.min(levels.len()) {
                tone.levels[j] = levels[j];
                tone.phases[j] = phases[j];
            }
            if a > 0 {
                tone.phases[a - 1] = tone.phases[a.min(hops - 1)];
            }
            take_out(&mut left, &tone, rate);
            let n = (b.min(levels.len()).saturating_sub(a)).max(1) as f64;
            heard.push((hertz, (tone.levels.iter().map(|v| v * v).sum::<f64>() / n).sqrt()));
            tones.push(tone);
        }
        pitches.push(pitch_of(&heard));
    }
    // How long each note is heard: until its last tone is gone, or the next note begins.
    let lengths: Vec<f64> = (0..starts.len())
        .map(|k| {
            let last = tones
                .iter()
                .filter(|t| t.note == k)
                .filter_map(|t| t.levels.iter().rposition(|v| *v > 0.0))
                .max()
                .map_or(0.0, |j| (j + 1) as f64 * super::HOP_SECONDS);
            last.max(ends[k]).min(seconds) - starts[k]
        })
        .collect();
    // Room for them all, a frame before each and the silent ones after, and one silent stretch at
    // the start, for a key with no note.
    let spare = REST + (REST + 3) * starts.len() + 2;
    let total: f64 = lengths.iter().sum();
    let frame = FRAME.max(total / (MOST_FRAMES - spare) as f64);
    if frame > LONGEST_FRAME {
        return Err("its notes are too long to keep, all together more than about six seconds; shorten it first".into());
    }
    let mut notes = Vec::new();
    let mut next = REST;
    for (k, &start) in starts.iter().enumerate() {
        let count = (lengths[k] / frame).ceil() as usize + 2;
        notes.push(Note { start, length: count as f64 * frame, first: next, silent: next + count, hertz: pitches[k], sound: alone(&tones, &left, k, (start, ends[k], start + lengths[k]), rate) });
        next += count + REST;
    }
    let frames = next;
    let tones = tones_table(&tones, &notes, frames, frame, rate);
    let rest = rest_table(&left, &notes, &ends, frames, frame, rate);
    Ok(Notes { notes, frame, frames, tones, rest })
}

/// Note `k` by itself: its tones, and what they leave until the next begins, fading in and out
/// over a frame, from where it begins to where it is over.
fn alone(tones: &[Tone], left: &[f64], k: usize, (start, end, over): (f64, f64, f64), rate: f64) -> Vec<f32> {
    let sample = |t: f64| ((t.max(0.0) * rate) as usize).min(left.len());
    let mut tonal = vec![0.0; left.len()];
    for tone in tones.iter().filter(|t| t.note == k) {
        take_out(&mut tonal, tone, rate);
    }
    let first = sample(start - FRAME);
    (first..sample(over))
        .map(|n| {
            let t = n as f64 / rate;
            // At the very start there is nothing before to fade from.
            let begun = if first == 0 { 1.0 } else { ((t - start + FRAME) / FRAME).clamp(0.0, 1.0) };
            let share = begun * ((end - t) / FRAME).clamp(0.0, 1.0);
            (share * left[n] - tonal[n]) as f32
        })
        .collect()
}

/// When frame `j` of a note is, in the recording: its first is silent, a frame before it begins.
fn moment(note: &Note, j: usize, frame: f64) -> f64 {
    note.start + (j as f64 - 1.0) * frame
}

/// The notes' tones, each on the free partial nearest its hertz, its phase carrying it from there.
fn tones_table(tones: &[Tone], notes: &[Note], frames: usize, frame: f64, rate: f64) -> Table {
    let places = Places::new(46.0, 12_500f64.min(0.45 * rate), 1.03, 90.0 * FRAME / frame);
    let mut levels = vec![vec![0.0; frames]; places.count];
    let mut phases = vec![vec![0.0; frames]; places.count];
    for (k, note) in notes.iter().enumerate() {
        let mut taken = vec![false; places.count];
        // They were found loudest first, so the loudest choose first.
        for tone in tones.iter().filter(|t| t.note == k) {
            // Within what wavetable (additive) moves a partial by, and under half a turn a frame.
            let reach = |g: f64| (0.045 * g).min(0.4 / frame);
            let Some(p) = (0..places.count)
                .filter(|&p| !taken[p] && (places.hertz(p) - tone.hertz).abs() < reach(places.hertz(p)))
                .min_by(|&a, &b| (places.hertz(a) - tone.hertz).abs().total_cmp(&(places.hertz(b) - tone.hertz).abs()))
            else {
                continue;
            };
            taken[p] = true;
            let place = places.hertz(p);
            for j in 0..note.silent - note.first {
                let t = moment(note, j, frame);
                let since = j as f64 * frame;
                levels[p][note.first + j] = if j == 0 { 0.0 } else { at(&tone.levels, t) };
                phases[p][note.first + j] =
                    (tone.hertz - place) * since + tone.hertz * moment(note, 0, frame) + at(&tone.phases, t.max(note.start));
            }
        }
    }
    Table { table: std::sync::Arc::new(super::table_of(&levels, &phases)), places }
}

/// What the tones leave, each moment the newest note's: cut into bands that overlap and add back
/// up to it, each band a partial, its level and phase the band's own.
fn rest_table(left: &[f64], notes: &[Note], ends: &[f64], frames: usize, frame: f64, rate: f64) -> Table {
    let places = Places::new(40.0, 16_000f64.min(0.48 * rate), 1.04, 70.0 * FRAME / frame);
    let bits = ((left.len() + (0.1 * rate) as usize) as f64).log2().ceil() as u32;
    let size = 1usize << bits;
    let mut data = vec![Complex::ZERO; size];
    for (d, s) in data.iter_mut().zip(left) {
        *d = Complex::new(*s as f32, 0.0);
    }
    ComplexFft::new(bits, Direction::Forward).run(&mut data);
    let bin = rate / size as f64;
    // Each band turned down to nothing hertz and kept at a small rate, over 2 kHz.
    let small = bits - ((rate / 2000.0).log2().floor() as u32).min(bits - 4);
    let small_size = 1usize << small;
    let small_rate = small_size as f64 * bin;
    let inverse = ComplexFft::new(small, Direction::Inverse);
    let rows: Vec<(Vec<f64>, Vec<f64>)> = crate::fit::in_parallel(places.count, |p| {
        let here = places.hertz(p);
        let (below, above) = (if p == 0 { 0.0 } else { places.hertz(p - 1) }, places.hertz(p + 1));
        let middle = (here / bin).round() as isize;
        let mut band = vec![Complex::ZERO; small_size];
        for k in (below / bin).ceil() as isize..=(above / bin).floor() as isize {
            let hertz = k as f64 * bin;
            let weight = if hertz <= here {
                if p == 0 { 1.0 } else { (hertz - below) / (here - below) }
            } else if p + 1 == places.count {
                1.0
            } else {
                (above - hertz) / (above - here)
            };
            if k > 0 && (k as usize) < size / 2 {
                let into = (k - middle).rem_euclid(small_size as isize) as usize;
                band[into] = data[k as usize].scale((2.0 * weight / size as f64) as f32);
            }
        }
        inverse.run(&mut band);
        // The hertz it was turned down by is a whole bin, a little off the partial's own.
        let turned = middle as f64 * bin;
        let (mut levels, mut phases) = (vec![0.0; frames], vec![0.0; frames]);
        for (note, &end) in notes.iter().zip(ends) {
            for j in 0..note.silent - note.first {
                let t = moment(note, j, frame);
                // Fading into the next note's over a frame, as that one fades in.
                let share = if j == 0 { 0.0 } else { ((end - t) / frame).clamp(0.0, 1.0) };
                let place = t.max(0.0) * small_rate;
                let n = (place as usize).min(small_size - 2);
                let value = band[n].lerp(band[n + 1], (place - n as f64).clamp(0.0, 1.0) as f32);
                let since = j as f64 * frame;
                levels[note.first + j] = share * f64::from(value.abs());
                phases[note.first + j] =
                    f64::from(value.im).atan2(f64::from(value.re)) / TAU + 0.25 + turned * t - here * since;
            }
        }
        (levels, phases)
    });
    let (levels, phases): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
    Table { table: std::sync::Arc::new(super::table_of(&levels, &phases)), places }
}

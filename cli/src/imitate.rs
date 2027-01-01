//! Imitating a recording (docs/cli/imitate.md): a patch that sounds like it, synthesized from
//! what is measured off it, by one of several engines. None of the recording's samples are in
//! it, but most engines keep its spectrum through time in a table: the additive one its
//! partials' levels and phases, the wavetable one its harmonics' levels, and the rest, where it
//! brings them nearer, its level in bands as a filter table. What follows is the physical
//! models, the engine where none is asked for.
//!
//! What is struck or plucked rings as the sum of its modes, each a frequency, a decay, and a
//! strength (calmsynth_dsp::modal), and the recording says what they are. Its modes are found in
//! a long spectrum and a short one, so that a mode that is gone in a tenth of a second is found
//! as well as two a hertz apart; each one's decay is read off its own envelope, heard through a
//! narrow band about it that has a zero on its nearest neighbours; and the pitch is the
//! fundamental that the most of the modes are harmonics of, stretched as a stiff string's are,
//! or for a bell or a plate, where they are not, its loudest mode. The modes go into
//! resonators of the formula kind, their places as ratios of the pitch, so that the patch plays
//! at every key, each resonator's two decays the loss that fits its modes best (a loss the same
//! for every mode, and one growing with the square of the frequency, as air and the stuff of a
//! bar or a string take their sound). Where the modes' decays do not lie on one such curve,
//! they are parted among as many as six resonators, each with its own.
//!
//! A mallet strikes them, as hard as the modes reach up, so that a softer note is struck
//! softer and duller, as a real one is. How strongly each mode sounds is then measured off the
//! patch as it plays, with the same measure as off the recording, and set so the two agree:
//! the mallet's spectrum, the resonator's own gains, and the measure's own leanings all cancel.
//! What the modes leave over at the start, the scrape of a stick, the chiff of a pipe, is
//! a burst of filtered noise. Last, the decays, the burst, and the mallet's own noise are fitted
//! by CMA-ES (crate::cmaes) against the recording's spectrogram at several sizes and its
//! loudness moment by moment, as `fit` fits.
//!
//! What sustains, bowed or blown, is a bow on a string or a breath in a tube, through a body of
//! modes placed where the recording's spectral envelope peaks, with the models' own controls
//! fitted the same way: an approximation, which the report says.
//!
//! The recording may be stereo or mono, at any rate, in any format crate::decode reads; it is
//! made mono (a side that cancels the other is dropped), its offset taken out, its clipped
//! tops rebuilt, the silence before it and after it left out, and it is cut at
//! [`MOST_SECONDS`].

use std::f64::consts::{SQRT_2, LN_10, PI, TAU};

use std::sync::Arc;

use calmsynth_dsp::wavetable::Wavetable;
use calmsynth_engine::Document;
use serde_json::{Value, json};

use crate::analysis::Sound;
use crate::cmaes;
use crate::compare;
use crate::play::{self, Tail};

/// The longest stretch of a recording listened to, in seconds.
pub const MOST_SECONDS: f64 = 12.0;

/// The longest stretch the patch is fitted over, in seconds: what comes after is the modes'
/// decays, which are measured, not fitted.
mod design;
mod glides;
mod notes;
mod register;
mod track;

const FITTED_SECONDS: f64 = 3.0;

/// How hard the patch is struck when it is measured, and so the velocity at which it is as the
/// recording was.
pub const VELOCITY: f32 = 0.8;

/// ln 1000: a fall of 60 dB in nepers.
const LN_1000: f64 = 6.907_755_278_982_137;

/// The most resonators the modes are parted among.
const MOST_GROUPS: usize = 6;

#[derive(Clone, Debug)]
pub struct Options {
    /// The most modes the patch has.
    pub modes: usize,
    /// The most evaluations the fit makes; 0 for none, the patch as measured.
    pub budget: usize,
    /// The patch's name.
    pub name: String,
    /// What kind of sound the recording is, where the player knows better than the guess.
    pub kind: Option<Kind>,
    /// What plays it.
    pub engine: Engine,
    /// Which version of it: 1 for the nearest, any other for another as near as it can be.
    pub seed: u64,
    /// The recording's pitch in hertz where it is known, for additive: the key nearest plays it,
    /// and every key is in tune with other instruments.
    pub tuned: Option<f64>,
    /// Whether an additive patch holds its tone from just after its attack for as long as its key
    /// is held, where the recording dies away.
    pub sustain: bool,
    /// The player's settings for how it is made.
    pub tune: Tune,
}

/// The player's settings for how an imitation is made, past what plays it: the modelling
/// settings page of Import sample to model (docs/controller/dialogs.md).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tune {
    /// How far an additive imitation's length follows pitch, 0 to 1: at 0 it lasts as long at
    /// every key, at 1 an octave up is through in half the time.
    pub length_follows_pitch: f64,
    /// Whether what is not additive sounds through the recording's tone through time. Shaped
    /// noise has nothing else, and has it either way.
    pub tone_match: bool,
    /// Whether its tone colour stays where it is as it is played higher or lower, as a body's
    /// does; or moves with the note, as a sample's.
    pub fixed_formants: bool,
    /// Whether a held sound held past the recording's end loops through where it is steadiest,
    /// and a falling one falls on; or holds its last moment.
    pub loop_past_end: bool,
    /// Whether a synthesizer's imitation is heard in a room, as most found shots are.
    pub room: bool,
    /// Whether an additive imitation of a harmonic sound changes its harmonics across the keys
    /// as the real instruments most like it do (register.rs), or keeps them as recorded.
    pub register: bool,
}

impl Default for Tune {
    fn default() -> Self {
        Self { length_follows_pitch: 0.0, tone_match: true, fixed_formants: true, loop_past_end: true, room: true, register: true }
    }
}

/// What kind of sound a recording is, which says what model imitates it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Struck or plucked: it rings down by itself.
    Struck,
    /// Bowed: it sounds as long as it is played, its harmonics as a string's.
    Bowed,
    /// Blown: as long as it is played, as a pipe or a reed.
    Blown,
    /// A held tone: as long as it is played, nearly pure, as a whistle's, an ocarina's, a
    /// sine's, or a tuning fork's.
    Tone,
}

impl Kind {
    pub fn parse(text: &str) -> Result<Self, String> {
        match text.trim().to_ascii_lowercase().as_str() {
            "struck" | "plucked" | "struck or plucked" | "decaying" => Ok(Self::Struck),
            "bowed" => Ok(Self::Bowed),
            "blown" => Ok(Self::Blown),
            "tone" | "pure" | "pure tone" | "held tone" | "whistled" | "whistle" => Ok(Self::Tone),
            _ => Err(format!("\"{text}\" is not a kind of sound: struck, plucked, bowed, blown, or tone")),
        }
    }

    fn words(self) -> &'static str {
        match self {
            Self::Struck => "struck or plucked",
            Self::Bowed => "bowed",
            Self::Blown => "blown",
            Self::Tone => "a held tone",
        }
    }
}

/// What came of it: the patch, and what is to be said.
pub struct Imitation {
    pub document: Document,
    /// The patch as a file's text, the format this CalmSynth writes.
    pub text: String,
    pub said: Vec<String>,
    /// The key at which the patch plays the recording's pitch, as MIDI numbers it.
    pub key: u8,
    /// How far apart the patch and the recording are heard, in dB, over the whole sound.
    pub heard_db: f64,
    /// What plays it.
    pub engine: Engine,
    /// The patch playing the recording's note, as it was judged, and the recording as it was
    /// listened to, at one level: for hearing one beside the other with nothing played again.
    pub heard: Vec<f32>,
    pub recording: Vec<f32>,
    /// The others tried, where each engine was: the nearest first, this one left out.
    pub others: Vec<Imitation>,
    /// By the sequence engine, each note by itself.
    pub notes: Vec<NoteAlone>,
    model: Model,
}

// ---------------------------------------------------------------------------------------------
// The recording, made ready.

struct Prepared {
    rate: f64,
    /// Mono, from a millisecond before the onset.
    x: Vec<f64>,
    /// The recording's own hiss and hum, from before the onset or, where there is too little
    /// of that, from its end, at the same level as `x`: added to the patch's sound when the
    /// two are compared, so that the patch is not counted short for lacking the room's noise.
    noise: Vec<f64>,
    said: Vec<String>,
}

/// One frame's loudest sample, every `hop` samples.
fn peaks_every(x: &[f64], hop: usize) -> Vec<f64> {
    x.chunks(hop.max(1)).map(|c| c.iter().fold(0.0f64, |m, s| m.max(s.abs()))).collect()
}

/// Where a sound begins: the first millisecond within 20 dB of its loudest, moved back over
/// its rise to where it was 60 dB down or as quiet as what came before, 10 ms at most; then a
/// millisecond before that. A finger on a string or a breath before a note, quieter, is
/// what came before.
fn onset(x: &[f64], rate: f64) -> usize {
    let hop = ((rate / 1000.0) as usize).max(1);
    let frames = peaks_every(x, hop);
    let peak = frames.iter().copied().fold(0.0, f64::max);
    if peak <= 0.0 {
        return 0;
    }
    let first = frames.iter().position(|&f| f > peak * 0.1).unwrap_or(0);
    // What is there before it, hiss or hum, which the rise is told apart from.
    let mut before = frames[..first].to_vec();
    before.sort_by(f64::total_cmp);
    let floor = before.get(before.len() / 2).copied().unwrap_or(0.0);
    let mut at = first;
    while at > 0 && first - at < 10 && frames[at - 1] > (peak * 0.001).max(4.0 * floor) {
        at -= 1;
    }
    (at * hop).saturating_sub(hop)
}

/// Rebuilds the tops of a clipped recording: each run of three or more samples held at the
/// loudest, on one side, which a smooth wave at any rate does not do, is redrawn by the cubic that best fits the four samples either side of
/// it, kept beyond the clipping level. Says how many runs there were.
fn unclip(x: &mut [f64]) -> usize {
    let peak = x.iter().fold(0.0f64, |m, s| m.max(s.abs()));
    if peak < 0.25 {
        return 0;
    }
    // Clipping holds samples at one value: within a part in ten thousand of the loudest.
    let level = peak * (1.0 - 1e-4);
    let mut runs = 0;
    let mut n = 0;
    while n < x.len() {
        if x[n].abs() < level {
            n += 1;
            continue;
        }
        let sign = x[n].signum();
        let start = n;
        while n < x.len() && x[n].abs() >= level && x[n].signum() == sign {
            n += 1;
        }
        let end = n;
        if end - start < 3 || start < 4 || end + 4 > x.len() {
            continue;
        }
        runs += 1;
        // Least squares of a cubic in t through the samples start-4..start and end..end+4.
        let points: Vec<(f64, f64)> = (start - 4..start).chain(end..end + 4).map(|k| (k as f64, x[k])).collect();
        let middle = 0.5 * (start + end) as f64;
        let mut ata = [[0.0f64; 4]; 4];
        let mut atb = [0.0f64; 4];
        for &(t, v) in &points {
            let u = (t - middle) / 8.0;
            let row = [1.0, u, u * u, u * u * u];
            for i in 0..4 {
                for j in 0..4 {
                    ata[i][j] += row[i] * row[j];
                }
                atb[i] += row[i] * v;
            }
        }
        if let Some(c) = solve4(ata, atb) {
            for (k, sample) in x.iter_mut().enumerate().take(end).skip(start) {
                let u = (k as f64 - middle) / 8.0;
                let v = c[0] + c[1] * u + c[2] * u * u + c[3] * u * u * u;
                *sample = if v * sign >= level { v } else { sign * level };
            }
        }
    }
    runs
}

fn solve4(mut a: [[f64; 4]; 4], mut b: [f64; 4]) -> Option<[f64; 4]> {
    for col in 0..4 {
        let pivot = (col..4).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1e-12 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        for row in col + 1..4 {
            let f = a[row][col] / a[col][col];
            for k in col..4 {
                a[row][k] -= f * a[col][k];
            }
            b[row] -= f * b[col];
        }
    }
    let mut x = [0.0; 4];
    for row in (0..4).rev() {
        let s: f64 = (row + 1..4).map(|k| a[row][k] * x[k]).sum();
        x[row] = (b[row] - s) / a[row][row];
    }
    Some(x)
}

fn prepare(sound: &Sound) -> Result<Prepared, String> {
    let rate = f64::from(sound.rate);
    if sound.rate < 8000 {
        return Err(format!("its sample rate, {} Hz, is too low to hear a model by", sound.rate));
    }
    let mut said = Vec::new();
    let left: Vec<f64> = sound.left.iter().map(|&s| f64::from(s)).collect();
    let right: Vec<f64> = sound.right.iter().map(|&s| f64::from(s)).collect();
    let energy = |v: &[f64]| v.iter().map(|s| s * s).sum::<f64>();
    let (el, er) = (energy(&left), energy(&right));
    let stereo = left != right;
    let mid: Vec<f64> = left.iter().zip(&right).map(|(l, r)| 0.5 * (l + r)).collect();
    let mut x = if stereo && energy(&mid) < 0.125 * (el + er) {
        said.push(format!(
            "Its two channels cancel each other when added, so the {} alone was listened to.",
            if el >= er { "left" } else { "right" }
        ));
        if el >= er { left } else { right }
    } else {
        if stereo {
            said.push("Its two channels were averaged.".into());
        }
        mid
    };
    if x.iter().all(|s| s.abs() < 1e-6) {
        return Err("it is silent".into());
    }
    let mean = x.iter().sum::<f64>() / x.len() as f64;
    let peak_before = x.iter().fold(0.0f64, |m, s| m.max(s.abs()));
    if mean.abs() > 1e-4 * peak_before.max(1e-9) * 10.0 {
        said.push(format!("An offset of {:.1} percent of its peak was taken out.", 100.0 * mean.abs() / peak_before));
    }
    for s in &mut x {
        *s -= mean;
    }
    let runs = unclip(&mut x);
    if runs > 0 {
        said.push(format!("It was clipped in {runs} places, and the flattened tops were rebuilt."));
    }
    // A blocker of what is left of the offset, at 5 Hz.
    let r = 1.0 - TAU * 5.0 / rate;
    let (mut x1, mut y1) = (0.0, 0.0);
    for s in &mut x {
        let y = *s - x1 + r * y1;
        x1 = *s;
        y1 = y;
        *s = y;
    }
    let start = onset(&x, rate);
    let mut noise: Vec<f64> = x[..start.saturating_sub((0.002 * rate) as usize)].to_vec();
    if start as f64 / rate > 0.01 {
        said.push(format!("{:.2} seconds of silence before it were left out.", start as f64 / rate));
    }
    x.drain(..start);
    // The end: the last 10 ms within 80 dB of its loudest.
    let hop = ((rate / 100.0) as usize).max(1);
    let frames = peaks_every(&x, hop);
    let peak = frames.iter().copied().fold(0.0, f64::max);
    let last = frames.iter().rposition(|&f| f > peak * 1e-4).unwrap_or(0);
    let mut end = ((last + 1) * hop).min(x.len());
    if end as f64 > MOST_SECONDS * rate {
        said.push(format!(
            "It is {:.1} seconds long; the first {MOST_SECONDS:.0} were listened to.",
            end as f64 / rate
        ));
        end = (MOST_SECONDS * rate) as usize;
    }
    if (noise.len() as f64) < 0.02 * rate {
        // From the end, where it has died away into the noise: the last tenth, or 100 ms.
        let take = ((0.1 * rate) as usize).min(x.len() / 10).max(1);
        noise = x[x.len().saturating_sub(take)..].to_vec();
        // Only where it has died away: no quieter than 50 dB under its loudest.
        let quiet = noise.iter().fold(0.0f64, |m, s| m.max(s.abs())) < 0.003 * peak_before;
        if !quiet {
            // Where it rings to its end with nothing before it: the quietest each frequency is
            // over the whole recording, made into a second of noise.
            noise = noise_floor(&x[..end], rate);
        }
    }
    x.truncate(end);
    // What came before is only noise where it is no louder than the sound's quietest: a lead-in
    // that holds some of the sound, a shake before a tambourine's hit, is not taken for its hiss.
    {
        let rms = |v: &[f64]| (v.iter().map(|s| s * s).sum::<f64>() / v.len().max(1) as f64).sqrt();
        let span = ((0.05 * rate) as usize).max(1);
        let quietest = x.chunks(span).filter(|c| c.len() == span).map(rms).fold(f64::INFINITY, f64::min);
        if quietest.is_finite() && rms(&noise) > 3.0 * quietest {
            noise = noise_floor(&x, rate);
        }
    }
    if (x.len() as f64) < 0.03 * rate {
        said.push(format!(
            "It is only {:.0} milliseconds long, too short to tell its modes apart finely.",
            1000.0 * x.len() as f64 / rate
        ));
    }
    // Made as loud as a patch plays, a peak of half of full scale.
    let peak = x.iter().fold(0.0f64, |m, s| m.max(s.abs()));
    for s in &mut x {
        *s *= 0.5 / peak;
    }
    for s in &mut noise {
        *s *= 0.5 / peak;
    }
    if std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some() {
        let rms = |v: &[f64]| (v.iter().map(|s| s * s).sum::<f64>() / v.len().max(1) as f64).sqrt();
        eprintln!("noise: {} samples, {:.1} dB; the sound's last tenth {:.1} dB", noise.len(), 20.0 * rms(&noise).max(1e-12).log10(), 20.0 * rms(&x[x.len() * 9 / 10..]).max(1e-12).log10());
    }
    Ok(Prepared { rate, x, noise, said })
}

/// A second of noise as loud, frequency by frequency, as the quietest tenth of the
/// recording's moments there: its floor, as the minimum of its spectrogram says, made with
/// phases drawn at random.
fn noise_floor(x: &[f64], rate: f64) -> Vec<f64> {
    let size = 2048usize;
    let hop = size / 2;
    if x.len() < 2 * size {
        return Vec::new();
    }
    let window: Vec<f64> = (0..size).map(|n| 0.5 - 0.5 * (TAU * n as f64 / size as f64).cos()).collect();
    let mut frames: Vec<Vec<f64>> = Vec::new();
    let mut at = 0;
    while at + size <= x.len() {
        let mut re: Vec<f64> = (0..size).map(|n| x[at + n] * window[n]).collect();
        let mut im = vec![0.0; size];
        fft(&mut re, &mut im);
        frames.push((0..=size / 2).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).collect());
        at += hop;
    }
    let floor: Vec<f64> = (0..=size / 2)
        .map(|k| {
            let mut v: Vec<f64> = frames.iter().map(|f| f[k]).collect();
            v.sort_by(f64::total_cmp);
            v[v.len() / 10]
        })
        .collect();
    // Noise is smooth across frequency and a mode ringing through every moment is a peak: the
    // median over 600 Hz about each bin, and over 32 bins at least, leaves the peaks out, the
    // window's lobes about them and all.
    let reach = ((300.0 / (rate / size as f64)) as usize).max(16);
    let floor: Vec<f64> = (0..floor.len())
        .map(|k| {
            let mut v: Vec<f64> = floor[k.saturating_sub(reach)..(k + reach + 1).min(floor.len())].to_vec();
            v.sort_by(f64::total_cmp);
            v[v.len() / 2].min(floor[k])
        })
        .collect();
    // Overlap-added frames of that magnitude, each with phases of its own. The tenth of a
    // Rayleigh magnitude's spread is 0.325 of its root mean square, and a Hann window on the
    // way in and again on the way out at half overlap keeps 9/32 of the power: made up here.
    const MADE_UP: f64 = 5.81;
    let length = rate as usize;
    let mut out = vec![0.0; length + size];
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut at = 0;
    while at < length {
        let mut re = vec![0.0; size];
        let mut im = vec![0.0; size];
        for k in 1..size / 2 {
            let phase = TAU * random();
            re[k] = MADE_UP * floor[k] * phase.cos();
            im[k] = MADE_UP * floor[k] * phase.sin();
            re[size - k] = re[k];
            im[size - k] = -im[k];
        }
        // The inverse, by the forward transform of the conjugate.
        for v in &mut im {
            *v = -*v;
        }
        fft(&mut re, &mut im);
        for n in 0..size {
            out[at + n] += re[n] / size as f64 * window[n];
        }
        at += hop;
    }
    out.truncate(length);
    out
}

/// The patch's sound with the recording's noise under it, looped, for comparing.
fn with_noise(y: &[f64], noise: &[f64]) -> Vec<f64> {
    if noise.is_empty() {
        return y.to_vec();
    }
    // Looped back and forth, so that its ends meet without a click.
    let n = noise.len();
    y.iter()
        .enumerate()
        .map(|(k, &v)| {
            let lap = k / n;
            let at = k % n;
            v + if lap % 2 == 0 { noise[at] } else { noise[n - 1 - at] }
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Spectra.

/// A transform in place, of a power of two.
pub(crate) fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -TAU / len as f64;
        let (wr, wi) = (angle.cos(), angle.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0, 0.0);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let next = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = next;
            }
        }
        len <<= 1;
    }
}

/// The magnitude spectrum of `x[from..from + length]` under a Hann window, padded to four
/// times its length or more: magnitudes in amplitude, and the hertz a bin is.
fn spectrum(x: &[f64], from: usize, length: usize, rate: f64) -> (Vec<f64>, f64) {
    let length = length.min(x.len().saturating_sub(from)).max(16);
    let size = (4 * length).next_power_of_two();
    let mut re = vec![0.0; size];
    let mut im = vec![0.0; size];
    let mut sum = 0.0;
    for n in 0..length {
        let w = 0.5 - 0.5 * (TAU * n as f64 / length as f64).cos();
        sum += w;
        re[n] = x.get(from + n).copied().unwrap_or(0.0) * w;
    }
    fft(&mut re, &mut im);
    let scale = 2.0 / sum.max(1e-12);
    let magnitudes = (0..=size / 2).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt() * scale).collect();
    (magnitudes, rate / size as f64)
}

/// The peaks of a spectrum that stand 10 dB or more above the spectrum about them and within
/// 80 dB of its loudest, between 20 Hz and the top: each its hertz, by the parabola through
/// the log magnitudes of it and its neighbours, and its magnitude.
fn peaks(magnitudes: &[f64], bin: f64, top: f64) -> Vec<(f64, f64)> {
    let loudest = magnitudes.iter().copied().fold(0.0, f64::max);
    if loudest <= 0.0 {
        return Vec::new();
    }
    let db: Vec<f64> = magnitudes.iter().map(|&m| 20.0 * m.max(loudest * 1e-9).log10()).collect();
    // The spectrum about each bin: medians of blocks of 60 Hz, or 64 bins, drawn between, wider
    // than the broadest peak a mode makes.
    let block = ((60.0 / bin) as usize).max(64);
    let medians: Vec<f64> = db
        .chunks(block)
        .map(|c| {
            let mut v = c.to_vec();
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        })
        .collect();
    let floor = |k: usize| {
        let at = k as f64 / block as f64 - 0.5;
        let i = at.floor().max(0.0) as usize;
        let j = (i + 1).min(medians.len() - 1);
        let f = (at - i as f64).clamp(0.0, 1.0);
        medians[i.min(medians.len() - 1)] * (1.0 - f) + medians[j] * f
    };
    let top_db = 20.0 * loudest.log10();
    let mut found = Vec::new();
    let first = ((20.0 / bin).ceil() as usize).max(3 + ((0.8 / bin) as usize));
    let last = ((top / bin) as usize).min(db.len().saturating_sub(4));
    for k in first..last {
        let v = db[k];
        if v < top_db - 80.0 || v < floor(k) + 10.0 {
            continue;
        }
        // The loudest within 0.8 Hz either side: the ripples of noise across a broad peak are
        // not modes of their own.
        let near = ((0.8 / bin) as usize).max(3);
        if (k.saturating_sub(near)..=(k + near).min(db.len() - 1)).any(|j| j != k && (db[j] > v || (db[j] == v && j < k))) {
            continue;
        }
        let (a, b, c) = (db[k - 1], v, db[k + 1]);
        let denominator = a - 2.0 * b + c;
        let shift = if denominator.abs() > 1e-12 { (0.5 * (a - c) / denominator).clamp(-0.5, 0.5) } else { 0.0 };
        let peak_db = b - 0.25 * (a - c) * shift;
        found.push(((k as f64 + shift) * bin, 10f64.powf(peak_db / 20.0)));
    }
    found
}

// ---------------------------------------------------------------------------------------------
// Modes.

#[derive(Clone, Copy, Debug)]
struct Mode {
    hertz: f64,
    /// Its amplitude at the onset.
    amplitude: f64,
    /// Seconds to fall 60 dB.
    t60: f64,
    /// The width of the band it is heard through, in samples, kept so the patch is measured
    /// through the same.
    width: usize,
    /// Its energy as heard through that band.
    energy: f64,
    /// Where it swells after the strike, as a bar over a tube does: the seconds from the onset
    /// to its loudest.
    swell: Option<f64>,
}

/// How much louder a sound at `hertz` is to the ear than at 1 kHz, as an amplitude: the A
/// weighting (IEC 61672), so that rumble far below hearing is not taken for what is heard.
fn heard_gain(hertz: f64) -> f64 {
    let f2 = hertz * hertz;
    let ra = (12194.0f64.powi(2) * f2 * f2)
        / ((f2 + 20.6f64.powi(2)) * ((f2 + 107.7f64.powi(2)) * (f2 + 737.9f64.powi(2))).sqrt() * (f2 + 12194.0f64.powi(2)));
    ra * 1.2589
}

impl Mode {
    /// Its energy as the ear weighs it.
    fn heard(&self) -> f64 {
        self.energy * heard_gain(self.hertz).powi(2)
    }

    /// How much it is heard: its energy, which is its strength by how long it lasts within the
    /// recording, as measured.
    fn weight(&self, _seconds: f64) -> f64 {
        self.energy
    }
}

/// How far a hop of the envelopes is, in seconds.
const HOP_SECONDS: f64 = 0.002;

/// The envelope of what is about `hertz` in `x`: the sound turned down by that frequency and
/// averaged three times over `width` samples, which has zeros at every multiple of rate /
/// width hertz away, its nearest neighbour among them; twice its magnitude, every hop.
fn envelope_at(x: &[f64], rate: f64, hertz: f64, width: usize) -> Vec<f64> {
    envelope_and_phase(x, rate, hertz, width).0
}

/// As [`envelope_at`], with the phase of what is about `hertz` every hop besides, in cycles,
/// unwrapped: as a sine's, sin(tau (hertz t + phase)), so a phase that climbs is a partial
/// above `hertz` and one that wavers is its vibrato.
fn envelope_and_phase(x: &[f64], rate: f64, hertz: f64, width: usize) -> (Vec<f64>, Vec<f64>) {
    let n = x.len();
    let width = width.max(2).min(n.max(2));
    let step = -TAU * hertz / rate;
    let (sr, si) = (step.cos(), step.sin());
    let (mut cr, mut ci) = (1.0f64, 0.0f64);
    let mut re = vec![0.0; n];
    let mut im = vec![0.0; n];
    for k in 0..n {
        re[k] = x[k] * cr;
        im[k] = x[k] * ci;
        let next = cr * sr - ci * si;
        ci = cr * si + ci * sr;
        cr = next;
        if k % 1024 == 1023 {
            let size = (cr * cr + ci * ci).sqrt();
            cr /= size;
            ci /= size;
        }
    }
    for _ in 0..3 {
        boxed(&mut re, width);
        boxed(&mut im, width);
    }
    let hop = ((HOP_SECONDS * rate) as usize).max(1);
    let levels = (0..n).step_by(hop).map(|k| 2.0 * (re[k] * re[k] + im[k] * im[k]).sqrt()).collect();
    let mut phases: Vec<f64> = Vec::with_capacity(n / hop + 1);
    for k in (0..n).step_by(hop) {
        // The turning reference ran e^(-i tau hertz k / rate) from the first sample.
        let mut phase = im[k].atan2(re[k]) / TAU + 0.25;
        if let Some(&before) = phases.last() {
            phase += (before - phase + 0.5f64).floor();
        }
        phases.push(phase);
    }
    (levels, phases)
}

/// A centred average over `width` samples, in place, zero beyond the ends.
fn boxed(v: &mut [f64], width: usize) {
    let n = v.len();
    let mut sums = vec![0.0; n + 1];
    for k in 0..n {
        sums[k + 1] = sums[k] + v[k];
    }
    let half = width / 2;
    for k in 0..n {
        let a = k.saturating_sub(half);
        let b = (k + width - half).min(n);
        v[k] = (sums[b] - sums[a]) / width as f64;
    }
}

/// A mode's amplitude at the onset and its seconds to fall 60 dB, from its envelope: the line
/// that best fits its log, from where the averaging has settled after the onset, and its
/// loudest soon after, to where it falls to its floor or 60 dB down.
fn decay_of(envelope: &[f64], width: usize, rate: f64) -> Option<(f64, f64, f64)> {
    let hop = HOP_SECONDS;
    let settled = ((1.5 * width as f64 / rate) / hop).ceil() as usize + 1;
    if envelope.len() < settled + 3 {
        return None;
    }
    let soon = settled + ((0.05 / hop) as usize).max(1);
    let (start, &top) = envelope[settled..soon.min(envelope.len())]
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(i, v)| (i + settled, v))?;
    if top <= 0.0 {
        return None;
    }
    let tail = &envelope[envelope.len() - envelope.len() / 10..];
    let mut sorted = tail.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mut floor = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0).max(top * 1e-4);
    // Held to the end, as a bow or a breath holds it, its end is no floor: it never got there.
    let most = envelope[settled..].iter().copied().fold(0.0, f64::max);
    if floor > 0.3 * most {
        floor = most * 1e-4;
    }
    // What never stands 10 dB over its own floor is the noise, not a mode.
    if top.max(most) < 3.0 * floor {
        return None;
    }
    // Its energy above its floor, from where the averaging has settled: what is heard of it,
    // which neither the click of a strike nor a slow swell throws off as a line through its
    // log does.
    let energy: f64 = envelope[settled..].iter().map(|e| (e * e - floor * floor).max(0.0)).sum::<f64>() * hop;
    let mut end = start;
    while end + 1 < envelope.len() && envelope[end + 1] > 2.5 * floor && envelope[end + 1] > top * 1e-3 {
        end += 1;
    }
    // A mode still ringing at the end of the recording is fitted to the end, less the
    // averaging's own tail.
    let end = end.min(envelope.len().saturating_sub(settled)).max(start);
    let points: Vec<(f64, f64)> =
        (start..=end).map(|j| (j as f64 * hop, envelope[j].max(top * 1e-6).ln())).collect();
    if points.len() < 4 {
        // Too short to fit: the fall from its loudest to the next point, or a tenth of a second.
        let t60 = if end > start {
            LN_1000 * (end - start) as f64 * hop / (top / envelope[end].max(1e-12)).ln().max(1e-3)
        } else {
            0.1
        };
        return Some((top, t60.clamp(0.005, 300.0), energy));
    }
    let n = points.len() as f64;
    let (st, sv) = points.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
    let (mt, mv) = (st / n, sv / n);
    let (mut stt, mut stv) = (0.0, 0.0);
    for p in &points {
        stt += (p.0 - mt) * (p.0 - mt);
        stv += (p.0 - mt) * (p.1 - mv);
    }
    let slope = if stt > 0.0 { stv / stt } else { 0.0 };
    let intercept = mv - slope * mt;
    let t60 = if slope < -1e-6 { LN_1000 / -slope } else { 300.0 };
    // Drawn back to the onset no louder than 12 dB over the loudest it was heard: a line through
    // a few points of a fast fall can reach anywhere.
    Some((intercept.exp().min(4.0 * top), t60.clamp(0.005, 300.0), energy))
}

/// The width of band each frequency is heard through: its nearest neighbour's distance made
/// a zero of the average, between 2 ms and 250 ms.
fn widths(hertz: &[f64], rate: f64) -> Vec<usize> {
    hertz
        .iter()
        .enumerate()
        .map(|(i, &f)| {
            let nearest = hertz
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != i)
                .map(|(_, &g)| (g - f).abs())
                .fold(f64::INFINITY, f64::min);
            let seconds = if nearest.is_finite() && nearest > 0.0 { 1.0 / nearest } else { 0.25 };
            (seconds.clamp(0.002, 0.25) * rate) as usize
        })
        .collect()
}

/// Each frequency's amplitude at the onset and its decay, measured through its width.
fn measure(x: &[f64], rate: f64, hertz: &[f64], widths: &[usize]) -> Vec<Option<(f64, f64, f64)>> {
    let jobs: Vec<(f64, usize)> = hertz.iter().copied().zip(widths.iter().copied()).collect();
    crate::fit::in_parallel(jobs.len(), |i| {
        let (f, w) = jobs[i];
        decay_of(&envelope_at(x, rate, f, w), w, rate)
    })
}

/// The modes of a recording that rings down: up to `most` of them, the most heard.
fn find_modes(x: &[f64], rate: f64, most: usize, harmonics: Option<(f64, f64)>, kept: &[Mode]) -> Vec<Mode> {
    let top = (0.45 * rate).min(20_000.0);
    // A long look from just after the onset, for the modes close together and long, and a short
    // one, for those soon gone.
    let skip = (0.003 * rate) as usize;
    let long = ((2.0 * rate) as usize).min(x.len().saturating_sub(skip));
    let short = ((0.06 * rate) as usize).min(x.len().saturating_sub(skip));
    let (lm, lb) = spectrum(x, skip, long, rate);
    let mut found = peaks(&lm, lb, top);
    let (sm, sb) = spectrum(x, skip, short, rate);
    let resolution = 2.0 * rate / short as f64;
    for (f, m) in peaks(&sm, sb, top) {
        if found.iter().all(|&(g, _)| (g - f).abs() > resolution) {
            found.push((f, m));
        }
    }
    if let Some((f0, b)) = harmonics {
        // A harmonic sound: one mode to each harmonic, at the loudest of the long spectrum near
        // where its stretched harmonic should be, and beside them the modes of a body that
        // fall between, loud enough to be heard.
        let mut guided = Vec::new();
        let mut n = 1.0f64;
        while guided.len() < 3 * most {
            let expected = n * f0 * (1.0 + b * n * n).sqrt();
            if expected >= top {
                break;
            }
            let reach = (0.03 * expected).min(0.25 * f0);
            let (lo, hi) = (((expected - reach) / lb) as usize, (((expected + reach) / lb) as usize).min(lm.len() - 2));
            if lo > 1 && hi > lo {
                let k = (lo..=hi).max_by(|&i, &j| lm[i].total_cmp(&lm[j])).unwrap_or(lo);
                let (a, c, d) = (lm[k - 1].max(1e-12).ln(), lm[k].max(1e-12).ln(), lm[k + 1].max(1e-12).ln());
                let denominator = a - 2.0 * c + d;
                let shift = if denominator.abs() > 1e-12 { (0.5 * (a - d) / denominator).clamp(-0.5, 0.5) } else { 0.0 };
                guided.push(((k as f64 + shift) * lb, lm[k]));
            }
            n += 1.0;
        }
        for m in kept {
            let n = (m.hertz / f0).round().max(1.0);
            let expected = n * f0 * (1.0 + b * n * n).sqrt();
            if (m.hertz - expected).abs() > 0.25 * f0 && m.hertz >= 30.0 {
                guided.push((m.hertz, m.amplitude));
            }
        }
        found = guided;
    }
    // The loudest to the ear first, then by frequency.
    found.sort_by(|a, b| (b.1 * heard_gain(b.0)).total_cmp(&(a.1 * heard_gain(a.0))));
    found.truncate(3 * most);
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let hertz: Vec<f64> = found.iter().map(|p| p.0).collect();
    // Measured first through bands no longer than 20 ms, then again through bands no longer
    // than a third of each one's decay, so that a mode soon gone is heard before it goes.
    let neighbours = widths(&hertz, rate);
    let first: Vec<usize> = neighbours.iter().map(|&w| w.min((0.02 * rate) as usize)).collect();
    let rough = measure(x, rate, &hertz, &first);
    // Peaks closer than the width a mode's decay gives it are one mode, its peak ragged with
    // noise: the stronger is kept. Two modes beating, as a bell's pairs do, ring long and are
    // narrow, and stay two.
    let mut keep = vec![true; hertz.len()];
    for i in 0..hertz.len() {
        for j in i + 1..hertz.len() {
            if !keep[i] || !keep[j] {
                continue;
            }
            let (Some(a), Some(b)) = (rough[i], rough[j]) else { continue };
            // No wider than 4 Hz: a decay read through a band of 20 ms is rough, and two
            // harmonics of a low string are not one mode.
            let width = (LN_1000 / (PI * a.1.min(b.1))).min(4.0);
            if (hertz[j] - hertz[i]).abs() < width {
                if a.2 >= b.2 { keep[j] = false } else { keep[i] = false }
            }
        }
    }
    let hertz: Vec<f64> = hertz.iter().zip(&keep).filter(|p| *p.1).map(|p| *p.0).collect();
    let rough: Vec<_> = rough.iter().zip(&keep).filter(|p| *p.1).map(|p| *p.0).collect();
    let neighbours = widths(&hertz, rate);
    let widths: Vec<usize> = neighbours
        .iter()
        .zip(&rough)
        .map(|(&w, m)| {
            let t60 = m.map_or(0.25, |m| m.1);
            w.min(((t60 / 3.0) * rate) as usize).max((0.002 * rate) as usize)
        })
        .collect();
    let measured = measure(x, rate, &hertz, &widths);
    let mut modes: Vec<Mode> = hertz
        .iter()
        .zip(&widths)
        .zip(measured)
        .filter_map(|((&hertz, &width), m)| {
            m.map(|(amplitude, t60, energy)| Mode { hertz, amplitude, t60, width, energy, swell: None })
        })
        .collect();
    if std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some() {
        for (i, f) in hertz.iter().enumerate() {
            let m = modes.iter().find(|m| m.hertz == *f);
            eprintln!("candidate {f:9.2} Hz width {} -> {:?}", widths[i], m.map(|m| (20.0 * m.amplitude.log10(), m.t60, 10.0 * m.energy.log10())));
        }
    }
    let loudest = modes.iter().map(|m| m.energy).fold(0.0, f64::max);
    modes.retain(|m| m.energy > loudest * 1e-7);
    modes.sort_by(|a, b| b.heard().total_cmp(&a.heard()));
    modes.truncate(most);
    modes.sort_by(|a, b| a.hertz.total_cmp(&b.hertz));
    modes
}

/// Where a mode swells after the strike, as a bar's does over the tube under it: its envelope in
/// 12 ms frames over the first 0.4 seconds, the seconds from where it begins, within 20 dB of
/// its loudest, to its loudest, where that is 20 ms or more and a rise of 3 dB or more.
fn swell_of(x: &[f64], rate: f64, hertz: f64) -> Option<f64> {
    let length = ((0.012 * rate) as usize).max(16);
    let hop = ((0.0025 * rate) as usize).max(1);
    let window: Vec<f64> = (0..length).map(|n| 0.5 - 0.5 * (TAU * n as f64 / length as f64).cos()).collect();
    let step = TAU * hertz / rate;
    let (cos, sin): (Vec<f64>, Vec<f64>) = (0..length).map(|n| ((step * n as f64).cos(), (step * n as f64).sin())).unzip();
    let mut envelope = Vec::new();
    let mut at = 0;
    while at + length <= x.len() && (at as f64) < 0.4 * rate {
        let (mut re, mut im) = (0.0, 0.0);
        for n in 0..length {
            let v = x[at + n] * window[n];
            re += v * cos[n];
            im -= v * sin[n];
        }
        envelope.push((re * re + im * im).sqrt());
        at += hop;
    }
    let (peak_at, &peak) = envelope.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    let start = envelope.iter().position(|&e| e > 0.1 * peak)?;
    let early = envelope[(start + 2).min(peak_at)];
    let seconds = (peak_at - start) as f64 * hop as f64 / rate;
    (seconds > 0.02 && peak > early * 10f64.powf(3.0 / 20.0)).then_some(seconds)
}

/// The decay of the faster of two modes in a row that, together, swell to their loudest in
/// `peak` seconds and then fall as the slower, which falls 60 dB in `t60`: their envelope is
/// the difference of their two falls, loudest at ln(a / b) / (a - b).
fn faster_decay(t60: f64, peak: f64) -> f64 {
    let slow = LN_1000 / t60;
    if peak >= 0.999 / slow {
        return t60 / 1.01;
    }
    let at = |fast: f64| (fast / slow).ln() / (fast - slow);
    let (mut lo, mut hi) = (slow * 1.0001, slow * 1e4);
    for _ in 0..100 {
        let mid = (lo * hi).sqrt();
        if at(mid) > peak { lo = mid } else { hi = mid }
    }
    LN_1000 / (lo * hi).sqrt()
}

// ---------------------------------------------------------------------------------------------
// Pitch.

/// The fundamental the modes are harmonics of, with a stiff string's stretch, where most of
/// what is heard is: its hertz, the stretch B (each harmonic n at n f sqrt(1 + B n^2)), and the
/// share of the modes' weight that fits.
fn harmonic(modes: &[Mode], seconds: f64) -> Option<(f64, f64, f64)> {
    let weights: Vec<f64> = modes.iter().map(|m| m.weight(seconds).sqrt()).collect();
    let total: f64 = weights.iter().sum();
    if total <= 0.0 || modes.len() < 2 {
        return None;
    }
    let mut order: Vec<usize> = (0..modes.len()).collect();
    order.sort_by(|&a, &b| weights[b].total_cmp(&weights[a]));
    let fits = |f0: f64, b: f64, tolerance: f64| -> (f64, Vec<(f64, f64)>) {
        let mut score = 0.0;
        let mut matched = Vec::new();
        for (m, &w) in modes.iter().zip(&weights) {
            let guess = m.hertz / f0;
            let n = guess.round().max(1.0);
            // The stretched harmonic nearest.
            let n = [n - 1.0, n, n + 1.0]
                .into_iter()
                .filter(|&k| k >= 1.0)
                .min_by(|&p, &q| {
                    let at = |k: f64| (m.hertz / (k * f0 * (1.0 + b * k * k).sqrt()) - 1.0).abs();
                    at(p).total_cmp(&at(q))
                })
                .unwrap_or(1.0);
            let expected = n * f0 * (1.0 + b * n * n).sqrt();
            // Within a share of itself, and of the fundamental, so that a high harmonic of a
            // low fundamental, among which anything would land, is not taken for a fit.
            if (m.hertz - expected).abs() < (tolerance * expected).min(4.0 * tolerance * f0) {
                score += w;
                matched.push((n, m.hertz));
            }
        }
        (score / total, matched)
    };
    let mut best: Option<(f64, f64, f64)> = None;
    let mut candidates = Vec::new();
    for &i in order.iter().take(10) {
        for n in 1..=8 {
            let f0 = modes[i].hertz / n as f64;
            if (25.0..=4200.0).contains(&f0) {
                candidates.push(f0);
            }
        }
    }
    let mut scored = Vec::new();
    for f0 in candidates {
        let (_, matched) = fits(f0, 0.0, 0.03);
        if matched.len() < 2 {
            continue;
        }
        // The stretch and the fundamental by least squares: f^2 / n^2 = f0^2 + f0^2 B n^2.
        let (mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0);
        for &(n, f) in &matched {
            let (u, v) = (n * n, f * f / (n * n));
            sx += u;
            sy += v;
            sxx += u * u;
            sxy += u * v;
        }
        let k = matched.len() as f64;
        let d = k * sxx - sx * sx;
        let (f0, b) = if d.abs() > 1e-9 && matched.len() >= 3 {
            let slope = (k * sxy - sx * sy) / d;
            let intercept = (sy - slope * sx) / k;
            if intercept > 0.0 {
                let f0 = intercept.sqrt();
                (f0, (slope / intercept).clamp(0.0, 0.01))
            } else {
                (f0, 0.0)
            }
        } else {
            (f0, 0.0)
        };
        let (score, matched) = fits(f0, b, 0.015);
        // The harmonics there are, among those up to the highest that is: a string or a pipe
        // has most of them, and a bar tuned 1:4:10 is not a harmonic series of a third of
        // its pitch.
        let mut numbers: Vec<i64> = matched.iter().map(|&(n, _)| n as i64).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let highest = numbers.last().copied().unwrap_or(1).max(1);
        let density = numbers.len() as f64 / highest as f64;
        // One mode with dust about it is no series, as a sine through a lossy codec has: the
        // rest must carry a hundredth of its energy, 20 dB under it.
        let carried: Vec<f64> = matched
            .iter()
            .filter_map(|&(_, f)| modes.iter().position(|m| m.hertz == f).map(|i| weights[i] * weights[i]))
            .collect();
        let strongest = carried.iter().copied().fold(0.0, f64::max);
        let rest = carried.iter().sum::<f64>() - strongest;
        if std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some() && numbers.len() >= 3 {
            eprintln!("series {f0:.2} Hz: numbers {numbers:?} rest {:.2e} of the strongest, score {score:.3}", rest / strongest.max(1e-300));
        }
        if numbers.len() >= 3 && (density >= 0.35 || highest <= 5) && rest >= 1e-2 * strongest {
            scored.push((f0, b, score));
        }
    }
    let top = scored.iter().map(|s| s.2).fold(0.0, f64::max);
    // Of those nearly as good as the best, the highest, so that no octave below is taken.
    for s in scored {
        if s.2 >= 0.95 * top && best.is_none_or(|b| s.0 > b.0) {
            best = Some(s);
        }
    }
    best
}

// ---------------------------------------------------------------------------------------------
// Loss.

/// A resonator's modes and the two decays that fit them.
#[derive(Clone, Debug)]
struct Group {
    modes: Vec<usize>,
    decay: f64,
    top: f64,
    /// Whether it sounds through the air column, as a bar's swelling modes do through its tube.
    swells: bool,
}

/// The seconds to fall 60 dB at `hertz` of a resonator whose lowest mode is at `lowest`.
fn t60_at(decay: f64, top: f64, lowest: f64, top_hertz: f64, hertz: f64) -> f64 {
    let span = top_hertz * top_hertz - lowest * lowest;
    let slope = if span > 0.0 { (1.0 / top - 1.0 / decay) / span } else { 0.0 };
    1.0 / (1.0 / decay + slope * (hertz * hertz - lowest * lowest).max(0.0))
}

/// The decay and top decay that best fit these modes, each by its weight and by its share of
/// its own fall, so that a mode lasting ten seconds is as well fitted as one lasting a tenth.
fn fit_loss(modes: &[Mode], members: &[usize], weights: &[f64], lowest: f64, top_hertz: f64) -> (f64, f64) {
    let span = top_hertz * top_hertz - lowest * lowest;
    let (mut a11, mut a12, mut a22, mut b1, mut b2) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut mean_rate, mut mean_weight) = (0.0, 0.0);
    for &k in members {
        let m = &modes[k];
        let rate = 1.0 / m.t60;
        let u = if span > 0.0 { (m.hertz * m.hertz - lowest * lowest).max(0.0) / span } else { 0.0 };
        let w = weights[k] / (rate * rate);
        let (p, q) = (1.0 - u, u);
        a11 += w * p * p;
        a12 += w * p * q;
        a22 += w * q * q;
        b1 += w * p * rate;
        b2 += w * q * rate;
        mean_rate += weights[k] * rate.ln();
        mean_weight += weights[k];
    }
    let flat = (mean_rate / mean_weight.max(1e-30)).exp();
    let d = a11 * a22 - a12 * a12;
    let (a, c) = if d.abs() > 1e-18 * (a11 * a22).abs().max(1e-300) {
        ((b1 * a22 - b2 * a12) / d, (a11 * b2 - a12 * b1) / d)
    } else {
        (flat, flat)
    };
    let (a, c) = if a > 0.0 && c >= a { (a, c) } else { (flat, flat) };
    let decay = (1.0 / a).clamp(0.002, 1000.0);
    let top = (1.0 / c).clamp(0.001, decay);
    (decay, top)
}

/// The modes parted among as few resonators as fit their decays within 15 percent, at most
/// [`MOST_GROUPS`], each with the loss that fits it.
fn groups(modes: &[Mode], members: &[usize], most: usize, lowest: f64, top_hertz: f64, seconds: f64) -> Vec<Group> {
    let weights: Vec<f64> = modes.iter().map(|m| m.weight(seconds).sqrt()).collect();
    let all: Vec<usize> = members.to_vec();
    if all.is_empty() {
        return Vec::new();
    }
    let error = |groups: &[Group]| -> f64 {
        let (mut sum, mut total) = (0.0, 0.0);
        for g in groups {
            for &k in &g.modes {
                let m = &modes[k];
                let e = (m.t60 / t60_at(g.decay, g.top, lowest, top_hertz, m.hertz)).ln();
                sum += weights[k] * e * e;
                total += weights[k];
            }
        }
        (sum / total.max(1e-30)).sqrt()
    };
    let (decay, top) = fit_loss(modes, &all, &weights, lowest, top_hertz);
    let mut best = vec![Group { modes: all.clone(), decay, top, swells: false }];
    if error(&best) < 1.15f64.ln() || all.len() < 4 {
        return best;
    }
    for count in 2..=most.min(all.len()) {
        // Started from the single loss's errors, cut at their quantiles; then each mode to the
        // loss nearest it and each loss refitted, a few times over.
        let one = &best[0];
        let mut residual: Vec<(f64, usize)> = all
            .iter()
            .map(|&k| ((modes[k].t60 / t60_at(one.decay, one.top, lowest, top_hertz, modes[k].hertz)).ln(), k))
            .collect();
        residual.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); count];
        for (i, &(_, k)) in residual.iter().enumerate() {
            members[i * count / residual.len()].push(k);
        }
        let mut tried: Vec<Group> = Vec::new();
        for _ in 0..12 {
            tried = members
                .iter()
                .filter(|m| !m.is_empty())
                .map(|m| {
                    let (decay, top) = fit_loss(modes, m, &weights, lowest, top_hertz);
                    Group { modes: m.clone(), decay, top, swells: false }
                })
                .collect();
            let mut next: Vec<Vec<usize>> = vec![Vec::new(); tried.len()];
            for &k in &all {
                let m = &modes[k];
                let nearest = (0..tried.len())
                    .min_by(|&a, &b| {
                        let e = |g: &Group| (m.t60 / t60_at(g.decay, g.top, lowest, top_hertz, m.hertz)).ln().abs();
                        e(&tried[a]).total_cmp(&e(&tried[b]))
                    })
                    .unwrap_or(0);
                next[nearest].push(k);
            }
            if next == members {
                break;
            }
            members = next;
        }
        let e = error(&tried);
        if e < error(&best) {
            best = tried;
        }
        if e < 1.15f64.ln() {
            break;
        }
    }
    best.retain(|g| !g.modes.is_empty());
    best
}

// ---------------------------------------------------------------------------------------------
// The patch.

/// Everything the patch is made of, in numbers.
#[derive(Clone, Debug)]
struct Model {
    /// The player's settings for how it is made.
    tune: Tune,
    /// Where the sound is harmonic, how far its partials are stretched, as a stiff string's B.
    stretch: Option<f64>,
    name: String,
    /// The key the patch plays the recording at, and how far the resonators are tuned from it
    /// in semitones.
    key: u8,
    pitch: f32,
    lowest: f64,
    hertz: Vec<f64>,
    levels: Vec<f64>,
    groups: Vec<Group>,
    hardness: f64,
    mallet_noise: f64,
    /// The air column the swelling modes sound through: its modes, by their places among all,
    /// and its two decays.
    air: Option<Group>,
    /// The burst of noise at the start: its level in dB, centre, Q, and decay, where there is
    /// one.
    burst: Option<Burst>,
    /// The voice sum's level in dB.
    gain_db: f64,
    description: String,
    /// What sustains, where it does: the exciter and the body.
    sustain: Option<Sustain>,
    /// The gains in dB of the tone's bands, at [`TONE_HERTZ`], where it has them.
    tone: Vec<f64>,
    /// The synthesizer playing it, in place of the physical models, where one was asked for.
    synth: Option<Synth>,
    /// How long the key is held to play the recording, in seconds; 0 for as long as it lasts.
    hold: f64,
    /// The recording's spectrum through time, where a synthesizer or a physical model sounds
    /// through it: what it lacks or has too much of, band by band and moment by moment.
    body: Option<Body>,
    /// Where it plays too loud at other keys: dB at MIDI keys, a line between them, the ends
    /// held beyond.
    key_level: Vec<(u8, f64)>,
    /// Whether it plays through once, however long its key is held: a part of a layered patch,
    /// which has all of the recording in its tables.
    once: bool,
    /// The parts it is layered from, in place of anything of its own.
    layers: Option<Box<Layers>>,
    /// The notes it plays, each on a key and all in a sequence, in place of anything of its own.
    sequence: Option<Box<notes::Notes>>,
}

/// A recording played in parts, each by what plays it nearest: an oscillator to each tone that
/// moves, and another engine for what they leave.
#[derive(Clone, Debug)]
struct Layers {
    glides: Vec<GlideTable>,
    glides_db: f64,
    /// What plays the rest.
    engine: Engine,
    rest: Model,
    rest_db: f64,
    /// Seconds the recording lasts, which is how long the tables take.
    seconds: f64,
}

#[derive(Clone, Debug)]
struct GlideTable {
    table: Arc<Wavetable>,
    root: f64,
}

/// The key of a sequence's first note, C4; those under it play all of them, C3 as they came.
const PADS: u8 = 60;
const ALL_NOTES: u8 = 48;
/// A beat of the host's, in seconds, at the 120 a minute a sequence keeps the recording's time at.
const BEAT: f64 = 0.5;

/// The step a recording's notes fall on, in seconds: the longest their beginnings are all within
/// an eighth of a step of whole numbers of, from 60 milliseconds up. None where they keep none.
fn sequence_step(notes: &[notes::Note]) -> Option<f64> {
    let starts: Vec<f64> = notes.iter().skip(1).map(|n| n.start - notes[0].start).collect();
    let shortest = notes.windows(2).map(|w| w[1].start - w[0].start).fold(f64::INFINITY, f64::min);
    if starts.is_empty() {
        return None;
    }
    (0..)
        .map(|i| 1.15 * shortest * 0.995f64.powi(i))
        .take_while(|step| *step > 0.06f64.max(0.3 * shortest))
        .find(|step| starts.iter().all(|s| (s / step - (s / step).round()).abs() < 0.12))
}

/// One of a sequence's notes by itself: the key that plays it, its pitch as heard, and its sound at
/// the recording's rate.
#[derive(Clone, Debug)]
pub struct NoteAlone {
    pub key: u8,
    pub pitch: Option<u8>,
    pub hertz: Option<f64>,
    pub sound: Vec<f32>,
}

/// The key nearest a pitch.
fn key_near(hertz: f64) -> u8 {
    (69.0 + 12.0 * (hertz / 440.0).log2()).round().clamp(0.0, 127.0) as u8
}

/// The most oscillators that follow what moves.
const MOST_GLIDES: usize = 8;
const GLIDE_NAMES: [&str; MOST_GLIDES] =
    ["glide 1", "glide 2", "glide 3", "glide 4", "glide 5", "glide 6", "glide 7", "glide 8"];
/// What the rest's modules are named after.
const REST: &str = "rest";

/// A filter table the whole voice sounds through, moving through its frames by itself.
#[derive(Clone, Debug)]
struct Body {
    table: Arc<Wavetable>,
    /// Seconds from its first frame to its last.
    scan: f64,
    /// Where its 24th harmonic sits, in hertz: its harmonics a 24th of that apart.
    cutoff: f64,
    /// How much of it: its resonance, 1 as measured.
    amount: f64,
}

/// The centres of the tone's bands, an octave apart.
const TONE_HERTZ: [f64; 9] = [63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 11300.0];

#[derive(Clone, Copy, Debug)]
struct Burst {
    db: f64,
    hertz: f64,
    q: f64,
    decay: f64,
}

#[derive(Clone, Debug)]
struct Sustain {
    kind: Kind,
    /// The bow's speed and force, or the breath's pressure and the tube's bell.
    first: f64,
    second: f64,
    /// The string's or tube's decays.
    decay: f64,
    top: f64,
    /// The body's modes: hertz, level, and seconds to fall 60 dB.
    body: Vec<(f64, f64, f64)>,
    /// How hard the breath is shaped by the reed or the jet.
    reed: bool,
    vibrato_hertz: f64,
    vibrato_cents: f64,
    attack: f64,
    /// Seconds to fall 60 dB once let go.
    release: f64,
    /// How loud the body rings beside the sound passing through it, in dB.
    body_db: f64,
}

/// A table of numbers as a formula of the mode's number: each value where n is its place.
fn table_formula(values: &[f64]) -> String {
    if values.is_empty() {
        return "1".into();
    }
    let terms: Vec<String> = values
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let v = if v.abs() < 1e-9 { 0.0 } else { v };
            format!("{}*(n=={})", number(v), i + 1)
        })
        .collect();
    terms.join(" + ")
}

/// A number with six significant digits and no more.
fn number(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let digits = (5 - v.abs().log10().floor() as i32).clamp(0, 9) as usize;
    let text = format!("{v:.digits$}");
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text };
    if text == "-0" { "0".into() } else { text }
}

fn module(kind: &str, name: &str, voicing: &str, settings: Value, rests: Value) -> Value {
    json!({ "kind": kind, "name": name, "voicing": voicing, "settings": settings, "rests": rests })
}

fn wire(from: (&str, &str), to: (&str, &str), combines: &str) -> Value {
    json!({ "from": [from.0, from.1], "to": [to.0, to.1], "delayed": false, "combines": combines })
}

/// A modulation from a module's output to another's input, from `minimum` to `maximum` in the
/// input's units, by a modulation module of its own.
fn modulate(
    modules: &mut Vec<Value>,
    wires: &mut Vec<Value>,
    name: &str,
    from: (&str, &str),
    to: (&str, &str),
    range: (f64, f64),
    combines: &str,
) {
    modules.push(module(
        "modulation",
        name,
        "follow",
        json!({ "highest": 1.0, "lowest": 0.0 }),
        json!({ "minimum": range.0, "maximum": range.1 }),
    ));
    wires.push(wire(from, (name, "signal"), "adds"));
    wires.push(wire((name, "modulation"), to, combines));
}

/// Which parts of the model are heard, for measuring them apart.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Heard {
    All,
    Modes,
    Burst,
    /// All of it, with its macros, as it is saved: the macros rest where they change nothing,
    /// and cost as much as any module, so a fit's patches go without them.
    Saved,
}

impl Model {
    fn json(&self, heard: Heard) -> Value {
        let mut modules = vec![
            module("output", "master", "global", json!({}), json!({})),
            module("note", "note", "per_voice", json!({}), json!({})),
            module("summed voices", "voice sum", "per_voice", json!({}), json!({ "dB": self.gain_db })),
        ];
        let mut wires = Vec::new();
        if let Some(s) = self.synth.as_ref().filter(|_| self.tune.room) {
            // A synthesizer's shot is heard in its room, as a found one is.
            modules.push(module(
                "reverb",
                "room",
                "global",
                json!({ "size": 1.0 }),
                json!({
                    "decay": s.p[at::ROOM_DECAY],
                    "top decay": 0.5 * s.p[at::ROOM_DECAY],
                    "mix": s.p[at::ROOM_MIX],
                    "pre-delay": 0.01,
                    "motion": 0.3,
                }),
            ));
            wires.push(wire(("voice sum", "audio"), ("room", "audio"), "adds"));
            wires.push(wire(("room", "audio"), ("master", "audio"), "adds"));
        } else {
            wires.push(wire(("voice sum", "audio"), ("master", "audio"), "adds"));
        }
        let mut macros = Vec::new();
        if let Some(s) = &self.sequence {
            self.sequenced(s, &mut modules, &mut wires, &mut macros);
        } else if let Some(l) = &self.layers {
            self.layered(l, &mut modules, &mut wires, &mut macros);
        } else if let Some(s) = &self.synth {
            self.synthesized(s, &mut modules, &mut wires, &mut macros);
        } else if let Some(s) = &self.sustain {
            self.sustained(s, &mut modules, &mut wires, &mut macros);
        } else if heard != Heard::Burst {
            self.struck(&mut modules, &mut wires, &mut macros);
        }
        if let (Some(b), true) = (self.burst, heard != Heard::Modes) {
            modules.push(module("noise", "breath of the strike", "per_voice", json!({ "colour": "white" }), json!({})));
            modules.push(module(
                "filter",
                "strike colour",
                "per_voice",
                json!({ "response": "band pass", "key tracking": 1.0 }),
                json!({ "cutoff": b.hertz, "Q": b.q, "minimixer output dB": b.db }),
            ));
            modules.push(module(
                "envelope",
                "strike fall",
                "per_voice",
                json!({ "mode": "one-shot", "decay shape": "exponential" }),
                json!({ "attack": 0.0, "hold": 0.0, "decay": b.decay, "sustain": 0.0, "release": b.decay }),
            ));
            wires.push(wire(("breath of the strike", "audio"), ("strike colour", "audio"), "adds"));
            wires.push(wire(("strike colour", "audio"), ("voice sum", "audio"), "adds"));
            modulate(
                &mut modules,
                &mut wires,
                "strike shape",
                ("strike fall", "level"),
                ("strike colour", "minimixer output amplitude"),
                (0.0, 1.0),
                "multiplies",
            );
            if self.sustain.is_none() {
                macros.push(("strike noise", vec![("strike colour", "minimixer output dB", -24.0, 6.0)]));
            }
        }
        if let (Some(b), Heard::All | Heard::Saved) = (&self.body, heard) {
            // Everything the voice makes sounds through it on its way to the sum.
            for w in &mut wires {
                if w["to"] == json!(["voice sum", "audio"]) {
                    w["to"] = json!(["spectrum", "audio"]);
                }
            }
            let at = self.synth.as_ref().map_or(0, |s| {
                usize::from(s.table.is_some()) + usize::from(s.noise_table.is_some()) + usize::from(s.attack_table.is_some())
            });
            // Shaped noise and the kit move their spectrum with the key, as pitch: the body goes
            // with it. Anything with partials of its own keeps its body where it is.
            let follows = matches!(&self.synth, Some(s) if matches!(s.engine, Engine::Noise | Engine::Kit));
            let (tracking, cutoff) = if follows { (1.0, b.cutoff / 2f64.powf((f64::from(self.key) - 69.0) / 12.0)) } else { (0.0, b.cutoff) };
            modules.push(module(
                "filter table",
                "spectrum",
                "per_voice",
                json!({ "table": { "name": "spectrum", "table": at }, "phase mode": "minimum", "key tracking": tracking }),
                json!({ "position": 0.0, "cutoff": cutoff, "cutoff harmonic": 24.0, "resonance": b.amount, "mix": 1.0, "scan": b.scan }),
            ));
            wires.push(wire(("spectrum", "audio"), ("voice sum", "audio"), "adds"));
            macros.push(("tone match", vec![("spectrum", "resonance", 0.0, 2.0 * b.amount.max(0.5))]));
        }
        if self.key_level.len() >= 2 && matches!(heard, Heard::All | Heard::Saved) {
            // The note's key, 0 to 1 from MIDI key 0 to 127, into a line in dB through the keys.
            let place = |k: u8| f64::from(k) / 127.0;
            let (first, last) = (self.key_level[0], self.key_level[self.key_level.len() - 1]);
            let mut formula = format!("{:.3}", first.1);
            for w in self.key_level.windows(2) {
                let (a, b) = (w[0], w[1]);
                if (b.1 - a.1).abs() > 1e-3 {
                    formula.push_str(&format!(
                        " + {:.3} * clamp((x - {:.5}) / {:.5}, 0, 1)",
                        b.1 - a.1,
                        place(a.0),
                        place(b.0) - place(a.0)
                    ));
                }
            }
            let formula = format!("db({formula})");
            let lowest = self.key_level.iter().map(|k| k.1).fold(f64::INFINITY, f64::min);
            let highest = self.key_level.iter().map(|k| k.1).fold(f64::NEG_INFINITY, f64::max);
            let _ = (first, last);
            modules.push(module("function", "key level", "per_voice", json!({ "formula": formula, "range": "0 to 1" }), json!({})));
            // The key declares -69 to 58, and the function the gains its formula reaches: each
            // passed through as it is.
            modules.push(module("modulation", "key place", "follow", json!({ "lowest": -69.0, "highest": 58.0 }), json!({ "minimum": 0.0, "maximum": 1.0 })));
            wires.push(wire(("note", "key"), ("key place", "signal"), "adds"));
            wires.push(wire(("key place", "modulation"), ("key level", "x"), "adds"));
            let (lo, hi) = (10f64.powf(lowest / 20.0), 10f64.powf(highest / 20.0));
            modules.push(module("modulation", "key level shape", "follow", json!({ "lowest": lo, "highest": hi }), json!({ "minimum": lo, "maximum": hi })));
            wires.push(wire(("key level", "out"), ("key level shape", "signal"), "adds"));
            wires.push(wire(("key level shape", "modulation"), ("voice sum", "amplitude"), "multiplies"));
        }
        let mut numbers = Vec::new();
        if heard != Heard::Saved {
            macros.clear();
        }
        for (i, (name, targets)) in macros.iter().enumerate() {
            let number = i + 1;
            modules.push(module(
                "macro",
                name,
                "global",
                json!({ "macro": number, "range": "0 to 1" }),
                json!({}),
            ));
            for (t, &(module_name, input, low, high)) in targets.iter().enumerate() {
                modulate(
                    &mut modules,
                    &mut wires,
                    &format!("{name} {}", t + 1),
                    (name, "value"),
                    (module_name, input),
                    (low, high),
                    "adds",
                );
            }
            numbers.push(json!({ "number": number, "value": 0.0 }));
        }
        let tables = {
            let placeholder = || calmsynth_patchfile::saved_table(&Wavetable::from_harmonics(1, |_, h| if h == 1 { 1.0 } else { 0.0 }));
            let count = self.synth.as_ref().map_or(0, |s| {
                usize::from(s.table.is_some()) + usize::from(s.noise_table.is_some()) + usize::from(s.attack_table.is_some())
            }) + usize::from(self.body.is_some()) + usize::from(self.layers.is_some()) + 2 * usize::from(self.sequence.is_some());
            json!((0..count).map(|_| placeholder()).collect::<Vec<_>>())
        };
        json!({
            "calmsynth": calmsynth_patchfile::FORMAT,
            "name": self.name,
            "author": "CalmSynth's imitate",
            "description": self.description,
            // A fit plays one note at a time: one voice, so each playing builds and clears
            // the memory of one and not sixteen.
            "voices": if heard == Heard::Saved { 16 } else { 1 },
            "modules": modules,
            "connections": wires,
            // The table is the placeholder's: `document` puts the measured one in its place, kept
            // whole and not written out and read back for every playing a fit makes.
            "tables": tables,
            "macros": numbers,
        })
    }

    #[allow(clippy::type_complexity)]
    fn struck(
        &self,
        modules: &mut Vec<Value>,
        wires: &mut Vec<Value>,
        macros: &mut Vec<(&'static str, Vec<(&'static str, &'static str, f64, f64)>)>,
    ) {
        modules.push(module(
            "mallet",
            "mallet",
            "per_voice",
            json!({ "blow": "round" }),
            json!({ "hardness": self.hardness, "noise": self.mallet_noise }),
        ));
        let mut damping = Vec::new();
        let mut ringing = Vec::new();
        for (g, group) in self.groups.iter().enumerate() {
            let name: &'static str = RESONATOR_NAMES[g];
            let ratios: Vec<f64> = group.modes.iter().map(|&k| self.hertz[k] / self.lowest).collect();
            let levels: Vec<f64> = group.modes.iter().map(|&k| self.levels[k]).collect();
            modules.push(module(
                "resonator",
                name,
                "per_voice",
                json!({
                    "kind": "formula",
                    "modes": group.modes.len(),
                    "key tracking": true,
                    "damper": false,
                    "ratio formula": table_formula(&ratios),
                    "level formula": table_formula(&levels),
                }),
                json!({ "pitch": self.pitch, "decay": group.decay, "top decay": group.top }),
            ));
            wires.push(wire(("mallet", "audio"), (name, "audio"), "adds"));
            let into = if group.swells && self.air.is_some() { "air column" } else { "voice sum" };
            wires.push(wire((name, "audio"), (into, "audio"), "adds"));
            damping.push((name, "decay", 0.0, -0.9 * group.decay));
            damping.push((name, "top decay", 0.0, -0.9 * group.top));
            ringing.push((name, "decay", 0.0, 3.0 * group.decay));
            ringing.push((name, "top decay", 0.0, 3.0 * group.top));
        }
        if let Some(air) = &self.air {
            let ratios: Vec<f64> = air.modes.iter().map(|&k| self.hertz[k] / self.lowest).collect();
            modules.push(module(
                "resonator",
                "air column",
                "per_voice",
                json!({
                    "kind": "formula",
                    "modes": air.modes.len(),
                    "key tracking": true,
                    "damper": false,
                    "ratio formula": table_formula(&ratios),
                    "level formula": "1",
                }),
                json!({ "pitch": self.pitch, "decay": air.decay, "top decay": air.top }),
            ));
            wires.push(wire(("air column", "audio"), ("voice sum", "audio"), "adds"));
        }
        macros.push(("damping", damping));
        macros.push(("ring", ringing));
        macros.push(("hardness", vec![("mallet", "hardness", 0.0, 2.0 * self.hardness)]));
    }

    /// The tone's bands after `from`, into the voice sum; the last of them, or `from` where
    /// there are none, is said.
    fn tone_chain(&self, from: &str, modules: &mut Vec<Value>, wires: &mut Vec<Value>) -> String {
        let mut last = from.to_string();
        for (i, (&hertz, &gain)) in TONE_HERTZ.iter().zip(&self.tone).enumerate() {
            let name = TONE_NAMES[i];
            let band = if i == 0 { "low shelf" } else if i + 1 == TONE_HERTZ.len() { "high shelf" } else { "bell" };
            modules.push(module(
                "EQ band",
                name,
                "per_voice",
                json!({ "band": band }),
                json!({ "frequency": hertz, "gain": gain.clamp(-36.0, 36.0), "Q": if band == "bell" { 1.4 } else { 0.7 } }),
            ));
            wires.push(wire((&last, "audio"), (name, "audio"), "adds"));
            last = name.to_string();
        }
        wires.push(wire((&last, "audio"), ("voice sum", "audio"), "adds"));
        last
    }

    #[allow(clippy::type_complexity)]
    fn sustained(
        &self,
        s: &Sustain,
        modules: &mut Vec<Value>,
        wires: &mut Vec<Value>,
        macros: &mut Vec<(&'static str, Vec<(&'static str, &'static str, f64, f64)>)>,
    ) {
        let (exciter, part) = match s.kind {
            Kind::Bowed => ("bow", "string"),
            Kind::Tone => ("mallet", "fork"),
            _ => ("breath", "tube"),
        };
        match s.kind {
            Kind::Tone => {
                // Struck once into resonators that ring as long as the key is held and are
                // damped when it is let go, as a tuning fork held and then touched; risen into
                // as the recording rises.
                modules.push(module("mallet", "mallet", "per_voice", json!({ "blow": "round" }), json!({ "hardness": 8000.0 })));
                let ratios: Vec<f64> = self.hertz.iter().map(|h| h / self.lowest).collect();
                modules.push(module(
                    "resonator",
                    "fork",
                    "per_voice",
                    json!({
                        "kind": "formula",
                        "modes": self.hertz.len().max(1),
                        "key tracking": true,
                        "damper": true,
                        "ratio formula": table_formula(&ratios),
                        "level formula": table_formula(&self.levels),
                    }),
                    json!({ "pitch": self.pitch, "decay": s.decay, "top decay": s.top, "damped decay": s.release }),
                ));
                wires.push(wire(("mallet", "audio"), ("fork", "audio"), "adds"));
                modules.push(module(
                    "envelope",
                    "rising",
                    "per_voice",
                    json!({ "mode": "gated", "release shape": "exponential" }),
                    json!({ "attack": s.attack.clamp(0.0, 2.0), "hold": 0.0, "decay": 0.0, "sustain": 1.0, "release": 30.0 }),
                ));
                modulate(modules, wires, "rising shape", ("rising", "level"), ("fork", "minimixer output amplitude"), (0.0, 1.0), "multiplies");
            }
            Kind::Bowed => {
                modules.push(module(
                    "bow",
                    "bow",
                    "per_voice",
                    json!({}),
                    json!({ "velocity": s.first, "force": s.second }),
                ));
                modules.push(module(
                    "string",
                    "string",
                    "per_voice",
                    json!({}),
                    json!({ "pitch": self.pitch, "decay": s.decay, "top decay": s.top, "damped decay": s.release }),
                ));
                wires.push(wire(("bow", "audio"), ("string", "audio"), "adds"));
                wires.push(json!({ "from": ["string", "audio"], "to": ["bow", "string"], "delayed": true, "combines": "adds" }));
            }
            _ => {
                modules.push(module(
                    "breath",
                    "breath",
                    "per_voice",
                    json!({ "kind": if s.reed { "reed" } else { "jet" } }),
                    json!({ "pressure": s.first }),
                ));
                modules.push(module(
                    "tube",
                    "tube",
                    "per_voice",
                    json!({ "mouth": if s.reed { "closed" } else { "open" } }),
                    json!({ "pitch": self.pitch, "bell": s.second, "decay": s.decay }),
                ));
                wires.push(wire(("breath", "audio"), ("tube", "audio"), "adds"));
                wires.push(json!({ "from": ["tube", "back"], "to": ["breath", "back"], "delayed": true, "combines": "adds" }));
            }
        }
        let pure = s.kind == Kind::Tone;
        let ratios: Vec<f64> = s.body.iter().map(|b| b.0 / s.body[0].0).collect();
        let levels: Vec<f64> = s.body.iter().map(|b| b.1).collect();
        let body_decay = s.body.iter().map(|b| b.2).fold(0.0, f64::max).max(0.002);
        if !pure {
        modules.push(module(
            "resonator",
            "body",
            "follow",
            json!({
                "kind": "formula",
                "modes": s.body.len().max(1),
                "key tracking": false,
                "damper": false,
                "ratio formula": table_formula(&ratios),
                "level formula": table_formula(&levels),
            }),
            json!({
                "frequency": s.body.first().map_or(500.0, |b| b.0),
                "decay": body_decay,
                "top decay": body_decay,
                "minimixer dry amplitude": 1.0,
                "minimixer wet dB": s.body_db,
            }),
        ));
        wires.push(wire((part, "audio"), ("body", "audio"), "adds"));
        }
        let last = self.tone_chain(if pure { part } else { "body" }, modules, wires);
        // Let go, it fades as the recording does.
        modules.push(module(
            "envelope",
            "let go",
            "per_voice",
            json!({ "mode": "gated", "release shape": "exponential" }),
            json!({ "attack": 0.0, "hold": 0.0, "decay": 0.0, "sustain": 1.0, "release": s.release }),
        ));
        modulate(modules, wires, "let go shape", ("let go", "level"), (&last, "minimixer output amplitude"), (0.0, 1.0), "multiplies");
        if s.vibrato_cents > 1.0 {
            modules.push(module(
                "basic waves",
                "vibrato",
                "per_voice",
                json!({ "shape": "sine", "key tracking": 0.0 }),
                json!({ "frequency": s.vibrato_hertz }),
            ));
            modulate(
                modules,
                wires,
                "vibrato depth",
                ("vibrato", "audio"),
                (part, "pitch"),
                (-s.vibrato_cents / 100.0, s.vibrato_cents / 100.0),
                "adds",
            );
        }
        let _ = (exciter, s.attack, s.release);
        if !pure {
            macros.push(("body level", vec![("body", "minimixer wet dB", -12.0, 12.0)]));
        }
    }

    /// The notes of a recording, each played by a key from C4 up, and all of them in their time by
    /// a sequencer while a key under C4 is held, from C3 as they were and from another key moved
    /// by as far. The sequencer plays the notes by their numbers, on pitches 0 and up, which no
    /// key reaches; the keys play theirs on 60 and up; so a voice knows by its pitch which note is
    /// its and who asked for it. Its stretch of the tables is played once, then goes round
    /// silence.
    #[allow(clippy::type_complexity)]
    fn sequenced(
        &self,
        s: &notes::Notes,
        modules: &mut Vec<Value>,
        wires: &mut Vec<Value>,
        macros: &mut Vec<(&'static str, Vec<(&'static str, &'static str, f64, f64)>)>,
    ) {
        /// Between the keys that play all the notes and those that play one, from A at 440 Hz.
        const SPLIT: f64 = PADS as f64 - 0.5 - 69.0;
        let keys = |modules: &mut Vec<Value>, wires: &mut Vec<Value>, name: &str, from: (&str, &str), to: (&str, &str), range: (f64, f64)| {
            modules.push(module("modulation", name, "follow", json!({ "highest": 58.0, "lowest": -69.0 }), json!({ "minimum": range.0, "maximum": range.1 })));
            wires.push(wire(from, (name, "signal"), "adds"));
            wires.push(wire((name, "modulation"), to, "adds"));
        };
        // As many voices as overlap, and room for a few keys beside them.
        let overlapping = s
            .notes
            .iter()
            .map(|n| s.notes.iter().filter(|o| o.start <= n.start && o.start + o.length > n.start).count())
            .max()
            .unwrap_or(1);
        if let Some(note) = modules.iter_mut().find(|m| m["name"] == "note") {
            note["settings"] = json!({ "spares": (overlapping + 6).clamp(8, 32) });
        }
        modules.push(module("MIDI notes", "MIDI notes", "per_input_note", json!({}), json!({})));
        let mut settings = json!({
            "loop length": self.sequence_beats(s),
            "notes": s.notes.len(),
            "timing": "from the first key",
            "root": "fixed",
            "root key": 0,
        });
        for (k, note) in s.notes.iter().enumerate() {
            let begins = |k: usize| s.notes.get(k).map(|n| n.start);
            // Written until the next begins, or as long as it sounds; it rings on past it.
            let length = begins(k + 1).map_or(note.length, |next| next - note.start).min(note.length);
            settings[format!("note {} start", k + 1)] = json!(note.start / BEAT);
            settings[format!("note {} length", k + 1)] = json!((0.9 * length / BEAT).max(1.0 / 32.0));
            settings[format!("note {} semitones", k + 1)] = json!(k);
            settings[format!("note {} velocity", k + 1)] = json!(1.0);
        }
        modules.push(module("polyphonic sequencer", "sequence", "per_input_note", settings, json!({})));
        modules.push(module("stack", "keys and sequence", "per_input_note", json!({ "sources": 2, "notes at once": 24 }), json!({})));
        modules.push(module("comparator", "one note's key", "follow", json!({}), json!({ "b": SPLIT })));
        wires.push(wire(("MIDI notes", "pitch"), ("one note's key", "a"), "adds"));
        modules.push(module("gain", "one note", "follow", json!({}), json!({})));
        wires.push(wire(("MIDI notes", "gate"), ("one note", "audio"), "adds"));
        wires.push(wire(("one note's key", "out"), ("one note", "amplitude"), "multiplies"));
        modules.push(module("comparator", "sequence's key", "global", json!({}), json!({ "a": SPLIT })));
        keys(modules, wires, "latest key", ("MIDI notes", "pitch"), ("sequence's key", "b"), (-69.0, 58.0));
        modules.push(module("gain", "all notes", "follow", json!({}), json!({})));
        wires.push(wire(("sequence", "gate"), ("all notes", "audio"), "adds"));
        wires.push(wire(("sequence's key", "out"), ("all notes", "amplitude"), "multiplies"));
        for (block, source, gate) in [(1, "MIDI notes", "one note"), (2, "sequence", "all notes")] {
            let port = |name: &str| format!("source {block} {name}");
            wires.push(wire((source, "pitch"), ("keys and sequence", &port("pitch")), "adds"));
            wires.push(wire((source, "velocity"), ("keys and sequence", &port("velocity")), "adds"));
            wires.push(wire((gate, "audio"), ("keys and sequence", &port("gate")), "adds"));
        }
        for part in ["pitch", "gate", "velocity"] {
            wires.push(wire(("keys and sequence", part), ("note", &format!("{part} in")), "adds"));
        }
        // How far the key is from C3, for the notes the sequencer plays and no others.
        modules.push(module("comparator", "from the sequence", "per_voice", json!({}), json!({ "a": SPLIT })));
        wires.push(wire(("note", "pitch"), ("from the sequence", "b"), "adds"));
        modules.push(module("function", "from C3", "global", json!({ "formula": "x", "range": "any" }), json!({})));
        let from_c3 = 69.0 - f64::from(self.key);
        keys(modules, wires, "latest key's pitch", ("MIDI notes", "pitch"), ("from C3", "x"), (from_c3 - 69.0, from_c3 + 58.0));
        modules.push(module("gain", "moved by", "per_voice", json!({}), json!({})));
        wires.push(wire(("from C3", "out"), ("moved by", "audio"), "adds"));
        wires.push(wire(("from the sequence", "out"), ("moved by", "amplitude"), "multiplies"));
        // Which stretch is the note's, by its key over 127: a step for every key.
        let last = (s.frames - 1) as f64;
        let by_note = |rest: f64, value: &dyn Fn(&notes::Note) -> f64| {
            let steps: Vec<String> = s
                .notes
                .iter()
                .enumerate()
                .map(|(k, n)| format!("{:.7}*(round(127*x)%{PADS}=={k})", value(n) - rest))
                .collect();
            json!({ "formula": format!("{rest:.7}+{}", steps.join("+")), "range": "0 to 1" })
        };
        let silent = 1.0 / last;
        modules.push(module("function", "note begins", "per_voice", by_note(0.0, &|n| n.first as f64 / last), json!({})));
        modules.push(module("function", "note is over", "per_voice", by_note(2.0 * silent, &|n| (n.silent as f64 + 2.0) / last), json!({})));
        modules.push(module("function", "note lasts", "per_voice", by_note(0.01, &|n| n.length + 0.01), json!({})));
        for name in ["note begins", "note is over", "note lasts"] {
            keys(modules, wires, &format!("{name}, by key"), ("note", "pitch"), (name, "x"), (0.0, 1.0));
        }
        for (at, (name, table)) in [("tones", &s.tones), ("strikes", &s.rest)].into_iter().enumerate() {
            modules.push(module(
                "additive/wavetable",
                name,
                "per_voice",
                json!({
                    "partials": table.places.count,
                    "table": { "name": name, "table": at },
                    "root": 440.0,
                    "one shot": true,
                    "ratio formula": table.places.formula(440.0),
                }),
                json!({ "pitch": 0.0, "level": 1.0, "frame": 0.0, "scan": last * s.frame }),
            ));
            // The key says which note, not how high: its pitch taken back off.
            keys(modules, wires, &format!("{name} stay"), ("note", "pitch"), (name, "pitch"), (69.0, -58.0));
            keys(modules, wires, &format!("{name} move"), ("moved by", "audio"), (name, "pitch"), (-69.0, 58.0));
            modulate(modules, wires, &format!("{name} begin"), ("note begins", "out"), (name, "frame"), (0.0, 1.0), "adds");
            modulate(modules, wires, &format!("{name} end"), ("note is over", "out"), (name, "loop end"), (0.0, 1.0), "adds");
            modulate(modules, wires, &format!("{name} rest"), ("note is over", "out"), (name, "loop start"), (-2.0 * silent, 1.0 - 2.0 * silent), "adds");
            let sound = format!("{name} sound");
            modules.push(module("render", &sound, "per_voice", json!({}), json!({})));
            wires.push(wire((name, "partials"), (&sound, "partials"), "adds"));
            wires.push(wire((&sound, "audio"), ("whole note", "audio"), "adds"));
        }
        // Let go, a note is heard to its end: the envelope holds it as long as it lasts.
        modules.push(module("gain", "whole note", "per_voice", json!({}), json!({})));
        wires.push(wire(("whole note", "audio"), ("voice sum", "audio"), "adds"));
        modules.push(module("envelope", "to its end", "per_voice", json!({ "mode": "gated", "release shape": "timed" }), json!({ "attack": 0.0, "hold": 0.0, "decay": 0.0, "sustain": 1.0, "release": 0.0 })));
        modulate(modules, wires, "to its end, seconds", ("note lasts", "out"), ("to its end", "release"), (0.0, 1.0), "adds");
        modules.push(module("comparator", "sounding", "per_voice", json!({ "hysteresis": 0.0 }), json!({ "b": 0.002 })));
        wires.push(wire(("to its end", "level"), ("sounding", "a"), "adds"));
        wires.push(wire(("sounding", "out"), ("whole note", "amplitude"), "multiplies"));
        modulate(modules, wires, "note velocity", ("note", "velocity"), ("whole note", "amplitude"), (0.25, 1.1875), "multiplies");
        macros.push(("pitch up", vec![("tones", "pitch", 0.0, 12.0), ("strikes", "pitch", 0.0, 12.0)]));
        macros.push(("pitch down", vec![("tones", "pitch", 0.0, -12.0), ("strikes", "pitch", 0.0, -12.0)]));
        macros.push(("strikes down", vec![("strikes", "level", 0.0, -1.0)]));
    }

    /// How long the sequence goes before it comes round, in beats: to the end of the recording,
    /// at a whole step of its notes; or where it is to play once, as long as a loop may be.
    fn sequence_beats(&self, s: &notes::Notes) -> f64 {
        if !self.tune.loop_past_end {
            return 1024.0;
        }
        let step = sequence_step(&s.notes).unwrap_or(0.25 * BEAT);
        let end = self.hold;
        ((end / step - 0.2).ceil().max(1.0) * step / BEAT).clamp(0.25, 1024.0)
    }

    /// The parts of a layered patch: each glide an oscillator of its own with its pitch and level
    /// in its table, and the rest another engine's patch, its modules named after it; each part
    /// through a gain of its own.
    #[allow(clippy::type_complexity)]
    fn layered(
        &self,
        l: &Layers,
        modules: &mut Vec<Value>,
        wires: &mut Vec<Value>,
        macros: &mut Vec<(&'static str, Vec<(&'static str, &'static str, f64, f64)>)>,
    ) {
        modules.push(module("gain", "glides", "per_voice", json!({}), json!({ "dB": l.glides_db })));
        wires.push(wire(("glides", "audio"), ("voice sum", "audio"), "adds"));
        for (name, glide) in GLIDE_NAMES.iter().zip(&l.glides) {
            modules.push(module(
                "additive/wavetable",
                name,
                "per_voice",
                json!({ "partials": 1, "table": { "name": name, "table": 0 }, "root": glide.root, "pitch track": true, "one shot": true }),
                json!({ "pitch": 69.0 + 12.0 * (glide.root / 440.0).log2() - f64::from(self.key), "level": 1.0, "frame": 0.0, "scan": l.seconds }),
            ));
            let sound = format!("{name} sound");
            modules.push(module("render", &sound, "per_voice", json!({}), json!({})));
            wires.push(wire((name, "partials"), (&sound, "partials"), "adds"));
            wires.push(wire((&sound, "audio"), ("glides", "audio"), "adds"));
        }
        // It plays through though its key is let go, and is over when the recording is though the
        // key is held: noise would hold its last moment, a hiss, for as long.
        modules.push(module(
            "envelope",
            "through",
            "per_voice",
            json!({ "mode": "gated", "decay shape": "exponential", "release shape": "exponential" }),
            json!({ "attack": 0.0, "hold": l.seconds, "decay": 0.3, "sustain": 0.0, "release": once_release(l.seconds) }),
        ));
        modulate(modules, wires, "through shape", ("through", "level"), ("glides", "amplitude"), (0.0, 1.0), "multiplies");
        modulate(modules, wires, "glides velocity", ("note", "velocity"), ("glides", "amplitude"), (0.25, 1.1875), "multiplies");
        modules.push(module("gain", REST, "per_voice", json!({}), json!({ "dB": l.rest.gain_db + l.rest_db })));
        wires.push(wire((REST, "audio"), ("voice sum", "audio"), "adds"));
        modulate(modules, wires, "rest through", ("through", "level"), (REST, "amplitude"), (0.0, 1.0), "multiplies");
        if l.engine != Engine::Additive {
            // Additive has its own.
            modulate(modules, wires, "rest velocity", ("note", "velocity"), (REST, "amplitude"), (0.25, 1.1875), "multiplies");
        }
        let part = l.rest.json(Heard::All);
        let shared = |name: &str| matches!(name, "master" | "note" | "voice sum");
        for m in part["modules"].as_array().into_iter().flatten() {
            let name = m["name"].as_str().unwrap_or_default();
            if shared(name) {
                continue;
            }
            let mut m = m.clone();
            m["name"] = json!(format!("{REST} {name}"));
            if m["settings"]["table"]["table"].is_number() {
                m["settings"]["table"]["table"] = json!(0);
            }
            modules.push(m);
        }
        for w in part["connections"].as_array().into_iter().flatten() {
            if w["from"][0] == "voice sum" {
                continue;
            }
            let mut w = w.clone();
            for end in ["from", "to"] {
                let name = w[end][0].as_str().unwrap_or_default().to_string();
                if name == "voice sum" {
                    w[end][0] = json!(REST);
                } else if !shared(&name) {
                    w[end][0] = json!(format!("{REST} {name}"));
                }
            }
            wires.push(w);
        }
        macros.push(("glides up", vec![("glides", "dB", 0.0, 12.0)]));
        macros.push(("glides down", vec![("glides", "dB", 0.0, -40.0)]));
        macros.push(("rest up", vec![(REST, "dB", 0.0, 12.0)]));
        macros.push(("rest down", vec![(REST, "dB", 0.0, -40.0)]));
        macros.push(("glide pitch", GLIDE_NAMES.iter().take(l.glides.len()).map(|n| (*n, "pitch", 0.0, 12.0)).collect()));
    }

    /// The measured tables, each by the module that plays it and the name it goes by.
    fn tables(&self) -> Vec<(String, String, Arc<Wavetable>)> {
        let mut found = Vec::new();
        if let Some(s) = &self.sequence {
            found.push(("tones".into(), "tones".into(), Arc::clone(&s.tones.table)));
            found.push(("strikes".into(), "strikes".into(), Arc::clone(&s.rest.table)));
        }
        if let Some(l) = &self.layers {
            for (name, glide) in GLIDE_NAMES.iter().zip(&l.glides) {
                found.push(((*name).to_string(), (*name).to_string(), Arc::clone(&glide.table)));
            }
            found.extend(l.rest.tables().into_iter().map(|(m, n, t)| (format!("{REST} {m}"), n, t)));
        }
        if let Some(s) = &self.synth {
            let measured = if s.engine == Engine::Wavetable { "wavetable" } else { "partials" };
            for (module, name, table) in
                [(measured, "measured", &s.table), ("noise sines", "noise", &s.noise_table), ("attack sines", "attack", &s.attack_table)]
            {
                if let Some(table) = table {
                    found.push((module.to_string(), name.to_string(), Arc::clone(table)));
                }
            }
        }
        if let Some(b) = &self.body {
            found.push(("spectrum".into(), "spectrum".into(), Arc::clone(&b.table)));
        }
        found
    }

    fn document(&self, heard: Heard) -> Result<Document, String> {
        let text = serde_json::to_string(&self.json(heard)).map_err(|e| e.to_string())?;
        let saved = calmsynth_patchfile::from_text(&text)?;
        let mut document = calmsynth_patchfile::load(&saved)?;
        for (module, name, table) in self.tables() {
            let id = document
                .modules()
                .map(|(id, _)| id)
                .find(|&id| document.name(id) == Some(module.as_str()))
                .ok_or_else(|| format!("the patch has no {module}"))?;
            let spec = document.spec(id).ok_or_else(|| format!("the patch has no {module}"))?;
            let changed = spec
                .with_setting("table", &calmsynth_engine::settings::SettingChange::Table(table, name))
                .map_err(|e| format!("{e:?}"))?;
            document.replace(id, changed).map_err(|e| format!("{e:?}"))?;
        }
        Ok(document)
    }

    fn text(&self) -> Result<(Document, String), String> {
        let document = self.document(Heard::Saved)?;
        let about = calmsynth_patchfile::About {
            author: Some("CalmSynth's imitate".into()),
            tag: None,
            description: calmsynth_patchfile::About::kept_description(Some(&self.description)),
        };
        let text = calmsynth_patchfile::to_text(
            &calmsynth_patchfile::save(&document, Some(&self.name)).with_about(&about).with_macros(&document, |_| 0.0),
        );
        Ok((document, text))
    }
}

const TONE_NAMES: [&str; 9] =
    ["tone 63 Hz", "tone 125 Hz", "tone 250 Hz", "tone 500 Hz", "tone 1 kHz", "tone 2 kHz", "tone 4 kHz", "tone 8 kHz", "tone air"];

const RESONATOR_NAMES: [&str; MOST_GROUPS] = ["modes 1", "modes 2", "modes 3", "modes 4", "modes 5", "modes 6"];

/// What a patch plays for the recording: its key struck at [`VELOCITY`] and held for as long as
/// the recording lasts, made ready as the recording was, but for its level.
fn played(document: &Document, key: u8, hold: f64, rate: f64, seconds: f64) -> Result<Vec<f64>, String> {
    played_on(document, key, hold, rate, seconds, 0.0)
}

/// As [`played`], rendered `further` seconds past the recording's length before its start is
/// found and it is cut to that length: a patch slow to sound is heard to the end of it.
fn played_on(document: &Document, key: u8, hold: f64, rate: f64, seconds: f64, further: f64) -> Result<Vec<f64>, String> {
    let held = if hold > 0.0 { hold.min(seconds) } else { seconds }.max(0.05);
    let played = vec![
        play::Timed { seconds: 0.0, played: calmsynth_engine::Played::Pressed { key, velocity: VELOCITY } },
        play::Timed { seconds: held, played: calmsynth_engine::Played::Released { key } },
    ];
    // Played on past the key's release to the recording's length, so that what rings on after
    // it is let go is heard.
    // Without the safety limiter: through it, a patch far over full scale was flattened to near
    // the recording's level, and a fit hearing only that turned it up and kept it, distorted.
    let rendered = play::render_unlimited(document, rate as u32, &played, &[], Tail::Seconds((seconds - held).max(0.0) + further), &[])?;
    let mut x: Vec<f64> =
        rendered.left.iter().zip(&rendered.right).map(|(l, r)| 0.5 * (f64::from(*l) + f64::from(*r))).collect();
    if x.iter().any(|s| !s.is_finite()) {
        return Err("the patch played samples that are not numbers".into());
    }
    let start = onset(&x, rate);
    x.drain(..start);
    x.resize((seconds * rate) as usize, 0.0);
    Ok(x)
}

/// The name of a key, as `play` reads it.
pub fn key_name(key: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
    format!("{}{}", NAMES[usize::from(key % 12)], i32::from(key) / 12 - 1)
}

// ---------------------------------------------------------------------------------------------
// The kind of sound.

struct Shape {
    /// The most the level rises in 5 ms, in dB, to within 30 dB of its loudest: a blow or a
    /// pluck rises 20 dB and more, a bow or a breath much less.
    jump: f64,
    /// The level 0.3 s and 1 s after the rise, in dB, for whether it holds or falls.
    held: (f64, f64),
    attack: f64,
    seconds: f64,
}

fn shape(x: &[f64], rate: f64) -> Shape {
    let hop = ((0.005 * rate) as usize).max(1);
    let db: Vec<f64> = x
        .chunks(hop)
        .map(|c| 10.0 * (c.iter().map(|s| s * s).sum::<f64>() / c.len() as f64).max(1e-20).log10())
        .collect();
    let (peak_at, &peak) = db.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap_or((0, &0.0));
    let rise_at = db.iter().position(|&v| v > peak - 6.0).unwrap_or(peak_at);
    // Peaks every millisecond, for the steepest rise.
    let ms = ((0.001 * rate) as usize).max(1);
    let peaks = peaks_every(x, ms);
    let top = peaks.iter().copied().fold(0.0, f64::max).max(1e-12);
    let pdb: Vec<f64> = peaks.iter().map(|p| 20.0 * (p / top).max(1e-9).log10()).collect();
    let jump = (0..pdb.len().saturating_sub(5))
        .filter(|&i| pdb[i + 5] > -30.0)
        .map(|i| pdb[i + 5] - pdb[i])
        .fold(0.0, f64::max);
    let level = |after: f64| {
        let from = rise_at + (after / 0.005) as usize;
        let to = (from + 10).min(db.len());
        if from >= to { f64::NEG_INFINITY } else { db[from..to].iter().sum::<f64>() / (to - from) as f64 - peak }
    };
    Shape { jump, held: (level(0.3), level(1.0)), attack: peak_at as f64 * 0.005, seconds: x.len() as f64 / rate }
}

fn guess_kind(shape: &Shape, harmonic: Option<(f64, f64, f64)>, modes: &[Mode]) -> Kind {
    if shape.seconds < 0.5 {
        return Kind::Struck;
    }
    // A full series: five or more of the first ten harmonics, as a string or a pipe has and a
    // bar tuned 1:4:10 has not.
    let full = |f0: f64| {
        let loudest = modes.iter().map(|m| m.energy).fold(0.0, f64::max);
        let mut present = [false; 11];
        for m in modes {
            let n = (m.hertz / f0).round() as usize;
            if (1..=10).contains(&n) && (m.hertz / (n as f64 * f0) - 1.0).abs() < 0.03 && m.energy > loudest * 1e-4 {
                present[n] = true;
            }
        }
        present.iter().filter(|&&p| p).count() >= 5
    };
    let harmonic_series = harmonic.filter(|h| h.2 >= 0.7 && full(h.0));
    // Held as long as it is played: as loud a second in as at a third of a second, harmonic.
    let steady = shape.seconds > 1.1 && shape.held.1 - shape.held.0 > -4.0;
    let sustained = match harmonic_series {
        Some(_) if steady => true,
        _ => shape.jump < 18.0,
    };
    if !sustained {
        return Kind::Struck;
    }
    // Nearly all in one mode: a held pure tone.
    let total: f64 = modes.iter().map(|m| m.energy).sum();
    let strongest = modes.iter().map(|m| m.energy).fold(0.0, f64::max);
    if total > 0.0 && strongest > 0.9 * total {
        return Kind::Tone;
    }
    // A bowed string has many harmonics, even and odd alike; a pipe or a reed fewer, and a
    // clarinet's closed tube mostly the odd.
    let Some((f0, _, _)) = harmonic_series.or(harmonic) else { return Kind::Blown };
    let loudest = modes.iter().map(|m| m.energy).fold(0.0, f64::max);
    let (mut odd, mut even, mut many) = (0.0, 0.0, 0usize);
    for m in modes {
        let n = (m.hertz / f0).round() as i64;
        if n < 2 || (m.hertz / (n as f64 * f0) - 1.0).abs() > 0.03 {
            continue;
        }
        if n % 2 == 0 { even += m.energy } else { odd += m.energy }
        if m.energy > loudest * 1e-4 {
            many += 1;
        }
    }
    if std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some() {
        eprintln!("kind: odd {odd:.3e} even {even:.3e} many {many} jump {:.1} held {:?}", shape.jump, shape.held);
    }
    if even < 0.25 * odd || many < 10 { Kind::Blown } else { Kind::Bowed }
}

// ---------------------------------------------------------------------------------------------
// Fitting.

/// How far the patch's sound is from the recording's, as `fit` measures it: the spectral
/// convergence and the mean dB apart at five sizes, and the spectra's shapes and levels moment
/// by moment, each over its own value at the start.
struct Judge {
    target: compare::Spectra,
    noise: Vec<f64>,
    start: Option<[f64; 4]>,
}

impl Judge {
    fn new(x: &[f64], noise: &[f64]) -> Self {
        let samples: Vec<f32> = x.iter().map(|&s| s as f32).collect();
        Self { target: compare::spectra(&samples), noise: noise.to_vec(), start: None }
    }

    fn measures(&self, y: &[f64]) -> [f64; 4] {
        let samples: Vec<f32> = with_noise(y, &self.noise).iter().map(|&s| s as f32).collect();
        let d = compare::distance_between(&compare::spectra(&samples), &self.target);
        [d.convergence, d.mean_db, d.shape_db, d.level_db]
    }

    fn value(&mut self, y: &[f64]) -> f64 {
        let m = self.measures(y);
        let start = *self.start.get_or_insert(m);
        let kept: Vec<f64> = m.iter().zip(&start).filter(|(_, s)| **s > 1e-4).map(|(v, s)| v / s).collect();
        if kept.is_empty() { 0.0 } else { kept.iter().sum::<f64>() / kept.len() as f64 }
    }
}

/// How strongly each mode of the model must sound for the patch to sound as the recording:
/// each measured off the patch as it plays, with every level 1, and again once set.
fn level_modes(model: &mut Model, modes: &[Mode], rate: f64, seconds: f64) -> Result<(), String> {
    let hertz: Vec<f64> = modes.iter().map(|m| m.hertz).collect();
    let widths: Vec<usize> = modes.iter().map(|m| m.width).collect();
    for pass in 0..3 {
        let document = model.document(Heard::Modes)?;
        let y = played(&document, model.key, model.hold, rate, seconds)?;
        let measured = measure(&y, rate, &hertz, &widths);
        for (k, m) in modes.iter().enumerate() {
            let heard = measured[k].map_or(0.0, |(_, _, e)| e);
            if heard > 1e-30 && m.energy > 0.0 {
                let by = (m.energy / heard).sqrt();
                model.levels[k] *= if pass == 0 { by } else { by.clamp(0.25, 4.0) };
            }
            model.levels[k] = model.levels[k].clamp(-1000.0, 1000.0);
        }
        if pass == 2 && std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some() {
            for (k, m) in modes.iter().enumerate() {
                let (a, t, e) = measured[k].unwrap_or((0.0, 0.0, 0.0));
                eprintln!(
                    "mode {k:2} {:9.2} Hz  target {:6.1} dB {:6.2} s E {:6.1}  patch {:6.1} dB {:6.2} s E {:6.1}  level {:.4} swell {:?}",
                    m.hertz,
                    20.0 * m.amplitude.log10(),
                    m.t60,
                    10.0 * m.energy.max(1e-30).log10(),
                    20.0 * a.max(1e-12).log10(),
                    t,
                    10.0 * e.max(1e-30).log10(),
                    model.levels[k],
                    m.swell
                );
            }
            for g in &model.groups {
                eprintln!("group decay {:.3} top {:.3} modes {:?}", g.decay, g.top, g.modes);
            }
        }
        // The loudest level made 1, the rest of the gain the voice sum's.
        let loudest = model.levels.iter().map(|l| l.abs()).fold(0.0, f64::max);
        if loudest > 0.0 {
            for l in &mut model.levels {
                *l /= loudest;
            }
            model.gain_db = (model.gain_db + 20.0 * loudest.log10()).clamp(-60.0, 60.0);
        }
    }
    Ok(())
}

/// How far a synthesizer's voice may be turned up, in dB.
const SYNTH_MOST_GAIN: f64 = 40.0;

/// The release of what plays through once however soon its key is let go, in seconds to fall
/// 60 dB: so long that what is left of the recording is heard.
fn once_release(seconds: f64) -> f64 {
    (4.0 * seconds).max(1.0)
}

/// The voice sum's level set so the patch is as loud as the recording.
fn level_whole(model: &mut Model, x: &[f64], rate: f64) -> Result<(), String> {
    // A synthesizer's key is held at least as long as a player holds one, 0.3 seconds or the
    // whole recording if shorter, and past its attack. Let go sooner, its release makes the
    // sound's fall and what it does held is never heard: a kalimba fitted let go at 60 ms rose
    // 25 dB louder held for a second, and was turned up to make up for the early let go.
    if let Some(s) = &model.synth {
        if s.engine != Engine::Additive {
            let seconds = x.len() as f64 / rate;
            model.hold = model.hold.max(0.3f64.min(seconds)).max((s.p[at::ATTACK] + 0.02).min(seconds));
        }
    }
    let document = model.document(Heard::All)?;
    let y = played(&document, model.key, model.hold, rate, x.len() as f64 / rate)?;
    let energy = |v: &[f64]| v.iter().map(|s| s * s).sum::<f64>();
    let (ex, ey) = (energy(x), energy(&y));
    // A synthesizer turned up further than 30 dB is one fitted into near silence, all its
    // faults turned up with it: it is left quiet, and heard as far as it is.
    let most = match &model.synth {
        Some(s) if s.engine != Engine::Additive => SYNTH_MOST_GAIN,
        _ => 60.0,
    };
    if ey > 0.0 && ex > 0.0 {
        // As loud, but never over full scale where it plays as recorded: a shotgun's blast with
        // the recording's energy in a spike peaked 12 dB over, and the room kept for every key
        // after took all of that back off it.
        let peak = y.iter().fold(0.0f64, |m, s| m.max(s.abs()));
        let mut change = 10.0 * (ex / ey).log10();
        if peak > 0.0 {
            change = change.min(20.0 * (0.9 / peak).log10());
        }
        model.gain_db = (model.gain_db + change).clamp(-60.0, most);
    }
    Ok(())
}

/// The start of what the modes leave over: a burst of noise, where it is 10 dB or less under
/// the recording's first tenth of a second, at its centre and width, falling as it does.
fn find_burst(model: &Model, x: &[f64], rate: f64) -> Result<Option<Burst>, String> {
    let document = model.document(Heard::Modes)?;
    let seconds = (x.len() as f64 / rate).min(0.3);
    let y = played(&document, model.key, model.hold, rate, seconds)?;
    // What the recording has that the patch has not, frame by frame, in magnitude, so that
    // the modes' phases, which a spectrum does not hear, do not count.
    let n = y.len().min(x.len());
    let frame = ((0.01 * rate) as usize).next_power_of_two().max(64);
    let hop = frame / 2;
    let mut surplus: Vec<Vec<f64>> = Vec::new();
    let mut bin = 0.0;
    let mut at = 0;
    while at + frame <= n {
        let (mx, b) = spectrum(x, at, frame, rate);
        let (my, _) = spectrum(&y, at, frame, rate);
        bin = b;
        surplus.push(mx.iter().zip(&my).map(|(a, b)| (a * a - b * b).max(0.0)).collect());
        at += hop;
    }
    let first = ((0.1 * rate) as usize / hop).min(surplus.len());
    if first == 0 {
        return Ok(None);
    }
    // In third octaves, how much of what the recording has there the patch lacks: a burst
    // where any band within 40 dB of the loudest is half or more surplus, which a loud
    // fundamental does not hide as it would in the sum.
    let target: Vec<Vec<f64>> = {
        let mut frames = Vec::new();
        let mut at = 0;
        for _ in 0..first {
            let (mx, _) = spectrum(x, at, frame, rate);
            frames.push(mx.iter().map(|m| m * m).collect::<Vec<f64>>());
            at += hop;
        }
        frames
    };
    let band_of = |k: usize| -> Option<usize> {
        let hz = k as f64 * bin;
        (hz >= 50.0 && hz < 0.45 * rate).then(|| (3.0 * (hz / 50.0).log2()) as usize)
    };
    let bands = band_of(((0.45 * rate) / bin) as usize - 1).unwrap_or(0) + 1;
    let (mut surplus_band, mut target_band) = (vec![0.0; bands], vec![0.0; bands]);
    for (f, t) in surplus[..first].iter().zip(&target) {
        for k in 0..f.len().min(t.len()) {
            if let Some(b) = band_of(k) {
                surplus_band[b] += f[k];
                target_band[b] += t[k];
            }
        }
    }
    let loudest_band = target_band.iter().copied().fold(0.0, f64::max);
    let lacking: Vec<usize> = (0..bands)
        .filter(|&b| target_band[b] > loudest_band * 1e-4 && surplus_band[b] > 0.5 * target_band[b])
        .collect();
    if lacking.is_empty() {
        return Ok(None);
    }
    // Its centre and width in octaves: the surplus's, the bands weighted by their surplus in dB
    // above 40 dB under the loudest band, so that a quiet hiss far up counts beside a loud thud.
    let floor = loudest_band * 1e-4;
    let (mut sw, mut swo, mut swoo) = (0.0, 0.0, 0.0);
    for &b in &lacking {
        let w = (10.0 * (surplus_band[b] / floor).log10()).max(0.0);
        let octave = (b as f64 + 0.5) / 3.0;
        sw += w;
        swo += w * octave;
        swoo += w * octave * octave;
    }
    let octave = swo / sw.max(1e-12);
    let spread = ((swoo / sw.max(1e-12)) - octave * octave).max(0.0).sqrt();
    let centre = (50.0 * octave.exp2()).clamp(60.0, 0.4 * rate);
    let span = (2.0 * spread + 1.0 / 3.0).max(1.0 / 3.0);
    let q = (1.0 / (2.0 * (std::f64::consts::LN_2 * span / 2.0).sinh())).clamp(0.3, 8.0);
    let er: f64 = lacking.iter().map(|&b| surplus_band[b]).sum();
    // How long it lasts: where its energy falls 30 dB below its loudest.
    let frames: Vec<f64> = surplus
        .iter()
        .map(|f| f.iter().enumerate().filter(|(k, _)| band_of(*k).is_some_and(|b| lacking.contains(&b))).map(|p| p.1).sum())
        .collect();
    let loudest = frames.iter().copied().fold(0.0, f64::max);
    let last = frames.iter().rposition(|&f| f > loudest * 1e-3).unwrap_or(1);
    let decay = ((last + 1) as f64 * hop as f64 / rate).clamp(0.005, 2.0);
    let first = ((0.1 * rate) as usize).min(n);
    // Its level: measured off the burst alone at 0 dB.
    let mut trial = model.clone();
    trial.burst = Some(Burst { db: 0.0, hertz: centre, q, decay });
    let alone = played(&trial.document(Heard::Burst)?, model.key, model.hold, rate, seconds)?;
    let ea: f64 = {
        let (mut sum, mut at) = (0.0, 0);
        while at + frame <= first.min(alone.len()) {
            let (m, _) = spectrum(&alone, at, frame, rate);
            sum += m.iter().map(|m| m * m).sum::<f64>();
            at += hop;
        }
        sum
    };
    let db = if ea > 0.0 { (10.0 * (er / ea).log10()).clamp(-60.0, 40.0) } else { -12.0 };
    Ok(Some(Burst { db, hertz: centre, q, decay }))
}

/// A control the fit may turn: how to read it off the model and set it, and its range, by
/// ratio or by plain steps.
struct Control {
    get: fn(&Model, usize) -> f64,
    set: fn(&mut Model, usize, f64),
    index: usize,
    low: f64,
    high: f64,
    ratio: bool,
}

impl Control {
    fn place(&self, v: f64) -> f64 {
        if self.ratio {
            ((v.max(1e-12).ln() - self.low.ln()) / (self.high.ln() - self.low.ln())).clamp(0.0, 1.0)
        } else {
            ((v - self.low) / (self.high - self.low)).clamp(0.0, 1.0)
        }
    }

    fn value(&self, p: f64) -> f64 {
        let p = p.clamp(0.0, 1.0);
        if self.ratio {
            (self.low.ln() + p * (self.high.ln() - self.low.ln())).exp()
        } else {
            self.low + p * (self.high - self.low)
        }
    }
}

/// For a seed other than 1, moves every control a little from where it was measured, so that
/// the fit starts elsewhere and finds another version.
fn mutate(model: &mut Model, controls: &[Control], seed: u64) {
    if seed == 1 {
        return;
    }
    let mut rolls = Rolls::new(seed);
    for c in controls {
        let place = (c.place((c.get)(model, c.index)) + 0.25 * (rolls.next() - 0.5)).clamp(0.0, 1.0);
        (c.set)(model, c.index, c.value(place));
    }
}

fn struck_controls(model: &Model) -> Vec<Control> {
    let mut controls = Vec::new();
    for (g, group) in model.groups.iter().enumerate() {
        controls.push(Control {
            get: |m, i| m.groups[i].decay,
            set: |m, i, v| {
                m.groups[i].decay = v;
                m.groups[i].top = m.groups[i].top.min(v);
            },
            index: g,
            low: (group.decay * 0.6).max(0.002),
            high: (group.decay * 1.6).min(1000.0),
            ratio: true,
        });
        if group.top < group.decay * 0.999 {
            controls.push(Control {
                get: |m, i| m.groups[i].top,
                set: |m, i, v| m.groups[i].top = v.min(m.groups[i].decay),
                index: g,
                low: (group.top * 0.6).max(0.001),
                high: group.top * 1.6,
                ratio: true,
            });
        }
    }
    if let Some(air) = &model.air {
        controls.push(Control {
            get: |m, _| m.air.as_ref().map_or(0.1, |a| a.decay),
            set: |m, _, v| {
                if let Some(a) = &mut m.air {
                    a.decay = v;
                    a.top = a.top.min(v);
                }
            },
            index: 0,
            low: (air.decay * 0.4).max(0.002),
            high: air.decay * 2.5,
            ratio: true,
        });
    }
    controls.push(Control {
        get: |m, _| m.mallet_noise,
        set: |m, _, v| m.mallet_noise = v,
        index: 0,
        low: 0.0,
        high: 0.6,
        ratio: false,
    });
    if let Some(b) = model.burst {
        controls.push(Control {
            get: |m, _| m.burst.map_or(0.0, |b| b.db),
            set: |m, _, v| {
                if let Some(b) = &mut m.burst {
                    b.db = v;
                }
            },
            index: 0,
            low: b.db - 15.0,
            high: b.db + 9.0,
            ratio: false,
        });
        controls.push(Control {
            get: |m, _| m.burst.map_or(1000.0, |b| b.hertz),
            set: |m, _, v| {
                if let Some(b) = &mut m.burst {
                    b.hertz = v;
                }
            },
            index: 0,
            low: (b.hertz / 4.0).max(40.0),
            high: (b.hertz * 4.0).min(20_000.0),
            ratio: true,
        });
        controls.push(Control {
            get: |m, _| m.burst.map_or(1.0, |b| b.q),
            set: |m, _, v| {
                if let Some(b) = &mut m.burst {
                    b.q = v;
                }
            },
            index: 0,
            low: 0.2,
            high: 12.0,
            ratio: true,
        });
        controls.push(Control {
            get: |m, _| m.burst.map_or(0.05, |b| b.decay),
            set: |m, _, v| {
                if let Some(b) = &mut m.burst {
                    b.decay = v;
                }
            },
            index: 0,
            low: (b.decay / 5.0).max(0.002),
            high: (b.decay * 5.0).min(4.0),
            ratio: true,
        });
    }
    controls
}

/// Fits the controls by CMA-ES over the first [`FITTED_SECONDS`] of the recording, telling how
/// it goes through `progress`; keeps the start where nothing better is found.
#[allow(clippy::too_many_arguments)]
fn refine(
    model: &mut Model,
    controls: &[Control],
    x: &[f64],
    noise: &[f64],
    rate: f64,
    budget: usize,
    seed: u64,
    progress: &mut dyn FnMut(&str),
) -> Result<(f64, f64), String> {
    refine_by(model, controls, x, noise, rate, budget, seed, false, progress)
}

/// As [`refine`], judged by the heard distance moment by moment, as the report is, where
/// `heard` is set: what a synthesizer's envelope and length need, which the spectra over the
/// whole sound hardly hear.
#[allow(clippy::too_many_arguments)]
fn refine_by(
    model: &mut Model,
    controls: &[Control],
    x: &[f64],
    noise: &[f64],
    rate: f64,
    budget: usize,
    seed: u64,
    heard_moments: bool,
    progress: &mut dyn FnMut(&str),
) -> Result<(f64, f64), String> {
    let seconds = (x.len() as f64 / rate).min(FITTED_SECONDS);
    let target = &x[..((seconds * rate) as usize).min(x.len())];
    let mut judge = Judge::new(target, noise);
    let start: Vec<f64> = controls.iter().map(|c| c.place((c.get)(model, c.index))).collect();
    let at = |places: &[f64]| {
        let mut m = model.clone();
        for (c, &p) in controls.iter().zip(places) {
            (c.set)(&mut m, c.index, c.value(p));
        }
        m
    };
    let heard = |m: &Model| -> Option<Vec<f64>> {
        let document = m.document(Heard::All).ok()?;
        played(&document, m.key, m.hold, rate, seconds).ok()
    };
    let as_f32 = |v: &[f64]| v.iter().map(|&s| s as f32).collect::<Vec<f32>>();
    let target_f32 = as_f32(target);
    let _ = &target_f32;
    let moments = |y: &[f64]| heard_against(y, target, noise, rate);
    let first = heard(model).ok_or("the patch would not play")?;
    let began_moments = moments(&first).max(0.1);
    let began = judge.value(&first);
    if controls.is_empty() || budget == 0 {
        return Ok((began, began));
    }
    let options = cmaes::Options {
        sigma: match (heard_moments, seed) {
            (true, 1) => 0.08,
            (true, _) => 0.12,
            (false, 1) => 0.2,
            (false, _) => 0.3,
        },
        budget,
        population: None,
        seed,
        tolerance: 1e-3,
        scales: None,
        // Stopped once it has gone a quarter of its tries, and at least 120, without coming
        // 1 percent nearer: past that, tries are time spent for nothing heard.
        stop: Some(Box::leak(Box::new(std::sync::atomic::AtomicBool::new(false)))),
    };
    let stop = options.stop.expect("set above");
    let stall = (budget / 4).max(120);
    let mark = std::cell::Cell::new((f64::INFINITY, 0usize));
    let judge_ref = &judge;
    let found = cmaes::minimise(
        &start,
        &options,
        |candidates| {
            let models: Vec<Model> = candidates.iter().map(|c| at(c)).collect();
            crate::fit::in_parallel(models.len(), |i| {
                let outside: f64 = candidates[i].iter().map(|p| (p - p.clamp(0.0, 1.0)).powi(2)).sum();
                match heard(&models[i]) {
                    Some(y) if heard_moments => moments(&y) / began_moments + outside,
                    Some(y) => {
                        let m = judge_ref.measures(&y);
                        let s = judge_ref.start.unwrap_or(m);
                        let kept: Vec<f64> =
                            m.iter().zip(&s).filter(|(_, s)| **s > 1e-4).map(|(v, s)| v / s).collect();
                        let v = if kept.is_empty() { 0.0 } else { kept.iter().sum::<f64>() / kept.len() as f64 };
                        v + outside
                    }
                    None => 1e6,
                }
            })
        },
        |g| {
            let (best, since) = mark.get();
            if g.best < 0.99 * best {
                mark.set((g.best, g.evaluations));
            } else if g.evaluations - since >= stall {
                stop.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            if g.number % 5 == 0 {
                progress(&format!(
                    "Fitting: {} tries, the best {:.0} percent of the distance it began at.",
                    g.evaluations,
                    100.0 * g.best
                ));
            }
        },
    );
    if found.value < 1.0 {
        *model = at(&found.best);
        Ok((began, found.value))
    } else {
        Ok((began, 1.0))
    }
}

// ---------------------------------------------------------------------------------------------
// Sustained sounds.

/// The body of a sustained sound: the peaks of its spectral envelope, from its harmonics'
/// strengths over its steady middle, each a mode of the width of its peak.
fn body_modes(x: &[f64], rate: f64, f0: f64) -> Vec<(f64, f64, f64)> {
    let middle = x.len() / 2;
    let length = ((0.5 * rate) as usize).min(x.len() / 2).max(1024);
    let from = middle.saturating_sub(length / 2);
    let (magnitudes, bin) = spectrum(x, from, length, rate);
    let top = (0.45 * rate).min(16_000.0);
    // The harmonics' strengths.
    let mut harmonics = Vec::new();
    let mut n = 1.0;
    while n * f0 < top {
        let k = (n * f0 / bin).round() as usize;
        let around = (f0 * 0.25 / bin).max(1.0) as usize;
        let m = (k.saturating_sub(around)..=(k + around).min(magnitudes.len() - 1))
            .map(|j| magnitudes[j])
            .fold(0.0, f64::max);
        harmonics.push((n * f0, m.max(1e-9)));
        n += 1.0;
    }
    if harmonics.len() < 3 {
        return vec![(f0.max(100.0), 1.0, 0.01)];
    }
    // The envelope on a log of frequency, smoothed over a third of an octave, and its peaks.
    let db: Vec<f64> = harmonics.iter().map(|h| 20.0 * h.1.log10()).collect();
    let smooth: Vec<f64> = (0..harmonics.len())
        .map(|i| {
            let f = harmonics[i].0;
            let (mut s, mut w) = (0.0, 0.0);
            for (j, h) in harmonics.iter().enumerate() {
                let d = (h.0 / f).log2() * 3.0;
                let k = (-d * d).exp();
                s += k * db[j];
                w += k;
            }
            s / w
        })
        .collect();
    let mut body = Vec::new();
    for i in 0..smooth.len() {
        let left = if i > 0 { smooth[i - 1] } else { f64::NEG_INFINITY };
        let right = smooth.get(i + 1).copied().unwrap_or(f64::NEG_INFINITY);
        if smooth[i] >= left && smooth[i] >= right {
            // Its width: where the envelope falls 3 dB either side.
            let f = harmonics[i].0;
            let mut lo = i;
            while lo > 0 && smooth[lo] > smooth[i] - 3.0 {
                lo -= 1;
            }
            let mut hi = i;
            while hi + 1 < smooth.len() && smooth[hi] > smooth[i] - 3.0 {
                hi += 1;
            }
            let width = (harmonics[hi].0 - harmonics[lo].0).max(f0);
            let t60 = (LN_1000 / (PI * width)).clamp(0.0005, 1.0);
            body.push((f, 10f64.powf(smooth[i] / 20.0), t60));
        }
    }
    body.sort_by(|a, b| b.1.total_cmp(&a.1));
    body.truncate(8);
    body.sort_by(|a, b| a.0.total_cmp(&b.0));
    let loudest = body.iter().map(|b| b.1).fold(0.0, f64::max).max(1e-12);
    for b in &mut body {
        b.1 /= loudest;
    }
    body
}

/// Vibrato: how far and how fast the pitch moves about its mean over the steady part, from the
/// strongest of the first six harmonics, followed frame by frame. Its rate is the strongest
/// period of that motion between 3 and 9 Hz; where no period stands out there is none.
fn vibrato(x: &[f64], rate: f64, f0: f64, hold: f64) -> (f64, f64) {
    let end = if hold > 0.0 { ((hold * rate) as usize).min(x.len()) } else { x.len() };
    let (from, to) = (end / 5, end * 9 / 10);
    if to <= from {
        return (5.0, 0.0);
    }
    // The strongest harmonic over the steady part.
    let (m, bin) = spectrum(x, from, to - from, rate);
    let n = (1..=6)
        .filter(|&n| n as f64 * f0 < 0.4 * rate)
        .max_by(|&a, &b| {
            let at = |n: usize| m[((n as f64 * f0 / bin).round() as usize).min(m.len() - 1)];
            at(a).total_cmp(&at(b))
        })
        .unwrap_or(1) as f64;
    let centre = n * f0;
    // Frames of six periods of it or 30 ms, whichever is longer, every 5 ms.
    let frame = ((6.0 / f0).max(0.03) * rate) as usize;
    let hop = ((0.005 * rate) as usize).max(1);
    let mut track = Vec::new();
    let mut at = from;
    while at + frame < to {
        let (m, bin) = spectrum(x, at, frame, rate);
        let lo = ((centre * 0.95) / bin) as usize;
        let hi = (((centre * 1.05) / bin) as usize).min(m.len() - 2);
        if lo >= 1 && lo + 1 < hi {
            let k = (lo..=hi).max_by(|&a, &b| m[a].total_cmp(&m[b])).unwrap_or(lo);
            let (a, b, c) = (m[k - 1].max(1e-12).ln(), m[k].max(1e-12).ln(), m[k + 1].max(1e-12).ln());
            let d = a - 2.0 * b + c;
            let shift = if d.abs() > 1e-12 { (0.5 * (a - c) / d).clamp(-0.5, 0.5) } else { 0.0 };
            track.push(1200.0 * ((k as f64 + shift) * bin / centre).log2());
        }
        at += hop;
    }
    let frames_per_second = rate / hop as f64;
    if (track.len() as f64) < 0.6 * frames_per_second {
        return (5.0, 0.0);
    }
    // The slow drift taken out: less a moving mean over 0.4 s.
    let span = (0.2 * frames_per_second) as usize;
    let cents: Vec<f64> = (0..track.len())
        .map(|i| {
            let w = &track[i.saturating_sub(span)..(i + span + 1).min(track.len())];
            track[i] - w.iter().sum::<f64>() / w.len() as f64
        })
        .collect();
    let power: f64 = cents.iter().map(|c| c * c).sum::<f64>();
    if power <= 0.0 {
        return (5.0, 0.0);
    }
    let (mut best, mut best_lag) = (0.0, 0usize);
    let lags = (frames_per_second / 9.0) as usize..=(frames_per_second / 3.0) as usize;
    for lag in lags {
        if lag >= cents.len() {
            break;
        }
        let r: f64 = cents.iter().zip(&cents[lag..]).map(|(a, b)| a * b).sum::<f64>() / power;
        if r > best {
            best = r;
            best_lag = lag;
        }
    }
    if best < 0.3 || best_lag == 0 {
        return (5.0, 0.0);
    }
    let rms = (power / cents.len() as f64).sqrt();
    (frames_per_second / best_lag as f64, (rms * std::f64::consts::SQRT_2).min(100.0))
}

/// When a sustained recording is let go: the last moment within 6 dB of its steady level,
/// where after it the sound falls 15 dB or more by its end; 0 where it is held to the end.
fn hold_of(x: &[f64], rate: f64) -> f64 {
    let hop = ((0.01 * rate) as usize).max(1);
    let db: Vec<f64> = x
        .chunks(hop)
        .map(|c| 10.0 * (c.iter().map(|s| s * s).sum::<f64>() / c.len() as f64).max(1e-24).log10())
        .collect();
    if db.len() < 20 {
        return 0.0;
    }
    let mut steady: Vec<f64> = db[db.len() / 10..db.len() * 6 / 10].to_vec();
    steady.sort_by(f64::total_cmp);
    let level = steady[steady.len() / 2];
    let last = db.iter().rposition(|&d| d > level - 6.0).unwrap_or(db.len() - 1);
    let tail = &db[db.len() - db.len().min(5)..];
    let end = tail.iter().sum::<f64>() / tail.len() as f64;
    if last + 3 < db.len() && end < level - 15.0 { (last + 1) as f64 * hop as f64 / rate } else { 0.0 }
}

/// Seconds a let-go sound takes to fall 60 dB: a line through its level from just after it is
/// let go to its end or its floor. A tenth of a second where it is held to the end.
fn release_of(x: &[f64], rate: f64, hold: f64) -> f64 {
    if hold <= 0.0 {
        return 0.1;
    }
    let hop = ((0.01 * rate) as usize).max(1);
    let from = ((hold + 0.03) * rate) as usize;
    if from + 5 * hop >= x.len() {
        return 0.1;
    }
    let points: Vec<(f64, f64)> = x[from..]
        .chunks(hop)
        .enumerate()
        .map(|(i, c)| (i as f64 * 0.01, 10.0 * (c.iter().map(|s| s * s).sum::<f64>() / c.len() as f64).max(1e-24).log10()))
        .collect();
    let n = points.len() as f64;
    let (mx, my) = (points.iter().map(|p| p.0).sum::<f64>() / n, points.iter().map(|p| p.1).sum::<f64>() / n);
    let slope = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>() / points.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>().max(1e-12);
    if slope >= -1.0 { 10.0 } else { (-60.0 / slope).clamp(0.05, 10.0) }
}

/// How far apart the patch and the recording are heard, in dB, as the report says it.
/// The recording's heard spectrogram, worked out once for each stretch of it that is measured
/// against, by its length and its samples: every fit measures thousands of patches against a
/// few stretches. Not by where it is in memory, which another recording may have after it.
fn against(x: &[f64], rate: f64) -> std::sync::Arc<crate::regions::Against> {
    type Kept = std::collections::HashMap<(u64, usize, u32), std::sync::Arc<crate::regions::Against>>;
    static KEPT: std::sync::Mutex<Option<Kept>> = std::sync::Mutex::new(None);
    let samples = x.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, s| (h ^ s.to_bits()).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(23));
    let key = (samples, x.len(), rate as u32);
    if let Some(kept) = KEPT.lock().ok().and_then(|k| k.as_ref().and_then(|k| k.get(&key).cloned())) {
        return kept;
    }
    let made = std::sync::Arc::new(crate::regions::Against::new(&x.iter().map(|&s| s as f32).collect::<Vec<_>>(), rate as u32));
    if let Ok(mut kept) = KEPT.lock() {
        kept.get_or_insert_with(Kept::new).insert(key, made.clone());
    }
    made
}

/// How far apart a playing is heard from the recording `x`, with the recording's noise added,
/// as `regions(..).mean_db` has it.
fn heard_against(y: &[f64], x: &[f64], noise: &[f64], rate: f64) -> f64 {
    let n = y.len().min(x.len());
    let heard: Vec<f32> = with_noise(&y[..n], noise).iter().map(|&s| s as f32).collect();
    against(x, rate).mean_db(&heard)
}

/// How far apart a playing already made is heard from the recording, over as much of it as
/// was played, with the recording's noise added.
fn heard_of(y: &[f64], x: &[f64], noise: &[f64], rate: f64) -> f64 {
    let n = y.len().min(x.len());
    heard_against(y, &x[..n], noise, rate)
}

/// How far `document` played at `key`, held `hold` seconds, is heard from `sound`, as an
/// imitation is judged, its level brought to the recording's first.
pub fn judge(document: &Document, sound: &Sound, key: u8, hold: f64) -> Result<f64, String> {
    let Prepared { rate, x, noise, .. } = prepare(sound)?;
    let y = played(document, key, hold, rate, x.len() as f64 / rate)?;
    Ok(judged(y, &x, &noise, rate))
}

/// As [`judge`], another recording in place of the patch, from its onset.
pub fn judge_sound(other: &Sound, sound: &Sound) -> Result<f64, String> {
    let Prepared { rate, x, noise, .. } = prepare(sound)?;
    if f64::from(other.rate) != rate {
        return Err("the two recordings are at different rates".into());
    }
    let mut y: Vec<f64> = other.left.iter().zip(&other.right).map(|(l, r)| 0.5 * (f64::from(*l) + f64::from(*r))).collect();
    let start = onset(&y, rate);
    y.drain(..start);
    y.resize(x.len(), 0.0);
    Ok(judged(y, &x, &noise, rate))
}

fn judged(mut y: Vec<f64>, x: &[f64], noise: &[f64], rate: f64) -> f64 {    let power = |v: &[f64]| v.iter().map(|s| s * s).sum::<f64>();
    let (px, py) = (power(x), power(&y));
    if py > 0.0 {
        let gain = (px / py).sqrt();
        y.iter_mut().for_each(|s| *s *= gain);
    }
    heard_against(&y, x, noise, rate)
}

pub(crate) static RENDER_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static MEASURE_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DOC_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static RENDERS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn heard_apart(model: &Model, x: &[f64], noise: &[f64], rate: f64) -> Result<f64, String> {
    use std::sync::atomic::Ordering::Relaxed;
    let t = std::time::Instant::now();
    let document = model.document(Heard::All)?;
    DOC_NS.fetch_add(t.elapsed().as_nanos() as u64, Relaxed);
    let y = played(&document, model.key, model.hold, rate, x.len() as f64 / rate)?;
    RENDER_NS.fetch_add(t.elapsed().as_nanos() as u64, Relaxed);
    RENDERS.fetch_add(1, Relaxed);
    let t = std::time::Instant::now();
    let r = heard_against(&y, x, noise, rate);
    MEASURE_NS.fetch_add(t.elapsed().as_nanos() as u64, Relaxed);
    Ok(r)
}

/// Sets the tone's bands so that the patch's octaves are as loud as the recording's: each band
/// moved by what its octave lacks, again and again, as neighbouring bands overlap.
fn fit_tone(model: &mut Model, x: &[f64], rate: f64) -> Result<(), String> {
    let seconds = x.len() as f64 / rate;
    let octaves = |v: &[f64]| -> Vec<f64> {
        let (m, bin) = spectrum(v, 0, v.len(), rate);
        TONE_HERTZ
            .iter()
            .map(|&f| {
                let (lo, hi) = ((f / SQRT_2 / bin) as usize, ((f * SQRT_2 / bin) as usize).min(m.len()));
                10.0 * (m[lo.min(hi)..hi].iter().map(|a| a * a).sum::<f64>()).max(1e-30).log10()
            })
            .collect()
    };
    let target = octaves(x);
    let loudest = target.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let nyquist = 0.5 * rate;
    model.tone = vec![0.0; TONE_HERTZ.len()];
    for _ in 0..8 {
        let document = model.document(Heard::All)?;
        let y = played(&document, model.key, model.hold, rate, seconds)?;
        let heard = octaves(&y);
        // Its overall level is the voice sum's, not the tone's.
        let lift: Vec<f64> = (0..TONE_HERTZ.len())
            .map(|i| if target[i] > loudest - 60.0 && TONE_HERTZ[i] * SQRT_2 < nyquist { target[i] - heard[i] } else { 0.0 })
            .collect();
        let weights: Vec<f64> = target.iter().map(|t| 10f64.powf((t - loudest) / 10.0)).collect();
        let mean = lift.iter().zip(&weights).map(|(l, w)| l * w).sum::<f64>() / weights.iter().sum::<f64>().max(1e-30);
        for i in 0..TONE_HERTZ.len() {
            if target[i] > loudest - 60.0 && TONE_HERTZ[i] * SQRT_2 < nyquist {
                // A synthesizer's own controls make its tone; the bands only trim it.
                let (least, most) = match &model.synth {
                    Some(_) => (-18.0, 18.0),
                    None => (-36.0, 36.0),
                };
                model.tone[i] = (model.tone[i] + 0.8 * (lift[i] - mean)).clamp(least, most);
            }
        }
        model.gain_db += mean;
        if matches!(&model.synth, Some(s) if s.engine != Engine::Additive) {
            model.gain_db = model.gain_db.min(SYNTH_MOST_GAIN);
        }
    }
    Ok(())
}

fn sustain_controls(kind: Kind) -> Vec<Control> {
    if kind == Kind::Tone {
        // How long the tone rings: its decay, the top's with it.
        return vec![Control {
            get: |m, _| m.sustain.as_ref().map_or(2.0, |s| s.decay),
            set: |m, _, v| {
                if let Some(s) = &mut m.sustain {
                    s.top = s.top / s.decay * v;
                    s.decay = v;
                }
            },
            index: 0,
            low: 0.5,
            high: 600.0,
            ratio: true,
        }];
    }
    let mut controls = vec![
        Control {
            get: |m, _| m.sustain.as_ref().map_or(0.5, |s| s.first),
            set: |m, _, v| {
                if let Some(s) = &mut m.sustain {
                    s.first = v;
                }
            },
            index: 0,
            low: if kind == Kind::Bowed { 0.1 } else { 0.3 },
            high: if kind == Kind::Bowed { 1.5 } else { 1.4 },
            ratio: false,
        },
        Control {
            get: |m, _| m.sustain.as_ref().map_or(0.5, |s| s.second),
            set: |m, _, v| {
                if let Some(s) = &mut m.sustain {
                    s.second = v;
                }
            },
            index: 0,
            low: if kind == Kind::Bowed { 0.1 } else { 500.0 },
            high: if kind == Kind::Bowed { 1.5 } else { 8000.0 },
            ratio: kind != Kind::Bowed,
        },
        Control {
            get: |m, _| m.sustain.as_ref().map_or(1.0, |s| s.decay),
            set: |m, _, v| {
                if let Some(s) = &mut m.sustain {
                    s.decay = v;
                    s.top = s.top.min(v);
                }
            },
            index: 0,
            low: 0.05,
            high: 20.0,
            ratio: true,
        },
    ];
    controls.push(Control {
        get: |m, _| m.sustain.as_ref().map_or(-6.0, |s| s.body_db),
        set: |m, _, v| {
            if let Some(s) = &mut m.sustain {
                s.body_db = v;
            }
        },
        index: 0,
        low: -30.0,
        high: 12.0,
        ratio: false,
    });
    if kind == Kind::Bowed {
        controls.push(Control {
            get: |m, _| m.sustain.as_ref().map_or(0.5, |s| s.top),
            set: |m, _, v| {
                if let Some(s) = &mut m.sustain {
                    s.top = v.min(s.decay);
                }
            },
            index: 0,
            low: 0.01,
            high: 10.0,
            ratio: true,
        });
    }
    controls
}

// ---------------------------------------------------------------------------------------------
// The whole.

/// What the heard distance in dB says of how alike the two are.
fn verdict(db: f64) -> &'static str {
    if db < 3.0 {
        "very close"
    } else if db < 5.0 {
        "close"
    } else if db < 8.0 {
        "near, with differences you will hear"
    } else {
        "rough: a sketch of it"
    }
}

/// Imitates a recording. `progress` hears each step as it begins.
pub fn imitate(sound: &Sound, options: &Options, progress: &mut dyn FnMut(&str)) -> Result<Imitation, String> {
    if options.engine == Engine::Sequence {
        return sequence(prepare(sound)?, options, progress);
    }
    if options.engine != Engine::Best {
        return imitate_with(sound, options, progress);
    }
    // Each engine in turn, the nearest kept, and what each came to said.
    // All at once, each on its own thread: a fit's tries are fewer than the cores.
    let engines = [Engine::Layers, Engine::Additive, Engine::Physical, Engine::Fm, Engine::Analog, Engine::Noise, Engine::Wavetable, Engine::Kit];
    progress("Trying every engine at once.");
    let results: Vec<Result<Imitation, String>> = std::thread::scope(|scope| {
        let running: Vec<_> = engines
            .iter()
            .map(|&engine| {
                let options = Options { engine, ..options.clone() };
                scope.spawn(move || imitate_with(sound, &options, &mut |_| {}))
            })
            .collect();
        running.into_iter().map(|r| r.join().unwrap_or_else(|_| Err("it failed inside".into()))).collect()
    });
    let mut made: Vec<(Engine, Imitation)> = Vec::new();
    let mut failed = Vec::new();
    for (engine, result) in engines.into_iter().zip(results) {
        match result {
            Ok(imitation) => made.push((engine, imitation)),
            Err(error) => failed.push(format!("{} would not: {error}", engine.words())),
        }
    }
    if made.is_empty() {
        return Err(failed.join("; "));
    }
    let tried: Vec<String> =
        made.iter().map(|(engine, imitation)| format!("{} {:.1} dB", engine.words(), imitation.heard_db)).collect();
    made.sort_by(|a, b| a.1.heard_db.total_cmp(&b.1.heard_db));
    let (engine, mut imitation) = made.remove(0);
    imitation.said.push(format!("Tried {}.", tried.join("; ")));
    imitation.said.push(format!("Kept {}, the nearest.", engine.words()));
    imitation.said.extend(failed);
    imitation.others = made.into_iter().map(|(_, other)| other).collect();
    // One with several notes is also made a sequence, to be heard among the others: never kept
    // for being nearest, as its keys play another way.
    let prepared = prepare(sound)?;
    let count = notes::onsets(&prepared.x, prepared.rate).len();
    if count > 1 {
        if let Ok(sequence) = sequence(prepared, &Options { engine: Engine::Sequence, ..options.clone() }, &mut |_| {}) {
            imitation.said.push(format!("It has {count} notes: the sequence engine gives each a key of its own."));
            let at = imitation.others.iter().position(|o| o.heard_db > sequence.heard_db).unwrap_or(imitation.others.len());
            imitation.others.insert(at, sequence);
        }
    }
    Ok(imitation)
}

/// A recording of several notes, each made a stretch of its own ([`notes`]), on a key of its own
/// from C4 up, and all of them in a sequencer, in their time, on the keys below.
fn sequence(mut prepared: Prepared, options: &Options, progress: &mut dyn FnMut(&str)) -> Result<Imitation, String> {
    let mut report = std::mem::take(&mut prepared.said);
    let Prepared { rate, x, noise, .. } = prepared;
    let seconds = x.len() as f64 / rate;
    progress("Finding its notes.");
    let starts = notes::onsets(&x, rate);
    if starts.len() < 2 {
        return Err("only one note was found in it; another engine plays that at every key".into());
    }
    if starts.len() > notes::MOST_NOTES {
        return Err(format!("{} notes were found in it, more than the {} there are keys for; shorten it first", starts.len(), notes::MOST_NOTES));
    }
    progress("Taking its notes apart.");
    let found = notes::split(&x, rate, &starts)?;
    let mut model = Model {
        tune: options.tune,
        name: options.name.clone(),
        key: ALL_NOTES,
        pitch: 0.0,
        lowest: 440.0,
        hertz: Vec::new(),
        levels: Vec::new(),
        groups: Vec::new(),
        hardness: 1000.0,
        mallet_noise: 0.0,
        air: None,
        burst: None,
        gain_db: 0.0,
        description: String::new(),
        sustain: None,
        tone: Vec::new(),
        synth: None,
        hold: seconds,
        body: None,
        key_level: Vec::new(),
        once: true,
        layers: None,
        sequence: None,
        stretch: None,
    };
    report.push(format!(
        "{} notes were found in it, one on each key from {} to {}; {} plays them all.",
        found.notes.len(),
        key_name(PADS),
        key_name(PADS + found.notes.len() as u8 - 1),
        key_name(ALL_NOTES)
    ));
    let each: Vec<String> = found
        .notes
        .iter()
        .enumerate()
        .map(|(k, n)| {
            let pitch = n.hertz.map_or_else(|| "no pitch".into(), |h| format!("about {}", key_name(key_near(h))));
            format!("{}, note {} at {:.2} seconds, {pitch}", key_name(PADS + k as u8), k + 1, n.start)
        })
        .collect();
    report.push(format!("Each has a key of its own: {}.", each.join("; ")));
    if let Some(step) = sequence_step(&found.notes) {
        report.push(format!("They fall on steps of about {:.0} milliseconds.", 1000.0 * step));
    }
    report.push(format!(
        "The keys under {} play them all in their time, for as long as one is held: {} as recorded, the others higher or lower. It keeps the recording's time where the host is at 120 beats a minute, and follows the host's tempo from there.",
        key_name(PADS),
        key_name(ALL_NOTES)
    ));
    let alone = found
        .notes
        .iter()
        .zip(PADS..)
        .map(|(n, key)| NoteAlone { key, pitch: n.hertz.map(key_near), hertz: n.hertz, sound: n.sound.clone() })
        .collect();
    model.sequence = Some(Box::new(found));
    progress("Measuring the patch against it.");
    level_whole(&mut model, &x, rate)?;
    let document = model.document(Heard::All)?;
    let y = played(&document, model.key, model.hold, rate, seconds)?;
    let as_f32 = |v: &[f64]| v.iter().map(|&s| s as f32).collect::<Vec<f32>>();
    let heard_db = crate::regions::regions(&as_f32(&with_noise(&y, &noise)), &as_f32(&x), rate as u32).mean_db;
    report.push(format!("It is {}: {heard_db:.1} dB apart on average, band by band and moment by moment.", verdict(heard_db)));
    model.description = format!(
        "Imitated from a recording by CalmSynth's imitate: every sound here is synthesized, from its notes, each a stretch of two tables of partials. The keys from {} up play one note each, in order; those below play all of them in sequence, {} as recorded at 120 beats a minute. The notes, their times, and their order are the sequence module's.",
        key_name(PADS),
        key_name(ALL_NOTES)
    );
    let (document, text) = model.text()?;
    Ok(Imitation {
        document,
        text,
        said: report,
        key: model.key,
        heard_db,
        engine: Engine::Sequence,
        heard: as_f32(&y),
        recording: as_f32(&x),
        others: Vec::new(),
        notes: alone,
        model,
    })
}

/// Splits a recording into what moves and the rest, and has each played by what plays it nearest:
/// one oscillator to each tone that moves, and additive, noise, or FM for the rest, by which
/// comes nearest with the glides sounding. Returns how far it began, one glide the fewest and
/// noise beside it, and how far it ended.
fn layer(
    model: &mut Model,
    prepared: &Prepared,
    options: &Options,
    report: &mut Vec<String>,
    progress: &mut dyn FnMut(&str),
) -> Result<(f64, f64), String> {
    let (x, noise, rate) = (&prepared.x, &prepared.noise, prepared.rate);
    let seconds = x.len() as f64 / rate;
    progress("Following what moves in it.");
    let moments = ((seconds / FRAME_SECONDS).round() as usize + 1).clamp(2, calmsynth_dsp::files::MOST_FRAMES);
    let found = glides::split(x, rate, moments, MOST_GLIDES);
    if found.is_empty() {
        return Err("no tone in it moves or stands out enough to be a layer of its own".into());
    }
    model.key = 60;
    model.pitch = 0.0;
    model.hold = seconds;
    let tables: Vec<GlideTable> = found
        .iter()
        .map(|(g, _)| {
            let root = g.root();
            let bends: Vec<f64> = g.hertz.iter().map(|h| (h / root).log2()).collect();
            GlideTable {
                table: Arc::new(table_bent(std::slice::from_ref(&g.levels), std::slice::from_ref(&g.phases), &bends)),
                root,
            }
        })
        .collect();
    // The strongest alone, about half of them, and all; the rest by each engine that may suit it.
    let all = found.len();
    let mut splits = vec![1, all.div_ceil(2), all];
    splits.dedup();
    let mut tries: Vec<(usize, Engine)> =
        splits.iter().flat_map(|&count| [(count, Engine::Additive), (count, Engine::Noise)]).collect();
    tries.push((all.div_ceil(2), Engine::Fm));
    progress("Finding what plays the rest.");
    let made: Vec<Option<(f64, Model)>> = crate::fit::in_parallel(tries.len(), |i| {
        let (count, engine) = tries[i];
        let rest = Prepared { rate, x: found[count - 1].1.clone(), noise: noise.clone(), said: Vec::new() };
        let options = Options {
            engine,
            kind: None,
            budget: if engine == Engine::Fm { options.budget / 3 } else { options.budget },
            tune: Tune { room: false, loop_past_end: false, tone_match: true, ..options.tune },
            ..options.clone()
        };
        let mut part = imitate_prepared(rest, &options, true, &mut |_| {}).ok()?.model;
        part.key_level.clear();
        let mut whole = model.clone();
        whole.layers = Some(Box::new(Layers {
            glides: tables[..count].to_vec(),
            glides_db: 0.0,
            engine,
            rest: part,
            rest_db: 0.0,
            seconds,
        }));
        let apart = heard_apart(&whole, x, noise, rate).ok()?;
        Some((apart, whole))
    });
    if std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some() {
        for ((count, engine), m) in tries.iter().zip(&made) {
            eprintln!("layers: {count} glides and {}: {:.2} dB", engine.key(), m.as_ref().map_or(f64::NAN, |m| m.0));
        }
    }
    let began = made.iter().flatten().map(|m| m.0).fold(0.0, f64::max);
    let Some((mut apart, mut best)) = made.into_iter().flatten().min_by(|a, b| a.0.total_cmp(&b.0)) else {
        return Err("nothing would play what its moving tones leave".into());
    };
    // Each part's level, by ear: up and down in ever smaller steps while it comes nearer.
    progress("Balancing its layers.");
    for step in [3.0, 1.5, 0.75] {
        for of_rest in [true, false] {
            for by in [step, -step] {
                loop {
                    let mut moved = best.clone();
                    let Some(l) = moved.layers.as_mut() else { break };
                    let db = if of_rest { &mut l.rest_db } else { &mut l.glides_db };
                    *db += by;
                    if db.abs() > 12.0 {
                        break;
                    }
                    let now = heard_apart(&moved, x, noise, rate)?;
                    if now >= apart - 0.005 {
                        break;
                    }
                    (apart, best) = (now, moved);
                }
            }
        }
    }
    *model = best;
    let Some(l) = &model.layers else { return Err("its layers were lost".into()) };
    let count = l.glides.len();
    let share: f64 = found[..count].iter().map(|(g, _)| g.share).sum();
    let (from, to) = found[0].0.ends();
    report.retain(|line| !line.starts_with("It plays as recorded at") && !line.starts_with("Its partials are"));
    report.push(format!(
        "{} {} what moves in it, {:.0} percent of its energy; the strongest goes from {from:.0} Hz to {to:.0} Hz.",
        if count == 1 { "One oscillator".to_string() } else { format!("{count} oscillators") },
        if count == 1 { "follows" } else { "follow" },
        100.0 * share
    ));
    report.push(format!("What is left is played by {}.", l.engine.words()));
    report.push("It plays as recorded at C4, through once, however long the key is held.".into());
    Ok((began, apart))
}

fn imitate_with(sound: &Sound, options: &Options, progress: &mut dyn FnMut(&str)) -> Result<Imitation, String> {
    imitate_prepared(prepare(sound)?, options, false, progress)
}

/// Imitates a recording made ready. A `part` of a layered patch is played at middle C and through
/// once.
fn imitate_prepared(
    mut prepared: Prepared,
    options: &Options,
    part: bool,
    progress: &mut dyn FnMut(&str),
) -> Result<Imitation, String> {
    let mut report = std::mem::take(&mut prepared.said);
    let ready = options.engine == Engine::Layers;
    let layering = ready.then(|| Prepared { rate: prepared.rate, x: prepared.x.clone(), noise: prepared.noise.clone(), said: Vec::new() });
    let Prepared { rate, x, noise, .. } = prepared;
    let seconds = x.len() as f64 / rate;
    progress("Finding its modes.");
    // Additive plays every partial from one table, so it can afford three times the modes; its
    // pitch is found among as many as the others look at, which the quiet ones would muddle.
    let usual = options.modes.clamp(1, 512);
    let most = if options.engine == Engine::Additive { 3 * options.modes } else { options.modes }.clamp(1, 512);
    let modes = find_modes(&x, rate, usual, None, &[]);
    if modes.is_empty() {
        return Err("no modes could be found in it: it is noise, or too quiet".into());
    }
    let harmonic = harmonic(&modes, seconds);
    // A harmonic sound is looked at again, a mode to each harmonic.
    let modes = match harmonic {
        Some((f0, b, score)) if score >= 0.7 => {
            let again = find_modes(&x, rate, most, Some((f0, b)), &modes);
            if again.is_empty() { modes } else { again }
        }
        _ if most > usual => {
            let again = find_modes(&x, rate, most, None, &[]);
            if again.is_empty() { modes } else { again }
        }
        _ => modes,
    };
    let shape = shape(&x, rate);
    let kind = options.kind.unwrap_or_else(|| guess_kind(&shape, harmonic, &modes));
    let weight_total: f64 = modes.iter().map(|m| m.weight(seconds)).sum();
    // The pitch.
    let mut pure = false;
    let mut noisy = false;
    let (lowest, pitched) = match harmonic {
        Some((f0, b, score)) if score >= 0.7 => {
            if b > 1e-6 {
                report.push(format!(
                    "Its partials are harmonics of {f0:.2} Hz, stretched as a stiff string's are (B = {b:.2e}), {:.0} percent of it.",
                    100.0 * score
                ));
            } else {
                report.push(format!("Its partials are harmonics of {f0:.2} Hz, {:.0} percent of it.", 100.0 * score));
            }
            (f0, true)
        }
        _ => {
            let loudest = modes.iter().max_by(|a, b| a.heard().total_cmp(&b.heard())).map_or(440.0, |m| m.hertz);
            let total: f64 = modes.iter().map(|m| m.energy).sum();
            let strongest = modes.iter().map(|m| m.energy).fold(0.0, f64::max);
            // Noise, not a bell: its three strongest modes carry under 55 percent of the modes'
            // energy. A crotale's carry 77, a xylophone's 93, a marimba's all of it; a spark's
            // 36, a gunshot's 37, a cymbal's 35.
            let mut energies: Vec<f64> = modes.iter().map(|m| m.energy).collect();
            energies.sort_by(|a, b| b.total_cmp(a));
            let strongest_three: f64 = energies.iter().take(3).sum();
            noisy = total > 0.0 && strongest_three < 0.55 * total;
            if total > 0.0 && strongest > 0.9 * total {
                pure = true;
                report.push(format!("It is nearly one pure tone, at {loudest:.2} Hz."));
            } else {
                report.push(format!(
                    "Its partials are not harmonic, as a bell's or a plate's are not; its pitch is taken as its loudest mode, {loudest:.2} Hz."
                ));
            }
            (loudest, false)
        }
    };
    let exact = 69.0 + 12.0 * (lowest / 440.0).log2();
    let key = exact.round().clamp(0.0, 127.0) as u8;
    let pitch = (exact - f64::from(key)) as f32;
    let cents = 100.0 * f64::from(pitch);
    report.push(format!(
        "It plays as recorded at {}{}.",
        key_name(key),
        if cents.abs() >= 1.0 { format!(", which is tuned {cents:+.0} cents to match it") } else { String::new() }
    ));
    let _ = pitched;
    let top_hertz = calmsynth_dsp::string::TOP_HERTZ.max(2.0 * lowest).min(0.45 * rate);
    let name = options.name.clone();
    let mut model = Model {
        // An instrument made of one note is as loud at every key: its tone kept in place, a nearly
        // pure note would be silent an octave up.
        tune: Tune { fixed_formants: options.tune.fixed_formants && options.tuned.is_none(), ..options.tune },
        name,
        key,
        pitch,
        lowest,
        hertz: modes.iter().map(|m| m.hertz).collect(),
        levels: vec![1.0; modes.len()],
        groups: Vec::new(),
        hardness: 1000.0,
        mallet_noise: 0.0,
        air: None,
        burst: None,
        gain_db: 0.0,
        description: String::new(),
        sustain: None,
        tone: Vec::new(),
        synth: None,
        hold: 0.0,
        body: None,
        key_level: Vec::new(),
        once: part,
        layers: None,
        sequence: None,
        stretch: match harmonic {
            Some((_, b, score)) if score >= 0.7 => Some(b),
            _ => None,
        },
    };
    let (began, ended);
    // The key it is to play at, where that is not for its own pitch to say.
    let tuned = options.tuned.filter(|h| options.engine == Engine::Additive && *h > 0.0);
    let given = if part { Some(60) } else { tuned.map(key_near) };
    // A sound with no pitch, a spark, a crash, a gunshot, is played as recorded at middle C,
    // where a player reaches for it: at its loudest mode, a spark's 4.7 kHz was D8, and middle
    // C played it four octaves down, its crackle a few slow, low sines. A tuned one whose loudest
    // mode is out on the keyboard's edges, a crotale's near C8, is moved whole octaves in, to
    // C3 to C6, so it stays in tune.
    // Played at another key, it is tuned there by its pitch, everything else as measured: moved
    // to middle C by its root, it came 0.8 dB further from a gunshot through the fit.
    if let Some(key) = given {
        // Every part of a layered patch is played by one key; a note whose pitch is known, by its.
        model.key = key;
        model.pitch = (exact - f64::from(key)) as f32;
    } else if options.engine == Engine::Additive && !pitched && !pure {
        if noisy {
            model.key = 60;
            model.pitch = (exact - 60.0) as f32;
            report.retain(|l| !l.starts_with("It plays as recorded at"));
            if let Some(line) = report.iter_mut().find(|l| l.starts_with("Its partials are not harmonic")) {
                *line = "It has no pitch of its own, so it plays as recorded at C4.".into();
            }
        } else if !(36..=96).contains(&key) {
            let octaves = if key > 96 { -(((i32::from(key) - 84) + 11) / 12) } else { (48 - i32::from(key) + 11) / 12 };
            model.key = (i32::from(key) + 12 * octaves).clamp(0, 127) as u8;
            model.pitch = (exact - f64::from(model.key)) as f32;
            if let Some(line) = report.iter_mut().find(|l| l.starts_with("It plays as recorded at")) {
                *line = format!(
                    "It plays as recorded at {}, {} {} from where its loudest mode sits, so it is in reach and in tune.",
                    key_name(model.key),
                    octaves.unsigned_abs(),
                    if octaves.abs() == 1 { "octave" } else { "octaves" }
                );
            }
        }
    }
    if let Some(ready) = &layering {
        (began, ended) = layer(&mut model, ready, options, &mut report, progress)?;
    } else if options.engine == Engine::Additive {
        // Two versions at once, the nearer kept: each partial's phase through time, which says its
        // drift and vibrato, and none, as where neighbours leak into one another's phases.
        progress(&format!("Measuring up to {} partials.", modes.len()));
        // And where much of it is voiced, a third: its harmonics followed along its pitch as it
        // moves, as a voice's must be, its pitch through time in the table.
        let followed = track::track(&x, rate);
        let follows = followed.voiced_share() >= 0.3;
        if let Some(folder) = std::env::var_os("CALMSYNTH_IMITATE_DEBUG") {
            let lines: Vec<String> = (0..followed.hertz.len())
                .map(|m| format!("{:.3} {:.1} {:.2} {:.1}", m as f64 * track::HOP, followed.hertz[m], followed.voiced[m], 10.0 * followed.power[m].max(1e-20).log10()))
                .collect();
            let _ = std::fs::write(std::path::Path::new(&folder).join("track.txt"), lines.join("\n"));
            eprintln!(
                "pitch track: voiced {:.2}, middle {:.1} Hz, spread {:.2} octaves",
                followed.voiced_share(),
                followed.quantile(0.5),
                followed.spread()
            );
        }
        // Tracked, its harmonics weighed by how voiced each moment is, so a hiss between vowels
        // is left to the noise; and not, for a voice rough throughout.
        let mut tries: Vec<(bool, Option<&track::Track>, bool)> = vec![(true, None, true), (false, None, true)];
        if follows {
            tries.push((true, Some(&followed), true));
            tries.push((true, Some(&followed), false));
        }
        let versions: Vec<Result<(f64, f64, Model, Vec<String>), String>> = std::thread::scope(|scope| {
            let running: Vec<_> = tries
                .into_iter()
                .map(|(phased, track, weighed)| {
                    let (mut model, mut said) = (model.clone(), Vec::new());
                    if let Some(track) = track {
                        let root = track.quantile(0.5);
                        let exact = 69.0 + 12.0 * (root / 440.0).log2();
                        model.lowest = root;
                        model.key = given.unwrap_or_else(|| exact.round().clamp(0.0, 127.0) as u8);
                        model.pitch = (exact - f64::from(model.key)) as f32;
                        model.stretch = None;
                        let cents = 100.0 * f64::from(model.pitch);
                        said.push(format!(
                            "It plays as recorded at {}{}.",
                            key_name(model.key),
                            if cents.abs() >= 1.0 { format!(", which is tuned {cents:+.0} cents to match it") } else { String::new() }
                        ));
                        said.push(format!(
                            "Its pitch moves, {:.0} cents between its lower and higher moments, about {:.1} Hz: its harmonics are followed along it, and the patch plays that pitch through time.",
                            1200.0 * track.spread(),
                            root
                        ));
                    }
                    let (modes, x, noise) = (&modes, &x, &noise);
                    scope.spawn(move || {
                        let (began, ended) =
                            additive(&mut model, kind, modes, x, noise, rate, options.seed, phased, track, weighed, &mut said, &mut |_| ())?;
                        Ok((began, ended, model, said))
                    })
                })
                .collect();
            running.into_iter().map(|r| r.join().unwrap_or_else(|_| Err("a version failed".into()))).collect()
        });
        let mut failed = None;
        let mut nearest: Option<(f64, f64, Model, Vec<String>)> = None;
        for version in versions {
            if let (Ok(v), true) = (&version, std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some()) {
                eprintln!("version: {:.2} dB, {}", v.1, if v.3.iter().any(|l| l.contains("followed along it")) { "tracked" } else { "fixed" });
            }
            match version {
                Ok(v) if nearest.as_ref().is_none_or(|n| v.1 < n.1) => nearest = Some(v),
                Ok(_) => {}
                Err(e) => failed = Some(e),
            }
        }
        let Some((b, e, kept, said)) = nearest else {
            return Err(failed.unwrap_or_else(|| "no version could be made".into()));
        };
        (began, ended) = (b, e);
        model = kept;
        // Followed along its pitch, what was said of its pitch before is not so.
        if said.iter().any(|l| l.contains("followed along it")) {
            report.retain(|l| {
                !(l.starts_with("It plays as recorded at")
                    || l.starts_with("Its partials are")
                    || l.starts_with("It is nearly one pure tone"))
            });
        }
        report.extend(said);
    } else if options.engine == Engine::Noise {
        (began, ended) = noise_model(&mut model, &x, &noise, rate, &mut report)?;
    } else if options.engine == Engine::Wavetable {
        if !pitched {
            return Err("it has no harmonics of one pitch to make a wavetable of".into());
        }
        (began, ended) = wavetable_model(&mut model, kind, &x, &noise, rate, &mut report, progress)?;
    } else if options.engine == Engine::Kit {
        (began, ended) = kit_model(&mut model, &x, &noise, rate, options.seed, &mut report, progress)?;
    } else if matches!(options.engine, Engine::Fm | Engine::Analog) {
        (began, ended) = synthesize(
            &mut model,
            options.engine,
            kind,
            &shape,
            &modes,
            pitched,
            &x,
            &noise,
            rate,
            options.budget,
            options.seed,
            &mut report,
            progress,
        )?;
    } else if kind == Kind::Struck {
        report.push(format!("It rings down by itself, so it is modelled as {}: a mallet into its modes.", kind.words()));
        // The loud modes that swell after the strike sound through an air column.
        let mut modes = modes;
        let most_energy = modes.iter().map(|m| m.energy).fold(0.0, f64::max);
        for m in &mut modes {
            if m.energy > 0.01 * most_energy {
                m.swell = swell_of(&x, rate, m.hertz);
            }
        }
        let modes = modes;
        let swelling: Vec<usize> = (0..modes.len()).filter(|&k| modes[k].swell.is_some()).collect();
        let plain: Vec<usize> = (0..modes.len()).filter(|&k| modes[k].swell.is_none()).collect();
        let mut all_groups = groups(&modes, &plain, MOST_GROUPS - 2, lowest, top_hertz, seconds);
        if !swelling.is_empty() {
            let mut swelled = groups(&modes, &swelling, 2, lowest, top_hertz, seconds);
            for g in &mut swelled {
                g.swells = true;
            }
            // The air column's modes fall as fast as the swell says.
            let fast: Vec<Mode> = modes
                .iter()
                .map(|m| Mode { t60: m.swell.map_or(m.t60, |p| faster_decay(m.t60, p)), ..*m })
                .collect();
            let weights: Vec<f64> = fast.iter().map(|m| m.weight(seconds).sqrt()).collect();
            let (decay, top) = fit_loss(&fast, &swelling, &weights, lowest, top_hertz);
            model.air = Some(Group { modes: swelling.clone(), decay, top, swells: true });
            let peak = modes.iter().filter_map(|m| m.swell).fold(0.0, f64::max);
            report.push(format!(
                "{} of its modes swell for up to {:.0} milliseconds after the strike, as a bar's do over its tube, so they sound through an air column.",
                swelling.len(),
                1000.0 * peak
            ));
            all_groups.extend(swelled);
        }
        model.groups = all_groups;
        let longest = modes.iter().map(|m| m.t60).fold(0.0, f64::max);
        report.push(format!(
            "{} modes, from {:.1} Hz to {:.0} Hz, ringing as long as {:.1} seconds, in {} resonator{}.",
            modes.len(),
            modes[0].hertz,
            modes[modes.len() - 1].hertz,
            longest,
            model.groups.len(),
            if model.groups.len() == 1 { "" } else { "s, each with its own decays" }
        ));
        // As hard as the modes reach: past the highest within 40 dB of the loudest, so that
        // the blow's spectrum, level up to about half its hardness and 6 dB down at it, has
        // every mode heard in it.
        let loudest = modes.iter().map(|m| m.amplitude).fold(0.0, f64::max);
        let reach = modes.iter().filter(|m| m.amplitude > 0.01 * loudest).map(|m| m.hertz).fold(100.0, f64::max);
        model.hardness = (1.2 * reach).clamp(150.0, (0.4 * rate).min(16_000.0));
        progress("Measuring the patch against it.");
        level_modes(&mut model, &modes, rate, seconds)?;
        progress("Listening for what the modes leave out.");
        model.burst = find_burst(&model, &x, rate)?;
        if let Some(b) = model.burst {
            report.push(format!(
                "Its start has a noise the modes don't make, centred on {:.0} Hz, lasting about {:.0} milliseconds: a burst of filtered noise.",
                b.hertz,
                1000.0 * b.decay
            ));
        }
        level_whole(&mut model, &x, rate)?;
        let controls = struck_controls(&model);
        progress(&format!("Fitting {} controls to it.", controls.len()));
        mutate(&mut model, &controls, options.seed);
        (began, ended) = refine(&mut model, &controls, &x, &noise, rate, options.budget, options.seed, progress)?;
    } else {
        report.push(format!("It sounds for as long as it is played, so it is modelled as {}.", kind.words()));
        let f0 = lowest;
        model.hold = hold_of(&x, rate);
        if model.hold > 0.0 {
            report.push(format!("It is let go after {:.2} seconds, and the patch is played as long.", model.hold));
        }
        let body = body_modes(&x, rate, f0);
        let (vibrato_hertz, vibrato_cents) = vibrato(&x, rate, f0, model.hold);
        if vibrato_cents > 1.0 {
            report.push(format!("Its vibrato is {vibrato_cents:.0} cents at {vibrato_hertz:.1} Hz."));
        }
        let odd: f64 = modes
            .iter()
            .filter(|m| ((m.hertz / f0).round() as i64) % 2 == 1)
            .map(|m| m.weight(seconds))
            .sum();
        let reed = kind == Kind::Blown && odd > 0.8 * weight_total;
        if kind == Kind::Tone {
            // The tone's modes: those within 40 dB of the strongest, each 2 percent or more from
            // any stronger, so that a window's leakage about the tone is not taken for modes.
            let strongest = modes.iter().map(|m| m.energy).fold(0.0, f64::max);
            let mut by_energy: Vec<&Mode> = modes.iter().filter(|m| m.energy > strongest * 1e-4).collect();
            by_energy.sort_by(|a, b| b.energy.total_cmp(&a.energy));
            let mut kept: Vec<&Mode> = Vec::new();
            for m in by_energy {
                if kept.len() < 16 && kept.iter().all(|k| (m.hertz / k.hertz - 1.0).abs() > 0.02) {
                    kept.push(m);
                }
            }
            kept.sort_by(|a, b| a.hertz.total_cmp(&b.hertz));
            model.hertz = kept.iter().map(|m| m.hertz).collect();
            model.levels = kept.iter().map(|m| (m.energy / strongest).sqrt()).collect();
            model.lowest = model.hertz.iter().copied().fold(f64::INFINITY, f64::min);
            model.pitch = (12.0 * (model.lowest / 440.0).log2() + 69.0 - f64::from(key)) as f32;
        }
        model.sustain = Some(Sustain {
            kind,
            first: if kind == Kind::Bowed { 0.5 } else { 0.7 },
            second: if kind == Kind::Bowed { 0.5 } else { 3000.0 },
            decay: if kind == Kind::Tone { 60.0 } else { 2.0 },
            top: if kind == Kind::Tone { 60.0 } else { 2.0 },
            body,
            reed,
            vibrato_hertz,
            vibrato_cents,
            attack: shape.attack,
            release: release_of(&x, rate, model.hold),
            body_db: -6.0,
        });
        // Its string's or tube's brightness from three starts, each with its tone fitted, the
        // nearest kept: fitting alone can settle on a dull string brightened by the tone.
        let mut best: Option<(f64, Model)> = None;
        for share in [0.1, 0.35, 1.0] {
            let mut trial = model.clone();
            if let Some(s) = &mut trial.sustain {
                s.top = s.decay * share;
            }
            level_whole(&mut trial, &x, rate)?;
            fit_tone(&mut trial, &x, rate)?;
            let apart = heard_apart(&trial, &x, &noise, rate)?;
            if best.as_ref().is_none_or(|b| apart < b.0) {
                best = Some((apart, trial));
            }
        }
        if let Some((_, m)) = best {
            model = m;
        }
        let controls = sustain_controls(kind);
        progress(&format!("Fitting {} controls to it.", controls.len()));
        mutate(&mut model, &controls, options.seed);
        (began, ended) = refine(&mut model, &controls, &x, &noise, rate, options.budget, options.seed, progress)?;
        fit_tone(&mut model, &x, rate)?;
        level_whole(&mut model, &x, rate)?;
        report.push(
            "A bowed or blown sound is matched in its pitch, harmonics, body, and vibrato, not in every breath and scrape: expect it to be approximate."
                .into(),
        );
    }
    // The recording's tone through time, for whatever is not additive.
    let toned = options.tune.tone_match || options.engine == Engine::Noise;
    if !matches!(options.engine, Engine::Additive | Engine::Layers) && toned && std::env::var_os("CALMSYNTH_IMITATE_NOBODY").is_none() {
        progress("Matching its tone through time.");
        if let Some(gained) = add_body(&mut model, &x, &noise, rate, std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some())? {
            report.push(format!(
                "It sounds through the recording's tone, band by band every few milliseconds, a filter table it moves through as it plays: {gained:.1} dB nearer. The tone match macro sets how much."
            ));
        }
    }
    // As loud as the recording, where that is no further from it: a short sound of noise, its
    // energy all in a few moments, can be nearer as heard a little quieter or louder.
    let (gain_db, before) = (model.gain_db, heard_apart(&model, &x, &noise, rate)?);
    level_whole(&mut model, &x, rate)?;
    if heard_apart(&model, &x, &noise, rate)? > before {
        model.gain_db = gain_db;
    }
    with_register(&mut model);
    keep_headroom(&mut model, rate, std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some())?;
    // How alike: heard apart over the whole sound, as `fit` reports.
    let document = model.document(Heard::All)?;
    let y = played(&document, model.key, model.hold, rate, seconds)?;
    let as_f32 = |v: &[f64]| v.iter().map(|&s| s as f32).collect::<Vec<f32>>();
    let heard_db = crate::regions::regions(&as_f32(&with_noise(&y, &noise)), &as_f32(&x), rate as u32).mean_db;
    if std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some() {
        eprintln!("final: began {began:.2}, ended {ended:.2}, heard apart {:.2}, regions {heard_db:.2}", heard_apart(&model, &x, &noise, rate)?);
    }
    if let Some(folder) = std::env::var_os("CALMSYNTH_IMITATE_DEBUG") {
        let folder = std::path::PathBuf::from(folder);
        if folder.is_dir() {
            let (a, b) = (as_f32(&x), as_f32(&with_noise(&y, &noise)));
            let _ = calmsynth_render::wav::write(&folder.join("target.wav"), rate as u32, &a, &a);
            let _ = calmsynth_render::wav::write(&folder.join("patch.wav"), rate as u32, &b, &b);
        }
    }
    if began > 0.0 && ended < began {
        report.push(format!("Fitting brought it {:.0} percent nearer.", 100.0 * (1.0 - ended / began)));
    }
    report.push(format!("It is {}: {heard_db:.1} dB apart on average, band by band and moment by moment.", verdict(heard_db)));
    if options.engine == Engine::Physical && kind == Kind::Struck && !pitched {
        report.push("Its modes keep their ratios at every key, so other keys play the same object larger or smaller.".into());
    }
    model.description = format!(
        "Imitated from a recording by CalmSynth's imitate: every sound here is synthesized, from {}. {}",
        match (options.engine, kind) {
            (Engine::Fm, _) => "the classic FM kit, two stacks of two operators",
            (Engine::Analog, _) => "two basic waves and noise through a resonant low pass",
            (Engine::Additive, _) => "the recording's partials, each following its measured level and pitch through time, and noise for what they leave out",
            (Engine::Noise, _) => "white noise through a filter table that follows the recording's spectrum through time",
            (Engine::Wavetable, _) => "a wavetable oscillator scanning single cycles of the recording's harmonics through time",
            (Engine::Kit, _) => "the sound script kit, its nearest blueprint",
            (Engine::Sequence, _) => "its notes, each a stretch of two tables of partials",
            (Engine::Layers, _) => "layers: an oscillator to each tone that moves, and another engine for what they leave",
            (Engine::Best, _) => "the nearest of its engines",
            (_, kind) => match kind {
            Kind::Struck => "a mallet into resonators of the recording's modes",
            Kind::Bowed => "a bow on a string through a body",
            Kind::Blown => "a breath in a tube through a body",
            Kind::Tone => "a mallet into resonators that ring while the key is held, as a tuning fork does",
            },
        },
        // The patch's key, which a followed pitch, a sound with no pitch, or a tuned one moved in
        // octaves puts elsewhere than its loudest mode's.
        format!("It plays as recorded at {}, velocity {:.0}.", key_name(model.key), f64::from(VELOCITY) * 127.0)
    );
    if std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some() {
        use std::sync::atomic::Ordering::Relaxed;
        eprintln!(
            "timing: {} heard renders, document {:.2} s, render {:.2} s, measure {:.2} s (thread time)",
            RENDERS.load(Relaxed),
            DOC_NS.load(Relaxed) as f64 * 1e-9,
            RENDER_NS.load(Relaxed) as f64 * 1e-9,
            MEASURE_NS.load(Relaxed) as f64 * 1e-9
        );
    }
    if let (Some(hertz), false) = (tuned, part) {
        // Fitted at the recording's own pitch, and tuned from there.
        let off = 69.0 + 12.0 * (hertz / 440.0).log2() - f64::from(model.key);
        model.pitch -= off as f32;
        // And turned down, for the chords an instrument is played in.
        model.gain_db -= 6.0;
        report.retain(|l| !l.starts_with("It plays as recorded at") && !l.starts_with("It has no pitch of its own"));
        report.push(format!(
            "It is an instrument in tune at every key: {} is its own pitch, {:.0} cents from the recording's.",
            key_name(model.key),
            100.0 * off.abs()
        ));
    }
    if options.sustain && !part && sustain(&mut model) {
        report.push("Held, it goes on at the tone it has just after its attack, and dies away when its key is let go.".into());
    }
    if tuned.is_some() && !part {
        // Heard as it is played, and what is left of its mistuning taken off: a fit may sit a few
        // cents from the recording, where its pitch drifts.
        let y = played(&model.document(Heard::All)?, model.key, 0.5, rate, 0.5)?;
        let wanted = 440.0 * ((f64::from(model.key) - 69.0) / 12.0).exp2();
        let (from, to) = if options.sustain { (0.15, 0.45) } else { (0.005, 0.105) };
        if let Some(off) = notes::pitch_between(&y, rate, from, to).map(|h| 12.0 * (h / wanted).log2()).filter(|off| off.abs() < 0.5) {
            model.pitch -= off as f32;
        }
    }
    let (document, text) = model.text()?;
    let _ = LN_10;
    Ok(Imitation {
        document,
        text,
        said: report,
        key: model.key,
        heard_db,
        engine: options.engine,
        heard: as_f32(&y),
        recording: as_f32(&x),
        others: Vec::new(),
        notes: Vec::new(),
        model,
    })
}

// ---------------------------------------------------------------------------------------------
// Synthesizers: the recording played by an oscillator of CalmSynth's own, FM or analog, its
// controls fitted, where the player asks for that in place of the physical models.

/// What plays the imitation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    /// Each of the others in turn, the nearest kept.
    Best,
    /// The physical models: a mallet into resonators, a bow, a breath, as the sound is.
    Physical,
    /// The classic FM kit: two stacks of two operators, the modulation index on an envelope.
    Fm,
    /// Basic waves, two of them, and noise, through a resonant low pass with its own envelope.
    Analog,
    /// The recording's own partials, each with its own level, tuning, and envelope, and a noise.
    Additive,
    /// White noise through a filter table that follows the recording's spectrum through time.
    Noise,
    /// A wavetable oscillator scanning single cycles of the recording's harmonics through time.
    Wavetable,
    /// The sound script kit: the nearest of its blueprints by ear, pitched, through its tone.
    Kit,
    /// In parts: an oscillator to each tone that moves, and what plays the rest nearest.
    Layers,
    /// Note by note: each of a jingle's notes on a key of its own, and all in a sequence.
    Sequence,
}

impl Engine {
    pub fn parse(text: &str) -> Result<Self, String> {
        match text.trim().to_ascii_lowercase().as_str() {
            "best" | "best of all" | "all" | "auto" | "automatic" => Ok(Self::Best),
            "physical" | "physical models" | "models" => Ok(Self::Physical),
            "fm" | "classic fm" | "frequency modulation" => Ok(Self::Fm),
            "analog" | "analogue" | "basic waves" | "subtractive" | "va" => Ok(Self::Analog),
            "additive" | "partials" | "harmonics" | "resynthesis" => Ok(Self::Additive),
            "noise" | "shaped noise" | "filtered noise" => Ok(Self::Noise),
            "wavetable" | "wavetables" | "wave table" => Ok(Self::Wavetable),
            "kit" | "sound script" | "script" | "foley" | "sfx" => Ok(Self::Kit),
            "layers" | "layered" | "hybrid" | "parts" => Ok(Self::Layers),
            "sequence" | "sequencer" | "notes" | "jingle" => Ok(Self::Sequence),
            _ => Err(format!("\"{text}\" is not an engine: best, layers, sequence, additive, physical, fm, analog, noise, wavetable, or kit")),
        }
    }

    /// Its name as `--engine` takes it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Best => "best",
            Self::Physical => "physical",
            Self::Fm => "fm",
            Self::Analog => "analog",
            Self::Additive => "additive",
            Self::Noise => "noise",
            Self::Wavetable => "wavetable",
            Self::Kit => "kit",
            Self::Layers => "layers",
            Self::Sequence => "sequence",
        }
    }

    fn words(self) -> &'static str {
        match self {
            Self::Sequence => "a sequence, each of its notes on a key of its own",
            Self::Layers => "layers, an oscillator to each tone that moves and another engine for the rest",
            Self::Best => "the nearest of them all",
            Self::Physical => "physical models",
            Self::Fm => "the classic FM kit",
            Self::Analog => "basic waves through a filter",
            Self::Additive => "its own partials, each following its level and pitch through time",
            Self::Noise => "noise shaped by its spectrum through time",
            Self::Wavetable => "a wavetable of its harmonics through time",
            Self::Kit => "the sound script kit's nearest blueprint",
        }
    }
}

/// A synthesizer's controls, by their places in [`Synth::p`].
mod at {
    pub const ATTACK: usize = 0;
    pub const DECAY: usize = 1;
    pub const SUSTAIN: usize = 2;
    pub const RELEASE: usize = 3;
    // Analog.
    pub const CUTOFF: usize = 4;
    pub const Q: usize = 5;
    pub const OPENING: usize = 6;
    pub const FILTER_DECAY: usize = 7;
    pub const FILTER_SUSTAIN: usize = 8;
    pub const NOISE_DB: usize = 9;
    pub const SECOND: usize = 10;
    pub const DETUNE: usize = 11;
    // The sound script kit: its pitch in semitones.
    pub const KIT_PITCH: usize = 4;
    // FM.
    pub const RATIO_2: usize = 4;
    pub const INDEX_2: usize = 5;
    pub const SWEEP_2: usize = 6;
    pub const INDEX_DECAY: usize = 7;
    pub const FEEDBACK: usize = 8;
    pub const RATIO_3: usize = 9;
    pub const LEVEL_3: usize = 10;
    pub const RATIO_4: usize = 11;
    pub const INDEX_4: usize = 12;
    // Both.
    pub const ROOM_DECAY: usize = 13;
    pub const ROOM_MIX: usize = 14;
    // FM's second stack: its carrier's own envelope, and its modulator's sweep.
    pub const DECAY_3: usize = 15;
    pub const SUSTAIN_3: usize = 16;
    pub const SWEEP_4: usize = 17;
    pub const INDEX_DECAY_4: usize = 18;
    // Additive's partials let go: the release at the lowest, and how it changes an octave up.
    pub const LET_GO: usize = 19;
    pub const LET_GO_RATIO: usize = 20;
    pub const COUNT: usize = 21;
}

#[derive(Clone, Debug)]
struct Synth {
    engine: Engine,
    /// The analog oscillators' wave.
    shape: &'static str,
    p: Vec<f64>,
    vibrato_hertz: f64,
    vibrato_cents: f64,
    /// The additive engine's partials.
    partials: Vec<Partial>,
    /// The additive engine's partials' levels through time, a frame of the table every so
    /// often while the key is held, partial k its harmonic k + 1 (`frames`).
    table: Option<Arc<Wavetable>>,
    /// The seconds the table is played through in.
    scan: f64,
    /// Where a held sound's table loops while the key is held past its end, from 0 to 1 across
    /// it; and where one that falls away has none, the seconds it falls 60 dB in once past it.
    looped: Option<(f64, f64)>,
    tail: f64,
    /// The noise beside the partials: a guide of one sine to each band of a vocoder, at the
    /// band's level through time, which shapes white noise; and the bands' middles, in hertz.
    noise_table: Option<Arc<Wavetable>>,
    noise_hertz: Vec<f64>,
    /// How much faster the table plays above its root and slower below it.
    time_tracking: f64,
    /// How much faster the partials' balance moves through the table above its root and slower
    /// below it, the note lasting as long (wavetable (additive), timbre tracking).
    timbre_tracking: f64,
    /// The attack beside the partials: sines at fixed pitches, a frame a millisecond over its
    /// first few tens of milliseconds, for the click or scrape at its start that the partials
    /// and the noise smear; their hertz, and the seconds the table plays through in.
    attack_table: Option<Arc<Wavetable>>,
    attack_hertz: Vec<f64>,
    attack_seconds: f64,
    /// How its harmonics change as it is played higher or lower, learnt from real instruments
    /// like it: each harmonic's change in dB every three semitones from three octaves below its
    /// root to three above (register.rs); empty for none. Put in the table's last frames once
    /// the fit is done, the register frames setting saying how many.
    register: Vec<[f32; register::HARMONICS]>,
    register_frames: usize,
    /// The table's pitch through time, frame by frame, in octaves from the root, where it
    /// follows a pitch that moves; empty where it does not.
    bends: Vec<f64>,
    /// How much of its body the table keeps where it was as it is played higher or lower: all of
    /// it for a struck harmonic sound or a voice, whose levels a body or a mouth shaped, three
    /// quarters for a held instrument's harmonics; none for modes, each its own resonance, which
    /// move together as a smaller or larger body's would.
    formants: f64,
}

const SHAPES: [&str; 4] = ["saw", "square", "triangle", "sine"];

impl Model {
    /// The noise beside the partials: many sines close together in pitch, each wandering about
    /// its place by up to a semitone, smoothly and on a path of its own, at the level the
    /// recording's noise has there through time; played at the same frequencies whatever the key,
    /// as a breath or a scrape is, and never jumping, so that played far down it does not crackle.
    #[allow(clippy::type_complexity)]
    fn noise_layer(
        &self,
        s: &Synth,
        release: f64,
        modules: &mut Vec<Value>,
        wires: &mut Vec<Value>,
        macros: &mut Vec<(&'static str, Vec<(&'static str, &'static str, f64, f64)>)>,
    ) {
        let ratios: Vec<f64> = s.noise_hertz.iter().map(|f| f / self.lowest).collect();
        modules.push(module(
            "additive/wavetable",
            "noise sines",
            "per_voice",
            json!({
                "partials": ratios.len().max(1),
                "table": { "name": "noise", "table": usize::from(s.table.is_some()) },
                "one shot": self.once,
                "ratio formula": table_formula(&ratios),
            }),
            json!({
                "pitch": 12.0 * (self.lowest / 440.0).log2(), "level": 1.0, "frame": 0.0, "scan": s.scan,
                "loop start": s.looped.map_or(0.0, |l| l.0), "loop end": s.looped.map_or(0.0, |l| l.1), "tail decay": s.tail,
            }),
        ));
        // At the pitch measured whatever the key: the key's own pitch taken back off.
        modules.push(module("modulation", "noise stays", "follow", json!({ "highest": 58.0, "lowest": -69.0 }), json!({ "minimum": 69.0, "maximum": -58.0 })));
        wires.push(wire(("note", "pitch"), ("noise stays", "signal"), "adds"));
        wires.push(wire(("noise stays", "modulation"), ("noise sines", "pitch"), "adds"));
        modules.push(module(
            "flutter",
            "noise wander",
            "per_voice",
            json!({}),
            json!({ "depth": NOISE_WANDER.0, "pitch": NOISE_WANDER.1, "rate": NOISE_WANDER.2, "ratio": 1.0, "pivot": 1000.0 }),
        ));
        modules.push(module(
            "envelopes",
            "noise letting go",
            "per_voice",
            json!({}),
            json!({ "attack": 0.0, "decay": 1.0, "sustain": 1.0, "release": release, "ratio": 1.0, "pivot": self.lowest }),
        ));
        modules.push(module("render", "noise render", "per_voice", json!({}), json!({})));
        wires.push(wire(("noise sines", "partials"), ("noise wander", "partials"), "adds"));
        wires.push(wire(("noise wander", "partials"), ("noise letting go", "partials"), "adds"));
        wires.push(wire(("noise letting go", "partials"), ("noise render", "partials"), "adds"));
        wires.push(wire(("noise render", "audio"), ("voice sum", "audio"), "adds"));
        macros.push(("texture", vec![("noise sines", "level", 0.0, 4.0)]));
    }

    /// The attack beside the partials: its sines at their pitches whatever the key, played
    /// through once, at the recording's pace.
    #[allow(clippy::type_complexity)]
    fn attack_layer(
        &self,
        s: &Synth,
        modules: &mut Vec<Value>,
        wires: &mut Vec<Value>,
        macros: &mut Vec<(&'static str, Vec<(&'static str, &'static str, f64, f64)>)>,
    ) {
        let ratios: Vec<f64> = s.attack_hertz.iter().map(|f| f / self.lowest).collect();
        let at = usize::from(s.table.is_some()) + usize::from(s.noise_table.is_some());
        modules.push(module(
            "additive/wavetable",
            "attack sines",
            "per_voice",
            json!({
                "partials": ratios.len().max(1),
                "table": { "name": "attack", "table": at },
                "one shot": true,
                "ratio formula": table_formula(&ratios),
            }),
            json!({ "pitch": 12.0 * (self.lowest / 440.0).log2(), "level": 1.0, "frame": 0.0, "scan": s.attack_seconds }),
        ));
        modules.push(module("modulation", "attack stays", "follow", json!({ "highest": 58.0, "lowest": -69.0 }), json!({ "minimum": 69.0, "maximum": -58.0 })));
        wires.push(wire(("note", "pitch"), ("attack stays", "signal"), "adds"));
        wires.push(wire(("attack stays", "modulation"), ("attack sines", "pitch"), "adds"));
        modules.push(module("render", "attack render", "per_voice", json!({}), json!({})));
        wires.push(wire(("attack sines", "partials"), ("attack render", "partials"), "adds"));
        wires.push(wire(("attack render", "audio"), ("voice sum", "audio"), "adds"));
        macros.push(("click", vec![("attack sines", "level", 0.0, 3.0)]));
    }

    /// The noise beside the partials, for what they leave out, where it is heard.
    #[allow(clippy::type_complexity)]
    fn breath(
        &self,
        p: &[f64],
        modules: &mut Vec<Value>,
        wires: &mut Vec<Value>,
        macros: &mut Vec<(&'static str, Vec<(&'static str, &'static str, f64, f64)>)>,
    ) {
        if p[at::NOISE_DB] > -59.0 {
            modules.push(module("noise", "breath", "per_voice", json!({ "colour": "white" }), json!({})));
            modules.push(module(
                "filter",
                "breath colour",
                "per_voice",
                json!({ "response": "band pass", "key tracking": 0.0 }),
                json!({ "cutoff": (p[at::CUTOFF] * 440.0).min(20_000.0), "Q": p[at::Q], "minimixer output dB": p[at::NOISE_DB] }),
            ));
            modules.push(module(
                "envelope",
                "breath env",
                "per_voice",
                json!({ "mode": "gated", "decay shape": "exponential", "release shape": "exponential" }),
                json!({ "attack": p[at::ATTACK], "hold": 0.0, "decay": p[at::DECAY], "sustain": p[at::SUSTAIN], "release": p[at::RELEASE] }),
            ));
            wires.push(wire(("breath", "audio"), ("breath colour", "audio"), "adds"));
            wires.push(wire(("breath colour", "audio"), ("voice sum", "audio"), "adds"));
            modulate(modules, wires, "breath shape", ("breath env", "level"), ("breath colour", "minimixer output amplitude"), (0.0, 1.0), "multiplies");
            macros.push(("noise", vec![("breath colour", "minimixer output dB", 0.0, 18.0)]));
        }
    }

    #[allow(clippy::type_complexity)]
    fn synthesized(
        &self,
        s: &Synth,
        modules: &mut Vec<Value>,
        wires: &mut Vec<Value>,
        macros: &mut Vec<(&'static str, Vec<(&'static str, &'static str, f64, f64)>)>,
    ) {
        let p = &s.p;
        let source = match s.engine {
            Engine::Noise => {
                // All its shape is the spectrum's (the body), which follows the recording.
                modules.push(module("noise", "noise", "per_voice", json!({ "colour": "white" }), json!({})));
                "noise"
            }
            Engine::Wavetable => {
                modules.push(module(
                    "wavetable",
                    "wavetable",
                    "per_voice",
                    json!({ "table": { "name": "measured", "table": 0 }, "key tracking": 1.0, "retrigger": "every note" }),
                    json!({ "pitch": self.pitch, "frame": 0.0 }),
                ));
                // Through the table at the recording's pace, first frame to last, while held.
                modules.push(module(
                    "envelope",
                    "scan",
                    "per_voice",
                    json!({ "mode": "gated" }),
                    json!({ "attack": s.scan, "attack halfway": 0.5, "hold": 0.0, "decay": 0.0, "sustain": 1.0, "release": 60.0 }),
                ));
                modulate(modules, wires, "scan shape", ("scan", "level"), ("wavetable", "frame"), (0.0, 1.0), "adds");
                self.breath(p, modules, wires, macros);
                "wavetable"
            }
            Engine::Kit => {
                modules.push(module("sound script", "kit", "per_voice", json!({ "blueprint": s.shape }), json!({ "pitch": p[at::KIT_PITCH] })));
                // Played away from its key, every body in it moves as far.
                let key = f64::from(self.key);
                modulate(modules, wires, "kit key", ("note", "key"), ("kit", "pitch"), (-key, 127.0 - key), "adds");
                macros.push(("pitch", vec![("kit", "pitch", -24.0, 24.0)]));
                "kit"
            }
            Engine::Fm => {
                modules.push(module(
                    "classic FM",
                    "fm",
                    "per_voice",
                    json!({
                        "laws": "free",
                        "operators": 4,
                        "retrigger": "every note",
                        "operator 1 destination": "output",
                        "operator 2 destination": "operator 1",
                        "operator 3 destination": "output",
                        "operator 4 destination": "operator 3",
                        "operator 1 fixed": false, "operator 2 fixed": false, "operator 3 fixed": false, "operator 4 fixed": false,
                        "operator 1 wave": "sine", "operator 2 wave": "sine", "operator 3 wave": "sine", "operator 4 wave": "sine",
                        "operator 1 feedback from": "itself", "operator 2 feedback from": "itself",
                        "operator 3 feedback from": "itself", "operator 4 feedback from": "itself",
                    }),
                    json!({
                        "pitch": self.pitch,
                        "operator 1 ratio": 1.0, "operator 1 index": 1.0,
                        "operator 2 ratio": p[at::RATIO_2], "operator 2 index": p[at::INDEX_2], "operator 2 feedback": p[at::FEEDBACK],
                        "operator 3 ratio": p[at::RATIO_3], "operator 3 index": 0.0,
                        "operator 4 ratio": p[at::RATIO_4], "operator 4 index": p[at::INDEX_4],
                    }),
                ));
                modules.push(module(
                    "envelope",
                    "index env",
                    "per_voice",
                    json!({ "mode": "gated", "decay shape": "exponential", "release shape": "exponential" }),
                    json!({ "attack": 0.0, "hold": 0.0, "decay": p[at::INDEX_DECAY], "sustain": 0.0, "release": p[at::RELEASE] }),
                ));
                modulate(modules, wires, "index sweep", ("index env", "level"), ("fm", "operator 2 index"), (0.0, p[at::SWEEP_2]), "adds");
                modules.push(module(
                    "envelope",
                    "stack 2 env",
                    "per_voice",
                    json!({ "mode": "gated", "decay shape": "exponential", "release shape": "exponential" }),
                    json!({ "attack": 0.0, "hold": 0.0, "decay": p[at::DECAY_3], "sustain": p[at::SUSTAIN_3], "release": p[at::RELEASE] }),
                ));
                modulate(modules, wires, "stack 2 level", ("stack 2 env", "level"), ("fm", "operator 3 index"), (0.0, p[at::LEVEL_3]), "adds");
                modules.push(module(
                    "envelope",
                    "index env 2",
                    "per_voice",
                    json!({ "mode": "gated", "decay shape": "exponential", "release shape": "exponential" }),
                    json!({ "attack": 0.0, "hold": 0.0, "decay": p[at::INDEX_DECAY_4], "sustain": 0.0, "release": p[at::RELEASE] }),
                ));
                modulate(modules, wires, "index sweep 2", ("index env 2", "level"), ("fm", "operator 4 index"), (0.0, p[at::SWEEP_4]), "adds");
                macros.push(("index", vec![("fm", "operator 2 index", 0.0, 2.0 * p[at::INDEX_2] + 2.0)]));
                self.breath(p, modules, wires, macros);
                "fm"
            }
            Engine::Additive if s.table.is_some() => {
                let ratios: Vec<f64> = s.partials.iter().map(|q| q.ratio).collect();
                modules.push(module(
                    "additive/wavetable",
                    "partials",
                    "per_voice",
                    json!({
                        "partials": s.partials.len().max(1),
                        "table": { "name": "measured", "table": 0 },
                        "ratio formula": table_formula(&ratios),
                        // Its body kept where it was as it is played higher or lower.
                        "root": self.lowest,
                        "pitch track": !s.bends.is_empty(),
                        "one shot": self.once,
                        "register frames": s.register_frames,
                    }),
                    json!({
                        "pitch": self.pitch, "level": 1.0, "frame": 0.0, "scan": s.scan, "formants": s.formants,
                        "loop start": s.looped.map_or(0.0, |l| l.0), "loop end": s.looped.map_or(0.0, |l| l.1), "tail decay": s.tail,
                        "time tracking": s.time_tracking, "timbre tracking": s.timbre_tracking,
                    }),
                ));
                // What the table cannot say: how each partial dies once the key is up.
                let (release, ratio) = if self.once { (once_release(s.scan), 1.0) } else { (p[at::LET_GO], p[at::LET_GO_RATIO]) };
                modules.push(module(
                    "envelopes",
                    "letting go",
                    "per_voice",
                    json!({}),
                    json!({ "attack": 0.0, "decay": 1.0, "sustain": 1.0, "release": release, "ratio": ratio, "pivot": self.lowest }),
                ));
                wires.push(wire(("partials", "partials"), ("letting go", "partials"), "adds"));
                modules.push(module("tilt", "tilt", "per_voice", json!({}), json!({ "tilt": 0.0, "pivot": self.lowest })));
                wires.push(wire(("letting go", "partials"), ("tilt", "partials"), "adds"));
                // Played softer, quieter and darker; harder, a little louder and brighter: as it
                // was at the velocity it is measured at, 0.8.
                modulate(modules, wires, "velocity brightness", ("note", "velocity"), ("tilt", "tilt"), (-6.0, 1.5), "adds");
                modulate(modules, wires, "velocity level", ("note", "velocity"), ("partials", "level"), (0.25, 1.1875), "multiplies");
                modules.push(module("render", "render", "per_voice", json!({}), json!({})));
                wires.push(wire(("tilt", "partials"), ("render", "partials"), "adds"));
                if s.noise_table.is_some() {
                    self.noise_layer(s, release, modules, wires, macros);
                }
                if s.attack_table.is_some() {
                    self.attack_layer(s, modules, wires, macros);
                }
                self.breath(p, modules, wires, macros);
                macros.push(("brightness", vec![("tilt", "tilt", 0.0, 12.0)]));
                macros.push(("release", vec![("letting go", "release", 0.0, 2.0 * release)]));
                // At 0 it lasts as long at every key; at 1 an octave up is through in half the
                // time, as a sample played faster or a smaller bar.
                macros.push(("length follows pitch", vec![("partials", "time tracking", 0.0, 1.0)]));
                "render"
            }
            Engine::Additive => {
                let ratios: Vec<f64> = s.partials.iter().map(|q| q.ratio).collect();
                let levels: Vec<f64> = s.partials.iter().map(|q| q.level).collect();
                modules.push(module(
                    "harmonics",
                    "partials",
                    "per_voice",
                    json!({
                        "shape": "formula",
                        "partials": s.partials.len().max(1),
                        "ratio formula": table_formula(&ratios),
                        "level formula": table_formula(&levels),
                    }),
                    json!({ "pitch": self.pitch, "level": 1.0 }),
                ));
                let mut last = "partials".to_string();
                for (numbers, q) in envelope_groups(&s.partials, self.hold) {
                    let name = format!("envelope {numbers}");
                    modules.push(module(
                        "envelopes",
                        &name,
                        "per_voice",
                        json!({ "choose": "by number", "numbers": numbers, "invert": false }),
                        json!({
                            "attack": q.attack, "decay": q.decay, "sustain": q.sustain, "release": q.release,
                            "ratio": 1.0, "pivot": 1000.0,
                        }),
                    ));
                    wires.push(wire((&last, "partials"), (&name, "partials"), "adds"));
                    last = name;
                }
                modules.push(module("tilt", "tilt", "per_voice", json!({}), json!({ "tilt": 0.0, "pivot": self.lowest })));
                wires.push(wire((&last, "partials"), ("tilt", "partials"), "adds"));
                modules.push(module("render", "render", "per_voice", json!({}), json!({})));
                wires.push(wire(("tilt", "partials"), ("render", "partials"), "adds"));
                self.breath(p, modules, wires, macros);
                macros.push(("brightness", vec![("tilt", "tilt", 0.0, 12.0)]));
                "render"
            }
            _ => {
                for (name, level, detune) in [("osc 1", 1.0, 0.0), ("osc 2", p[at::SECOND], p[at::DETUNE])] {
                    modules.push(module(
                        "basic waves",
                        name,
                        "per_voice",
                        json!({ "shape": s.shape, "key tracking": 1.0, "edge smoothing": "smooth", "retrigger": "free running" }),
                        json!({ "pitch": f64::from(self.pitch) + detune / 100.0, "minimixer output amplitude": level }),
                    ));
                }
                modules.push(module("noise", "noise", "per_voice", json!({ "colour": "white" }), json!({ "minimixer output dB": p[at::NOISE_DB] })));
                modules.push(module(
                    "filter",
                    "filter",
                    "per_voice",
                    json!({ "response": "low pass", "key tracking": 1.0 }),
                    json!({ "cutoff": (p[at::CUTOFF] * 440.0).min(20_000.0), "Q": p[at::Q] }),
                ));
                for from in ["osc 1", "osc 2", "noise"] {
                    wires.push(wire((from, "audio"), ("filter", "audio"), "adds"));
                }
                modules.push(module(
                    "envelope",
                    "filter env",
                    "per_voice",
                    json!({ "mode": "gated", "decay shape": "exponential", "release shape": "exponential" }),
                    json!({ "attack": p[at::ATTACK] * 0.5, "hold": 0.0, "decay": p[at::FILTER_DECAY], "sustain": p[at::FILTER_SUSTAIN], "release": p[at::RELEASE] }),
                ));
                modulate(modules, wires, "filter opening", ("filter env", "level"), ("filter", "cutoff"), (0.0, p[at::OPENING] * 440.0), "adds");
                macros.push(("brightness", vec![("filter", "cutoff", 0.0, 2.0 * p[at::CUTOFF] * 440.0)]));
                "filter"
            }
        };
        let last = self.tone_chain(source, modules, wires);
        modules.push(module(
            "envelope",
            "amp env",
            "per_voice",
            json!({ "mode": "gated", "decay shape": "exponential", "release shape": "exponential" }),
            if s.engine == Engine::Additive {
                // The partials have their own envelopes; this one is there for the macros.
                json!({ "attack": 0.0, "hold": 0.0, "decay": 1.0, "sustain": 1.0, "release": 30.0 })
            } else if s.engine == Engine::Wavetable {
                // The table holds its loudness through time; past it, held, it falls on as it
                // was falling, or holds where it sustains.
                json!({ "attack": 0.001, "hold": s.scan, "decay": s.tail.max(0.01), "sustain": p[at::SUSTAIN], "release": p[at::RELEASE] })
            } else {
                json!({ "attack": p[at::ATTACK], "hold": 0.0, "decay": p[at::DECAY], "sustain": p[at::SUSTAIN], "release": p[at::RELEASE] })
            },
        ));
        let (shaped, input) =
            if s.engine == Engine::Additive { ("partials", "level") } else { (last.as_str(), "minimixer output amplitude") };
        modulate(modules, wires, "amp shape", ("amp env", "level"), (shaped, input), (0.0, 1.0), "multiplies");
        if s.vibrato_cents > 1.0 {
            modules.push(module(
                "basic waves",
                "vibrato",
                "per_voice",
                json!({ "shape": "sine", "key tracking": 0.0 }),
                json!({ "frequency": s.vibrato_hertz }),
            ));
            let depth = (-s.vibrato_cents / 100.0, s.vibrato_cents / 100.0);
            if s.engine == Engine::Additive {
                modulate(modules, wires, "vibrato depth", ("vibrato", "audio"), ("partials", "pitch"), depth, "adds");
            } else if s.engine == Engine::Fm {
                modulate(modules, wires, "vibrato depth", ("vibrato", "audio"), ("fm", "pitch"), depth, "adds");
            } else {
                modulate(modules, wires, "vibrato depth", ("vibrato", "audio"), ("osc 1", "pitch"), depth, "adds");
                modulate(modules, wires, "vibrato depth 2", ("vibrato", "audio"), ("osc 2", "pitch"), depth, "adds");
            }
        }
        macros.push(("attack", vec![("amp env", "attack", 0.0, 1.0)]));
        if s.engine != Engine::Additive {
            macros.push(("release", vec![("amp env", "release", 0.0, 3.0)]));
        }
    }
}

/// A little random number source, the same for the same seed.
struct Rolls(u64);

impl Rolls {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    /// From 0 to 1.
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Of what is ranked best first, the first for seed 1, and for any other a pick that
    /// favours the nearer.
    fn pick(&mut self, seed: u64, count: usize) -> usize {
        if seed == 1 || count <= 1 {
            return 0;
        }
        let u = self.next();
        ((u * u * count as f64) as usize).min(count - 1)
    }
}

fn synth_control(index: usize, low: f64, high: f64, ratio: bool) -> Control {
    Control {
        get: |m, i| m.synth.as_ref().map_or(0.0, |s| s.p[i]),
        set: |m, i, v| {
            if let Some(s) = &mut m.synth {
                s.p[i] = v;
            }
        },
        index,
        low,
        high,
        ratio,
    }
}

fn synth_controls(engine: Engine, held: bool, harmonic: bool, seconds: f64, p: &[f64]) -> Vec<Control> {
    // The loudness's times as measured, moved no more than four times either way: a fit by ear
    // left free shortened a pluck's decay to a click turned up 50 dB, all hiss.
    let near = |index: usize, low: f64, high: f64| {
        let v = p[index].clamp(low, high);
        synth_control(index, (v / 4.0).max(low), (v * 4.0).min(high), true)
    };
    let mut c = vec![
        near(at::ATTACK, 0.001, 2.0),
        near(at::DECAY, 0.01, 30.0),
        near(at::RELEASE, 0.01, 10.0),
        synth_control(at::ROOM_DECAY, 0.2, 8.0, true),
        synth_control(at::ROOM_MIX, 0.0, 0.8, false),
        // How long the shot was played: the key let go.
        Control {
            get: |m, _| m.hold,
            set: |m, _, v| m.hold = v,
            index: 0,
            low: 0.03,
            high: seconds.max(0.06),
            ratio: true,
        },
    ];
    if held {
        c.push(synth_control(at::SUSTAIN, 0.0, 1.0, false));
    }
    match engine {
        Engine::Fm => {
            c.push(synth_control(at::INDEX_2, 0.0, 15.0, false));
            c.push(synth_control(at::SWEEP_2, 0.0, 20.0, false));
            c.push(synth_control(at::INDEX_DECAY, 0.005, 10.0, true));
            c.push(synth_control(at::FEEDBACK, 0.0, 1.0, false));
            c.push(synth_control(at::LEVEL_3, 0.0, 1.0, false));
            c.push(synth_control(at::INDEX_4, 0.0, 15.0, false));
            c.push(synth_control(at::DECAY_3, 0.01, 30.0, true));
            c.push(synth_control(at::SWEEP_4, 0.0, 20.0, false));
            c.push(synth_control(at::INDEX_DECAY_4, 0.005, 10.0, true));
            c.push(synth_control(at::NOISE_DB, -60.0, 0.0, false));
            c.push(synth_control(at::CUTOFF, 0.25, 40.0, true));
            c.push(synth_control(at::Q, 0.3, 8.0, true));
            if held {
                c.push(synth_control(at::SUSTAIN_3, 0.0, 1.0, false));
            }
            if !harmonic {
                c.push(synth_control(at::RATIO_2, 0.25, 16.0, true));
                c.push(synth_control(at::RATIO_3, 0.25, 16.0, true));
            }
        }
        _ => {
            c.push(synth_control(at::CUTOFF, 0.25, 45.0, true));
            c.push(synth_control(at::Q, 0.5, 8.0, true));
            c.push(synth_control(at::OPENING, 0.0, 45.0, false));
            c.push(synth_control(at::FILTER_DECAY, 0.005, 10.0, true));
            c.push(synth_control(at::FILTER_SUSTAIN, 0.0, 1.0, false));
            c.push(synth_control(at::NOISE_DB, -60.0, 0.0, false));
            c.push(synth_control(at::SECOND, 0.0, 1.0, false));
            c.push(synth_control(at::DETUNE, 0.0, 30.0, false));
        }
    }
    c
}

/// Seconds the sound's level takes to fall 60 dB after its loudest: a line through its level
/// in dB from there to 40 dB down or a second and a half on.
fn overall_t60(x: &[f64], rate: f64) -> f64 {
    let hop = ((0.01 * rate) as usize).max(1);
    let db: Vec<f64> = x
        .chunks(hop)
        .map(|c| 10.0 * (c.iter().map(|s| s * s).sum::<f64>() / c.len() as f64).max(1e-24).log10())
        .collect();
    let Some((peak_at, &peak)) = db.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)) else { return 1.0 };
    let points: Vec<(f64, f64)> = db[peak_at..]
        .iter()
        .take(150)
        .take_while(|&&d| d > peak - 40.0)
        .enumerate()
        .map(|(i, &d)| (i as f64 * 0.01, d))
        .collect();
    if points.len() < 3 {
        return 0.1;
    }
    let n = points.len() as f64;
    let (mx, my) = (points.iter().map(|p| p.0).sum::<f64>() / n, points.iter().map(|p| p.1).sum::<f64>() / n);
    let slope = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>()
        / points.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>().max(1e-12);
    if slope >= -1.0 { 30.0 } else { (-60.0 / slope).clamp(0.01, 30.0) }
}

/// The loudest a patch plays at every half octave from C1 to C8, at full velocity, held a second
/// or as long as it is played for the recording if longer: what a player can make it do; and at
/// its own key, as the recording was played.
fn loudest_across_keys(model: &Model, rate: f64) -> Result<Vec<(u8, f64)>, String> {
    // Without the safety limiter, as `imitate` renders.
    let document = model.document(Heard::All)?;
    let held = model.hold.max(1.0);
    let seconds = held + 1.0;
    let mut keys: Vec<u8> = (24..=108).step_by(6).chain(std::iter::once(model.key)).collect();
    keys.sort_unstable();
    keys.dedup();
    let each: Vec<Option<(u8, f64)>> = crate::fit::in_parallel(keys.len(), |i| {
        let key = keys[i];
        // At its own key it is held as the recording was, which the fit made it match: turned down
        // there for a longer note, it would no longer be the recording's level. Struck harder it
        // is, as a hard note there is as likely as anywhere.
        let (velocity, held) = if key == model.key { (1.0, model.hold.max(0.05)) } else { (1.0, held) };
        let played = vec![
            play::Timed { seconds: 0.0, played: calmsynth_engine::Played::Pressed { key, velocity } },
            play::Timed { seconds: held, played: calmsynth_engine::Played::Released { key } },
        ];
        let heard = play::render_unlimited(&document, rate as u32, &played, &[], Tail::Seconds(seconds - held), &[]).ok()?;
        Some((key, heard.left.iter().chain(&heard.right).fold(0.0f32, |m, s| m.max(s.abs())) as f64))
    });
    each.into_iter().map(|e| e.ok_or_else(|| "the patch would not play across its keys".to_string())).collect()
}

/// Room for the patch at every key: played at its key and every half octave from C1 to C8,
/// each that goes over full scale is turned down as far as keeps it 1 dB under, a line in dB
/// through the keys between. A band lifted at the recording's key lifts whatever moves into it
/// at another, and a physical model may ring far louder an octave away: turned down only
/// where it is too loud, the rest of the keyboard keeps its level.
/// The register put in the table's last frames, where there is one: each frame a harmonic's
/// gain, every harmonic past the register's last taking its last's.
fn with_register(model: &mut Model) {
    use calmsynth_dsp::wavetable::{BINS, FRAME};
    let Some(s) = model.synth.as_mut() else { return };
    let Some(table) = s.table.as_ref() else { return };
    if s.register.is_empty() || s.register_frames > 0 {
        return;
    }
    // A table has at most so many frames: a long sound's frames of time are thinned to leave
    // the register room, each the nearest of the old, the scan going through them as before.
    let room = calmsynth_dsp::files::MOST_FRAMES - s.register.len();
    let (had, kept) = (table.frames(), table.frames().min(room));
    let mut spectra: Vec<Vec<calmsynth_dsp::fft::Complex>> = (0..kept)
        .map(|f| {
            let from = if kept < 2 { 0 } else { (f as f64 * (had - 1) as f64 / (kept - 1) as f64).round() as usize };
            table.spectrum(from).to_vec()
        })
        .collect();
    if kept < had && !s.bends.is_empty() {
        s.bends = (0..kept).map(|f| s.bends[(f as f64 * (had - 1) as f64 / (kept - 1).max(1) as f64).round() as usize]).collect();
    }
    for frame in &s.register {
        let mut bins = vec![calmsynth_dsp::fft::Complex::ZERO; BINS];
        for (h, bin) in bins.iter_mut().enumerate().skip(1) {
            let db = frame[(h - 1).min(register::HARMONICS - 1)];
            // A sine of amplitude a is the bin -i a N / 2.
            *bin = calmsynth_dsp::fft::Complex::new(0.0, -10f32.powf(db / 20.0) * FRAME as f32 / 2.0);
        }
        spectra.push(bins);
    }
    s.table = Some(Arc::new(Wavetable::from_spectra(&spectra)));
    s.register_frames = s.register.len();
}

fn keep_headroom(model: &mut Model, rate: f64, debug: bool) -> Result<(), String> {
    model.key_level.clear();
    let each = loudest_across_keys(model, rate)?;
    if debug {
        let said: Vec<String> = each.iter().map(|(k, p)| format!("{} {:.1}", key_name(*k), 20.0 * p.max(1e-9).log10())).collect();
        eprintln!("headroom: {}", said.join(", "));
    }
    if each.iter().all(|&(_, p)| p <= 1.0) {
        return Ok(());
    }
    // Each key turned down as far as keeps it 1 dB under full scale, and no further; its own
    // key only as far as keeps it from going over, to stay as near the recording's level as it can.
    let room = |k: u8, p: f64| match (k == model.key, p <= 1.0) {
        (true, true) => 0.0,
        (true, false) => 20.0 * (0.97 / p).log10(),
        (false, _) => (20.0 * (0.9 / p.max(1e-9)).log10()).min(0.0),
    };
    model.key_level = each.iter().map(|&(k, p)| (k, room(k, p))).collect();
    if debug {
        let after = loudest_across_keys(model, rate)?;
        let said: Vec<String> = after.iter().map(|(k, p)| format!("{} {:.1}", key_name(*k), 20.0 * p.max(1e-9).log10())).collect();
        eprintln!("headroom, levelled: {}", said.join(", "));
    }
    Ok(())
}

/// A synthesizer of `engine` with controls `p` and nothing else of its own yet.
fn bare_synth(engine: Engine, shape: &'static str, p: Vec<f64>) -> Synth {
    Synth {
        engine,
        shape,
        p,
        vibrato_hertz: 5.0,
        vibrato_cents: 0.0,
        partials: Vec::new(),
        table: None,
        scan: 0.0,
        formants: 0.0,
        noise_table: None,
        noise_hertz: Vec::new(),
        bends: Vec::new(),
        time_tracking: 0.0,
        timbre_tracking: 0.0,
        attack_table: None,
        attack_hertz: Vec::new(),
        attack_seconds: 0.0,
        register: Vec::new(),
        register_frames: 0,
        looped: None,
        tail: 0.0,
    }
}

/// Where a sound with no pitch of its own plays as recorded: middle C.
fn at_middle_c(model: &mut Model) {
    model.key = 60;
    model.pitch = 0.0;
    model.lowest = 440.0 * 2f64.powf(-9.0 / 12.0);
    model.stretch = None;
}

/// The controls every one of noise, wavetable, and kit begins from: a flat envelope let go as
/// the recording falls once its key is up.
fn flat_controls(model: &Model, x: &[f64], rate: f64) -> Vec<f64> {
    let mut p = vec![0.0; at::COUNT];
    p[at::ATTACK] = 0.001;
    p[at::DECAY] = 1.0;
    p[at::SUSTAIN] = 1.0;
    p[at::RELEASE] = release_of(x, rate, model.hold).clamp(0.02, 10.0);
    p[at::NOISE_DB] = -60.0;
    p[at::CUTOFF] = 4.0;
    p[at::Q] = 0.7;
    p[at::ROOM_DECAY] = 1.0;
    p
}

/// White noise, all of its shape its spectrum through time (`add_body`, which it is given
/// next): wind, rain, fire, steam, a whoosh, an explosion, a breath. Played at other keys its
/// spectrum moves with the note.
fn noise_model(model: &mut Model, x: &[f64], noise: &[f64], rate: f64, report: &mut Vec<String>) -> Result<(f64, f64), String> {
    let seconds = x.len() as f64 / rate;
    at_middle_c(model);
    model.hold = match hold_of(x, rate) {
        h if h > 0.0 && !model.once => h,
        _ => seconds,
    };
    let mut p = flat_controls(model, x, rate);
    if model.once {
        p[at::RELEASE] = once_release(seconds);
    }
    model.synth = Some(bare_synth(Engine::Noise, "white", p));
    level_whole(model, x, rate)?;
    let began = heard_apart(model, x, noise, rate)?;
    report.retain(|l| !l.starts_with("It plays as recorded at") && !l.starts_with("Its partials are"));
    report.push("It is white noise through its own spectrum, band by band every few milliseconds, as it plays at C4; other keys move the spectrum up or down.".into());
    Ok((began, began))
}

/// A wavetable oscillator: each frame one cycle of the recording's harmonics as they are at
/// that moment, levels measured every 3 ms, scanned at the recording's pace while the key is
/// held; corrected twice against what the patch plays. Past the table, held, it holds the last
/// frame where the sound sustains and falls on where it was falling.
fn wavetable_model(
    model: &mut Model,
    kind: Kind,
    x: &[f64],
    noise: &[f64],
    rate: f64,
    report: &mut Vec<String>,
    progress: &mut dyn FnMut(&str),
) -> Result<(f64, f64), String> {
    let seconds = x.len() as f64 / rate;
    let held = kind != Kind::Struck;
    model.hold = match hold_of(x, rate) {
        h if h > 0.0 => h,
        _ => seconds,
    };
    let hold = model.hold.min(seconds);
    let f0 = model.lowest;
    let b = model.stretch.unwrap_or(0.0);
    let count = ((16_000.0f64.min(0.45 * rate) / f0).floor() as usize).clamp(1, 512);
    let at = |k: usize| (k + 1) as f64 * f0 * (1.0 + b * ((k + 1) * (k + 1)) as f64).sqrt();
    let width = ((4.0 * rate / f0).round() as usize).max(64);
    progress(&format!("Measuring {count} harmonics through time."));
    let frames = ((hold / FRAME_SECONDS).round() as usize + 1).clamp(2, calmsynth_dsp::files::MOST_FRAMES);
    let measure = |y: &[f64]| -> Vec<Vec<f64>> { crate::fit::in_parallel(count, |k| framed(&envelope_at(y, rate, at(k), width), hold, frames)) };
    let target = measure(x);
    let mut levels = target.clone();
    let phases = vec![vec![0.0; frames]; count];
    let mut p = flat_controls(model, x, rate);
    p[at::SUSTAIN] = if held { 1.0 } else { 0.0 };
    let mut synth = bare_synth(Engine::Wavetable, "wavetable", p);
    synth.scan = hold;
    synth.table = Some(Arc::new(table_of(&levels, &phases)));
    synth.tail = if held || !model.tune.loop_past_end { 0.0 } else { tail_decay(&levels, hold) };
    model.synth = Some(synth);
    level_whole(model, x, rate)?;
    let began = heard_apart(model, x, noise, rate)?;
    let mut ended = began;
    progress("Measuring the patch against it.");
    for _ in 0..2 {
        let unchanged = model.clone();
        let y = played(&model.document(Heard::All)?, model.key, model.hold, rate, seconds)?;
        let heard = measure(&y);
        let loudest = target.iter().flatten().copied().fold(0.0, f64::max);
        for k in 0..count {
            for j in 0..frames {
                let (t, h) = (target[k][j], heard[k][j]);
                if t > 1e-4 * loudest || h > 1e-4 * loudest {
                    levels[k][j] *= ((t + 1e-6 * loudest) / (h + 1e-6 * loudest)).clamp(0.25, 4.0);
                }
            }
        }
        if let Some(s) = &mut model.synth {
            s.table = Some(Arc::new(table_of(&levels, &phases)));
        }
        level_whole(model, x, rate)?;
        let now = heard_apart(model, x, noise, rate)?;
        if now < ended {
            ended = now;
        } else {
            *model = unchanged;
            break;
        }
    }
    report.push(format!(
        "It is a wavetable of {frames} frames, each one cycle of its first {count} harmonics as they are at that moment, scanned in {hold:.2} seconds as the key is held."
    ));
    Ok((began, ended))
}

/// The sound script kit: every blueprint played as long as the recording and heard against it,
/// the nearest four pitched from two octaves down to two up, then to the semitone; the nearest
/// kept, or for another seed one of the nearer. Its tone through time follows (`add_body`).
fn kit_model(
    model: &mut Model,
    x: &[f64],
    noise: &[f64],
    rate: f64,
    seed: u64,
    report: &mut Vec<String>,
    progress: &mut dyn FnMut(&str),
) -> Result<(f64, f64), String> {
    use calmsynth_engine::modules::blueprints::NAMES;
    let seconds = x.len() as f64 / rate;
    at_middle_c(model);
    model.hold = match hold_of(x, rate) {
        h if h > 0.0 => h,
        _ => seconds,
    };
    let p = flat_controls(model, x, rate);
    let tried = |name: &'static str, pitch: f64| -> Option<(f64, Model)> {
        let mut trial = model.clone();
        let mut p = p.clone();
        p[at::KIT_PITCH] = pitch;
        trial.synth = Some(bare_synth(Engine::Kit, name, p));
        level_whole(&mut trial, x, rate).ok()?;
        Some((heard_apart(&trial, x, noise, rate).ok()?, trial))
    };
    let names: Vec<&'static str> = NAMES.iter().copied().filter(|&n| n != "none").collect();
    progress(&format!("Trying the sound script kit's {} blueprints by ear.", names.len()));
    let mut heard: Vec<(f64, Model)> = crate::fit::in_parallel(names.len(), |i| tried(names[i], 0.0)).into_iter().flatten().collect();
    if heard.is_empty() {
        return Err("no blueprint of the sound script kit would play".into());
    }
    heard.sort_by(|a, b| a.0.total_cmp(&b.0));
    let began = heard[0].0;
    progress("Pitching the nearest.");
    const PITCHES: [f64; 11] = [-24.0, -18.0, -12.0, -7.0, -4.0, 0.0, 4.0, 7.0, 12.0, 18.0, 24.0];
    let nearest: Vec<&'static str> = heard.iter().take(4).filter_map(|(_, m)| m.synth.as_ref().map(|s| s.shape)).collect();
    let mut pitched: Vec<(f64, Model)> = crate::fit::in_parallel(nearest.len() * PITCHES.len(), |i| {
        tried(nearest[i / PITCHES.len()], PITCHES[i % PITCHES.len()])
    })
    .into_iter()
    .flatten()
    .collect();
    pitched.sort_by(|a, b| a.0.total_cmp(&b.0));
    // One kept per blueprint, the nearest pitch of each, then the pick among them.
    let mut kept: Vec<(f64, Model)> = Vec::new();
    for (apart, m) in pitched {
        if !kept.iter().any(|(_, k)| k.synth.as_ref().map(|s| s.shape) == m.synth.as_ref().map(|s| s.shape)) {
            kept.push((apart, m));
        }
    }
    let pick = Rolls::new(seed).pick(seed, kept.len());
    let (mut apart, mut chosen) = kept.swap_remove(pick);
    let (name, around) = chosen.synth.as_ref().map(|s| (s.shape, s.p[at::KIT_PITCH])).unwrap_or(("", 0.0));
    let fine: Vec<(f64, Model)> =
        crate::fit::in_parallel(4, |i| tried(name, around + [-2.0, -1.0, 1.0, 2.0][i])).into_iter().flatten().collect();
    for (a, m) in fine {
        if a < apart {
            (apart, chosen) = (a, m);
        }
    }
    *model = chosen;
    let pitch = model.synth.as_ref().map_or(0.0, |s| s.p[at::KIT_PITCH]);
    report.retain(|l| !l.starts_with("It plays as recorded at") && !l.starts_with("Its partials are"));
    let others: Vec<String> = heard
        .iter()
        .skip(1)
        .take(3)
        .filter_map(|(a, m)| m.synth.as_ref().map(|s| format!("{} {a:.1} dB", s.shape)))
        .collect();
    report.push(format!(
        "It is the sound script kit's {name} blueprint{}, the nearest of its {} by ear; the next were {}. It plays as recorded at C4, and other keys pitch every part of it.",
        if pitch.abs() >= 0.5 { format!(", pitched {pitch:+.0} semitones") } else { String::new() },
        names.len(),
        others.join(", ")
    ));
    Ok((began, apart))
}

/// The most the body lifts a band, in dB.
const BODY_MOST_BOOST: f64 = 12.0;

/// Where a held sound's table loops, from 0 to 1 across its frames: from its last frame back
/// to a start after its loudest moment, where the frames over the first quarter of the loop,
/// which it fades into from the last, are nearest the last in dB, the loudest partials weighed
/// most. A loop of at least 0.3 seconds or a fifth of the table; a longer one preferred, as
/// it is heard to repeat less. Ending at the last frame, the loop changes nothing of what is
/// played while the recording lasts.
fn loop_points(levels: &[Vec<f64>], hold: f64) -> Option<(f64, f64)> {
    let frames = levels.first()?.len();
    if frames < 16 || hold <= 0.0 {
        return None;
    }
    let mut order: Vec<usize> = (0..levels.len()).collect();
    let peak = |k: usize| levels[k].iter().copied().fold(0.0, f64::max);
    order.sort_by(|&a, &b| peak(b).total_cmp(&peak(a)));
    order.truncate(24);
    let weights: Vec<f64> = order.iter().map(|&k| peak(k)).collect();
    let total: f64 = weights.iter().sum();
    if total <= 0.0 {
        return None;
    }
    let loudest = weights[0];
    let db: Vec<Vec<f64>> = order.iter().map(|&k| levels[k].iter().map(|&a| 20.0 * a.max(loudest * 1e-4).log10()).collect()).collect();
    let sum: Vec<f64> = (0..frames).map(|j| order.iter().map(|&k| levels[k][j] * levels[k][j]).sum::<f64>()).collect();
    let top = (0..frames).max_by(|&a, &b| sum[a].total_cmp(&sum[b])).unwrap_or(0);
    let end = frames - 1;
    let spacing = hold / end as f64;
    let shortest = ((0.3 / spacing).ceil() as usize).max(frames / 5).max(4);
    let mut best: Option<(f64, usize)> = None;
    // After its attack: its loudest moment, or halfway where that is late, as in a steady loop.
    for start in top.min(end / 2)..end.saturating_sub(shortest) {
        let fade = ((end - start) / 4).max(1);
        let mut apart = 0.0;
        for i in 0..=8 {
            let at = start + i * fade / 8;
            for (d, w) in db.iter().zip(&weights) {
                apart += w * (d[at] - d[end]).abs();
            }
        }
        // Half a dB for each halving of the loop.
        let cost = apart / (9.0 * total) + 0.5 * (end as f64 / (end - start) as f64).log2();
        if best.is_none_or(|b| cost < b.0) {
            best = Some((cost, start));
        }
    }
    let (_, start) = best?;
    Some((start as f64 / end as f64, 1.0))
}

/// Has an additive model go on sounding while its key is held: its tables stand still from 30 ms
/// after they are loudest, over a few frames alike, which it goes round. False where it has no
/// tables to hold.
fn sustain(model: &mut Model) -> bool {
    use calmsynth_dsp::fft::Complex;
    /// Frames alike, a loop's length at least.
    const STILL: usize = 4;
    let Some(s) = model.synth.as_mut().filter(|s| s.engine == Engine::Additive && s.scan > 0.0) else { return false };
    let Some(table) = s.table.clone().filter(|t| t.frames() > 3 * STILL) else { return false };
    let power = |t: &Wavetable, j: usize| t.spectrum(j)[1..].iter().map(|c| f64::from(c.abs()).powi(2)).sum::<f64>();
    let last = table.frames() - 1;
    let loudest = (0..=last).max_by(|&a, &b| power(&table, a).total_cmp(&power(&table, b))).unwrap_or(0);
    let from = (loudest + (0.03 / s.scan * last as f64).round() as usize).min(last - STILL);
    let (start, end) = (from as f64 / last as f64, (from + STILL) as f64 / last as f64);
    // Each table stands still over the same stretch of time, its levels the mean of those about
    // it, so that no one moment's flutter is what is held.
    let still = |t: &Arc<Wavetable>| -> Arc<Wavetable> {
        let count = t.frames();
        let (a, b) = ((start * (count - 1) as f64).floor() as usize, ((end * (count - 1) as f64).ceil() as usize).min(count - 1));
        let about = a.saturating_sub(2)..(b + 1).min(count);
        let mut spectra: Vec<Vec<Complex>> = (0..count).map(|j| t.spectrum(j).to_vec()).collect();
        let mut held = spectra[a].clone();
        // How far each partial's phase moves a frame, which is how far off its place it sounds.
        let mut moves = vec![Complex::new(1.0, 0.0); held.len()];
        for (k, bin) in held.iter_mut().enumerate().skip(1) {
            let moved = (about.start..about.end - 1)
                .map(|j| t.spectrum(j + 1)[k] * t.spectrum(j)[k].conj())
                .fold(Complex::ZERO, |sum, c| sum + c);
            if moved.abs() > 1e-9 {
                moves[k] = moved.scale(1.0 / moved.abs());
            }
            let own = bin.abs();
            let mean = about.clone().map(|j| t.spectrum(j)[k].abs()).sum::<f32>() / about.len() as f32;
            if own > 1e-9 {
                *bin = bin.scale(mean / own);
            }
        }
        for spectrum in &mut spectra[a..=b] {
            spectrum.clone_from(&held);
            for (bin, by) in held.iter_mut().zip(&moves) {
                *bin = *bin * *by;
            }
        }
        Arc::new(Wavetable::from_spectra(&spectra))
    };
    s.table = Some(still(&table));
    s.noise_table = s.noise_table.as_ref().map(still);
    s.looped = Some((start, end));
    s.tail = 0.0;
    s.p[at::LET_GO] = s.p[at::LET_GO].clamp(0.08, 0.6);
    true
}

/// How fast a sound that falls away was falling at its end: the seconds to fall 60 dB, from
/// the slope of its level in dB over the last fifth of the table, at most 10; where it was
/// falling slower than 6 dB a second, at its noise floor or ringing on, 2 seconds.
fn tail_decay(levels: &[Vec<f64>], hold: f64) -> f64 {
    let Some(frames) = levels.first().map(Vec::len) else { return 0.0 };
    if frames < 8 || hold <= 0.0 {
        return 0.0;
    }
    let spacing = hold / (frames - 1) as f64;
    let from = frames * 4 / 5;
    let points: Vec<(f64, f64)> = (from..frames)
        .map(|j| {
            let energy: f64 = levels.iter().map(|l| l[j] * l[j]).sum();
            (j as f64 * spacing, 10.0 * energy.max(1e-20).log10())
        })
        .collect();
    let n = points.len() as f64;
    let (mt, md) = (points.iter().map(|p| p.0).sum::<f64>() / n, points.iter().map(|p| p.1).sum::<f64>() / n);
    let (num, den) = points.iter().fold((0.0, 0.0), |(a, b), p| (a + (p.0 - mt) * (p.1 - md), b + (p.0 - mt).powi(2)));
    let slope = if den > 0.0 { num / den } else { 0.0 };
    if slope < -6.0 { (-60.0 / slope).clamp(0.05, 10.0) } else { 2.0 }
}

/// The body's bands, a sixth of an octave apart from 40 Hz.
fn body_centres(rate: f64) -> Vec<f64> {
    let top = 18_000.0f64.min(0.45 * rate);
    (0..).map(|k| 40.0 * 2f64.powf(k as f64 / 6.0)).take_while(|&f| f <= top).collect()
}

/// Each band's level in dB in `x` every `hop` seconds over `frames`, heard over 40 ms about
/// each moment, its band a sixth of an octave or 100 Hz wide, whichever is wider.
fn body_levels(x: &[f64], rate: f64, hop: f64, frames: usize, centres: &[f64]) -> Vec<Vec<f64>> {
    let window = (0.04 * rate) as usize;
    let edge = 2f64.powf(1.0 / 12.0);
    (0..frames)
        .map(|j| {
            let from = ((j as f64 * hop * rate) as usize).saturating_sub(window / 2);
            let (m, bin) = spectrum(x, from, window, rate);
            centres
                .iter()
                .map(|&c| {
                    // No narrower than 100 Hz, wider than the filter's own steps, so a band
                    // between two low harmonics is not heard as a hole to cut.
                    let half = (c * (edge - 1.0)).max(50.0);
                    let lo = (((c - half).max(0.0) / bin) as usize).min(m.len() - 1);
                    let hi = (((c + half) / bin).ceil() as usize).clamp(lo + 1, m.len());
                    10.0 * m[lo..hi].iter().map(|a| a * a).sum::<f64>().max(1e-30).log10()
                })
                .collect()
        })
        .collect()
}

/// A synthesizer's or a physical model's sound put through the recording's spectrum through
/// time: a filter table, a frame every 10 ms or so, each the dB the recording has in each sixth
/// of an octave beyond what the patch makes there, found over three rounds of playing the patch
/// through it. The patch's own controls make its character, its partials and their motion; this
/// gives it the recording's tone moment by moment, which a few envelopes and an octave's EQ
/// can only sketch. Kept where it is nearer.
fn add_body(model: &mut Model, x: &[f64], noise: &[f64], rate: f64, debug: bool) -> Result<Option<f64>, String> {
    let seconds = (x.len() as f64 / rate).min(8.0);
    if seconds < 0.05 {
        return Ok(None);
    }
    let hop = (seconds / 255.0).max(0.01);
    let frames = ((seconds / hop) as usize + 1).min(256);
    let centres = body_centres(rate);
    let target = body_levels(x, rate, hop, frames, &centres);
    let loudest = target.iter().flatten().copied().fold(f64::NEG_INFINITY, f64::max);
    let floor = loudest - 70.0;
    let before = heard_apart(model, x, noise, rate)?;
    let spacing = 20_000.0f64.min(0.49 * rate) / 1024.0;
    let mut gains = vec![vec![0.0f64; centres.len()]; frames];
    // Shaped noise is nothing but its spectrum: it is cut to silence and lifted as far as the
    // recording asks, and kept whole.
    let shaped = matches!(&model.synth, Some(s) if s.engine == Engine::Noise);
    let (least, most) = if shaped { (-100.0, 40.0) } else { (-40.0, BODY_MOST_BOOST) };
    let unbodied = model.clone();
    let made = |gains: &[Vec<f64>]| -> Arc<Wavetable> {
        // Smoothed a band and a frame either side, so that no one moment or band is carved.
        let (n, b) = (gains.len(), centres.len());
        let smooth: Vec<Vec<f64>> = (0..n)
            .map(|j| {
                (0..b)
                    .map(|k| {
                        let mut sum = 0.0;
                        let mut weight = 0.0;
                        for (dj, wj) in [(-1i64, 0.25), (0, 0.5), (1, 0.25)] {
                            for (dk, wk) in [(-1i64, 0.25), (0, 0.5), (1, 0.25)] {
                                let (jj, kk) = (j as i64 + dj, k as i64 + dk);
                                if jj >= 0 && (jj as usize) < n && kk >= 0 && (kk as usize) < b {
                                    sum += wj * wk * gains[jj as usize][kk as usize];
                                    weight += wj * wk;
                                }
                            }
                        }
                        sum / weight
                    })
                    .collect()
            })
            .collect();
        let octave0 = centres[0].log2();
        Arc::new(Wavetable::from_harmonics(n, |frame, h| {
            let place = (((h as f64 * spacing).log2() - octave0) * 6.0).clamp(0.0, (b - 1) as f64);
            let below = (place as usize).min(b - 1);
            let above = (below + 1).min(b - 1);
            let share = place - below as f64;
            let db = smooth[frame][below] + (smooth[frame][above] - smooth[frame][below]) * share;
            10f64.powf(db / 20.0) as f32
        }))
    };
    let mut sounding = vec![true; frames];
    for _ in 0..3 {
        model.body = Some(Body { table: made(&gains), scan: (frames - 1) as f64 * hop, cutoff: 24.0 * spacing, amount: 1.0 });
        // Heard to the end, not cut off where the recording ends less the patch's time to
        // sound: the body's frames are timed from the key, and its last is held after.
        let y = played_on(&model.document(Heard::All)?, model.key, model.hold, rate, seconds, 0.25)?;
        let heard = body_levels(&y, rate, hop, frames, &centres);
        for j in 0..frames {
            sounding[j] = heard[j].iter().any(|&h| h >= floor);
            for k in 0..centres.len() {
                let (t, h) = (target[j][k], heard[j][k].max(loudest - 90.0));
                // Where the patch is all but silent there is nothing to lift: lifted, it makes
                // nothing nearer here, and blares where the patch does sound there, held longer.
                if h < floor {
                    continue;
                }
                gains[j][k] = (gains[j][k] + 0.8 * (t.max(floor - 10.0) - h)).clamp(least, most);
            }
        }
    }
    // The frames after the patch has fallen silent take the tone of the last it sounded in: the
    // last frame is held for as long as a key is, and a held note is heard through it.
    if let Some(last) = sounding.iter().rposition(|&s| s) {
        let kept = gains[last].clone();
        for g in &mut gains[last + 1..] {
            g.clone_from(&kept);
        }
    }
    // All of it, or some: its kernel's 46 ms smear a sharp onset, which a little of it smears less.
    let table = made(&gains);
    let tries: Vec<Option<(f64, Model)>> = crate::fit::in_parallel(if shaped { 1 } else { 3 }, |i| {
        let mut trial = model.clone();
        trial.body = Some(Body {
            table: Arc::clone(&table),
            scan: (frames - 1) as f64 * hop,
            cutoff: 24.0 * spacing,
            amount: [1.0, 0.6, 0.3][i],
        });
        level_whole(&mut trial, x, rate).ok()?;
        Some((heard_apart(&trial, x, noise, rate).ok()?, trial))
    });
    let Some((after, nearest)) = tries.into_iter().flatten().min_by(|a, b| a.0.total_cmp(&b.0)) else {
        *model = unbodied;
        return Ok(None);
    };
    *model = nearest;
    if debug {
        eprintln!("body: {before:.2} dB without, {after:.2} dB through it, {frames} frames {:.0} ms apart", 1000.0 * hop);
    }
    if shaped || after < before - 0.05 {
        Ok(Some(before - after))
    } else {
        *model = unbodied;
        Ok(None)
    }
}

/// The recording played by a synthesizer: its envelope measured, its wave or its ratios chosen
/// by ear, then every control fitted. A seed other than 1 picks among the nearer choices and
/// starts the fit elsewhere, so that each seed makes another version of it.
#[allow(clippy::too_many_arguments)]
fn synthesize(
    model: &mut Model,
    engine: Engine,
    kind: Kind,
    shape: &Shape,
    modes: &[Mode],
    harmonic: bool,
    x: &[f64],
    noise: &[f64],
    rate: f64,
    budget: usize,
    seed: u64,
    report: &mut Vec<String>,
    progress: &mut dyn FnMut(&str),
) -> Result<(f64, f64), String> {
    let mut rolls = Rolls::new(seed);
    let held = kind != Kind::Struck;
    report.push(format!(
        "It is played by {}, {}.",
        engine.words(),
        if held { "held as long as the key is" } else { "falling away as it does" }
    ));
    let seconds = x.len() as f64 / rate;
    model.hold = match hold_of(x, rate) {
        h if h > 0.0 => h,
        _ if held => seconds,
        _ => (0.3 * seconds).clamp(0.05, 1.0),
    };
    let note = 440.0 * 2f64.powf((f64::from(model.key) - 69.0) / 12.0);
    let mut p = vec![0.0; at::COUNT];
    // Its attack: how long it takes to rise within 6 dB of its loudest.
    p[at::ATTACK] = {
        let hop = ((0.002 * rate) as usize).max(1);
        let levels: Vec<f64> = x.chunks(hop).map(|c| c.iter().fold(0.0f64, |m, s| m.max(s.abs()))).collect();
        let top = levels.iter().copied().fold(0.0, f64::max);
        levels.iter().position(|&l| l > 0.5 * top).unwrap_or(0) as f64 * 0.002
    }
    .clamp(0.001, shape.attack.clamp(0.001, 0.3));
    if held {
        p[at::SUSTAIN] = 10f64.powf(shape.held.1.min(0.0) / 20.0).clamp(0.05, 1.0);
        p[at::DECAY] = 0.4;
        p[at::RELEASE] = release_of(x, rate, model.hold).min(10.0);
    } else {
        p[at::SUSTAIN] = 0.0;
        p[at::DECAY] = overall_t60(x, rate);
        p[at::RELEASE] = p[at::DECAY].min(10.0);
    }
    let (vibrato_hertz, vibrato_cents) = if held { vibrato(x, rate, model.lowest, model.hold) } else { (5.0, 0.0) };
    if vibrato_cents > 1.0 {
        report.push(format!("Its vibrato is {vibrato_cents:.0} cents at {vibrato_hertz:.1} Hz."));
    }
    // The strongest modes besides the one at the pitch, as ratios to the note played.
    let mut by_energy: Vec<&Mode> = modes.iter().collect();
    by_energy.sort_by(|a, b| b.energy.total_cmp(&a.energy));
    let lowest = model.lowest;
    let others: Vec<f64> = by_energy
        .iter()
        .map(|m| m.hertz / lowest)
        .filter(|r| (r - 1.0).abs() > 0.03 && (0.5..=16.0).contains(r))
        .take(4)
        .collect();
    match engine {
        Engine::Fm => {
            p[at::INDEX_2] = 0.6;
            p[at::SWEEP_2] = if held { 0.0 } else { 3.0 };
            p[at::INDEX_DECAY] = (p[at::DECAY] * 0.3).clamp(0.01, 5.0);
            p[at::FEEDBACK] = 0.1;
            p[at::LEVEL_3] = 0.0;
            p[at::INDEX_4] = 0.5;
            p[at::RATIO_3] = if harmonic { 1.0 } else { others.first().copied().unwrap_or(2.0) };
            p[at::RATIO_4] = 1.0;
            p[at::DECAY_3] = p[at::DECAY];
            p[at::SUSTAIN_3] = p[at::SUSTAIN];
            p[at::SWEEP_4] = 0.0;
            p[at::INDEX_DECAY_4] = p[at::INDEX_DECAY];
            // A noise beside the operators, for breath, scrape, or hiss: off until the fit
            // finds it nearer, and its band.
            p[at::NOISE_DB] = -60.0;
            p[at::CUTOFF] = 4.0;
            p[at::Q] = 0.7;
        }
        _ => {
            p[at::CUTOFF] = (6.0 * note / 440.0).clamp(0.25, 45.0);
            p[at::Q] = 0.9;
            p[at::OPENING] = if held { 2.0 } else { 10.0 * note / 440.0 }.min(45.0);
            p[at::FILTER_DECAY] = (p[at::DECAY] * 0.4).clamp(0.01, 5.0);
            p[at::FILTER_SUSTAIN] = if held { 0.5 } else { 0.0 };
            p[at::NOISE_DB] = -40.0;
            p[at::SECOND] = 0.5;
            p[at::DETUNE] = 7.0;
        }
    }
    p[at::ROOM_DECAY] = 1.5;
    p[at::ROOM_MIX] = 0.1;
    model.synth = Some(Synth { engine, shape: "saw", p, vibrato_hertz, vibrato_cents, partials: Vec::new(), table: None, scan: 0.0, formants: 0.0, noise_table: None, noise_hertz: Vec::new(), bends: Vec::new(), time_tracking: 0.0, timbre_tracking: 0.0, attack_table: None, attack_hertz: Vec::new(), attack_seconds: 0.0, register: Vec::new(), register_frames: 0, looped: None, tail: 0.0 });
    // Its loudness through time, as an attack, decay, sustain, and release: read off it.
    {
        let hop = ((HOP_SECONDS * rate) as usize).max(1);
        let envelope: Vec<f64> =
            x.chunks(hop).map(|c| (2.0 * c.iter().map(|v| v * v).sum::<f64>() / c.len() as f64).sqrt()).collect();
        if let (Some(q), Some(s)) = (shown(&envelope, (0.01 * rate) as usize, rate, model.hold, held, true), &mut model.synth) {
            s.p[at::ATTACK] = q.peak_at.clamp(0.001, 2.0);
            s.p[at::DECAY] = q.decay.clamp(0.01, 30.0);
            s.p[at::SUSTAIN] = if held { q.sustain.clamp(0.0, 1.0) } else { 0.0 };
            s.p[at::RELEASE] = q.release.clamp(0.01, 10.0);
            s.p[at::DECAY_3] = s.p[at::DECAY];
            s.p[at::SUSTAIN_3] = s.p[at::SUSTAIN];
        }
    }
    // A harmonic sound's harmonics through time, from which the wave or the operators are
    // worked out, and where a fit by ear starts.
    let mut designed: Option<Model> = None;
    if harmonic && lowest > 20.0 {
        let span = seconds.min(4.0);
        let hop = (span / 150.0).max(0.01);
        let frames = ((span / hop) as usize).max(1);
        let measured = design::harmonics(x, rate, lowest, hop, frames);
        let times: Vec<f64> = (0..frames).map(|j| j as f64 * hop).collect();
        let weights: Vec<f64> = measured.iter().map(|h| h.iter().map(|a| a * a).sum::<f64>().sqrt()).collect();
        let mut trial = model.clone();
        if let Some(s) = &mut trial.synth {
            match engine {
                Engine::Fm => {
                    let bessel = design::Bessel::new();
                    if let Some(d) = design::design_fm(&bessel, &measured, &times, &weights) {
                        s.p[at::RATIO_2] = d.ratio;
                        s.p[at::INDEX_2] = d.index;
                        s.p[at::SWEEP_2] = d.sweep;
                        s.p[at::INDEX_DECAY] = d.index_decay.clamp(0.005, 10.0);
                        s.p[at::FEEDBACK] = 0.0;
                        s.p[at::RATIO_3] = d.carrier;
                        s.p[at::RATIO_4] = d.ratio_4;
                        s.p[at::INDEX_4] = d.index_4;
                        s.p[at::LEVEL_3] = d.level_3;
                        s.p[at::SWEEP_4] = 0.0;
                        designed = Some(trial);
                        if std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some() {
                            eprintln!("fm design: {d:?}");
                        }
                    }
                }
                _ => {
                    if let Some(d) = design::design_analog(&measured, &times, &weights, lowest) {
                        s.shape = d.shape;
                        s.p[at::CUTOFF] = (d.cutoff / note).clamp(0.25, 45.0);
                        s.p[at::OPENING] = (d.opening / note).clamp(0.0, 45.0);
                        s.p[at::FILTER_DECAY] = d.filter_decay.clamp(0.005, 10.0);
                        s.p[at::FILTER_SUSTAIN] = 0.0;
                        s.p[at::Q] = d.q;
                        s.p[at::SECOND] = 0.0;
                        s.p[at::NOISE_DB] = -60.0;
                        designed = Some(trial);
                        if std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some() {
                            eprintln!("analog design: {d:?}");
                        }
                    }
                }
            }
        }
    }
    // Chosen by ear, all at once: the analog wave at three cutoffs, or the FM modulator's
    // ratio at five indices with feedback and without, ranked by how near.
    let ratios: Vec<f64> = match engine {
        Engine::Fm if harmonic => vec![1.0, 2.0, 3.0, 4.0, 5.0],
        Engine::Fm => {
            let mut r: Vec<f64> = others.clone();
            r.extend([1.0, 2.0, 1.4142]);
            r.truncate(6);
            r
        }
        _ => Vec::new(),
    };
    let mut candidates: Vec<Model> = Vec::new();
    // The design first, and beside it the same a little duller and a little brighter.
    if let Some(d) = &designed {
        candidates.push(d.clone());
        for scale in [0.6, 1.5] {
            let mut trial = d.clone();
            if let Some(s) = &mut trial.synth {
                if engine == Engine::Fm {
                    s.p[at::INDEX_2] *= scale;
                    s.p[at::SWEEP_2] *= scale;
                } else {
                    s.p[at::CUTOFF] = (s.p[at::CUTOFF] * scale).clamp(0.25, 45.0);
                    s.p[at::OPENING] *= scale;
                }
            }
            candidates.push(trial);
        }
    }
    match engine {
        Engine::Fm => {
            for &ratio in &ratios {
                for index in [0.3, 1.0, 2.5, 5.0, 9.0] {
                    for feedback in [0.0, 0.5, 1.0] {
                        let mut trial = model.clone();
                        if let Some(s) = &mut trial.synth {
                            s.p[at::RATIO_2] = ratio;
                            s.p[at::INDEX_2] = index;
                            s.p[at::FEEDBACK] = feedback;
                        }
                        candidates.push(trial);
                    }
                }
            }
        }
        _ => {
            for shape in SHAPES {
                for cutoff in [2.0, 6.0, 16.0] {
                    let mut trial = model.clone();
                    if let Some(s) = &mut trial.synth {
                        s.shape = shape;
                        s.p[at::CUTOFF] = (cutoff * note / 440.0).clamp(0.25, 45.0);
                    }
                    candidates.push(trial);
                }
            }
        }
    }
    progress(&format!("Trying {} settings by ear.", candidates.len()));
    let scored: Vec<Option<(f64, Model)>> = crate::fit::in_parallel(candidates.len(), |i| {
        let mut trial = candidates[i].clone();
        level_whole(&mut trial, x, rate).ok()?;
        let apart = heard_apart(&trial, x, noise, rate).ok()?;
        Some((apart, trial))
    });
    let mut tried: Vec<(f64, Model)> = scored.into_iter().flatten().collect();
    if tried.is_empty() {
        return Err("no setting of the synthesizer would play".into());
    }
    tried.sort_by(|a, b| a.0.total_cmp(&b.0));
    let pick = rolls.pick(seed, tried.len().min(3));
    *model = tried.swap_remove(pick).1;
    // How long the shot was played, tried at nine lengths at once.
    let lengths: Vec<f64> = [0.05, 0.1, 0.2, 0.3, 0.45, 0.7, 1.0, 1.6, 2.5]
        .iter()
        .copied()
        .filter(|&h| h < seconds)
        .chain(std::iter::once(seconds))
        .collect();
    let scored: Vec<Option<(f64, Model)>> = crate::fit::in_parallel(lengths.len(), |i| {
        let mut trial = model.clone();
        trial.hold = lengths[i];
        level_whole(&mut trial, x, rate).ok()?;
        Some((heard_apart(&trial, x, noise, rate).ok()?, trial))
    });
    if let Some((_, best)) = scored.into_iter().flatten().min_by(|a, b| a.0.total_cmp(&b.0)) {
        *model = best;
    }
    if let Some(s) = &model.synth {
        report.push(match engine {
            Engine::Fm => format!("Its modulator runs at {} times the note.", trim_number(s.p[at::RATIO_2])),
            _ => format!("Its wave is a {}.", s.shape),
        });
    }
    // Another seed starts the fit from elsewhere.
    let measured_p = model.synth.as_ref().map(|s| s.p.clone()).unwrap_or_default();
    let controls = synth_controls(engine, held, harmonic, seconds, &measured_p);
    if seed != 1 {
        for c in &controls {
            let place = (c.place((c.get)(model, c.index)) + 0.3 * (rolls.next() - 0.5)).clamp(0.0, 1.0);
            (c.set)(model, c.index, c.value(place));
        }
    }
    fit_tone(model, x, rate)?;
    progress(&format!("Sweeping {} controls one by one.", controls.len()));
    sweep_controls(model, &controls, x, noise, rate)?;
    progress(&format!("Fitting {} controls to it.", controls.len()));
    // The sweep has found the shape; the fit refines it.
    let found = refine_by(model, &controls, x, noise, rate, budget, seed, true, progress)?;
    fit_tone(model, x, rate)?;
    Ok(found)
}

/// Every control tried at five places across its range, all at once; then every control's
/// nearest place together, and whichever is nearer kept, that or the one nearest move; three
/// rounds. Finds the coarse shape of an envelope, which a fit from a poor start can not, with
/// every thread busy.
fn sweep_controls(model: &mut Model, controls: &[Control], whole: &[f64], noise: &[f64], rate: f64) -> Result<(), String> {
    sweep_controls_for(model, controls, whole, noise, rate, 4.0, 2)
}

/// As [`sweep_controls`], heard over the first `seconds`, for `rounds`.
fn sweep_controls_for(
    model: &mut Model,
    controls: &[Control],
    whole: &[f64],
    noise: &[f64],
    rate: f64,
    seconds: f64,
    rounds: usize,
) -> Result<(), String> {
    let x = &whole[..((seconds * rate) as usize).min(whole.len())];
    let mut best = heard_apart(model, x, noise, rate)?;
    let places = [0.05, 0.25, 0.5, 0.75, 0.95];
    for _ in 0..rounds {
        let trials: Vec<(usize, f64)> =
            (0..controls.len()).flat_map(|c| places.iter().map(move |&p| (c, controls[c].value(p)))).collect();
        let scored: Vec<Option<f64>> = crate::fit::in_parallel(trials.len(), |i| {
            let (c, value) = trials[i];
            let mut trial = model.clone();
            (controls[c].set)(&mut trial, controls[c].index, value);
            heard_apart(&trial, x, noise, rate).ok()
        });
        // Each control's nearest place, where it is nearer than now.
        let mut nearest: Vec<Option<(f64, f64)>> = vec![None; controls.len()];
        for (i, &(c, value)) in trials.iter().enumerate() {
            if let Some(apart) = scored[i] {
                if apart < best && nearest[c].is_none_or(|(a, _)| apart < a) {
                    nearest[c] = Some((apart, value));
                }
            }
        }
        let Some((one, (apart_one, value_one))) =
            nearest.iter().enumerate().filter_map(|(c, n)| n.map(|n| (c, n))).min_by(|a, b| a.1.0.total_cmp(&b.1.0))
        else {
            break;
        };
        let mut together = model.clone();
        for (c, n) in nearest.iter().enumerate() {
            if let Some((_, value)) = n {
                (controls[c].set)(&mut together, controls[c].index, *value);
            }
        }
        let apart_together = if nearest.iter().filter(|n| n.is_some()).count() > 1 {
            heard_apart(&together, x, noise, rate).unwrap_or(f64::INFINITY)
        } else {
            f64::INFINITY
        };
        if apart_together < apart_one {
            *model = together;
            best = apart_together;
        } else {
            (controls[one].set)(model, controls[one].index, value_one);
            best = apart_one;
        }
    }
    level_whole(model, whole, rate)
}

/// A number as short as it can be said: 2, 1.5, 0.707.
fn trim_number(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A struck object of three modes, after a quarter second of near silence, offset and
    /// a little noisy, in stereo.
    fn struck(rate: u32) -> Sound {
        let modes = [(440.0, 1.0, 2.0), (1210.0, 0.5, 1.0), (2380.0, 0.3, 0.5)];
        let mut seed = 1u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f64 / (1u32 << 24) as f64 - 0.5
        };
        let delay = rate as usize / 4;
        let samples: Vec<f32> = (0..rate as usize * 3)
            .map(|n| {
                let mut s = 0.05 + 1e-4 * noise();
                if n >= delay {
                    let t = (n - delay) as f64 / f64::from(rate);
                    for (f, a, t60) in modes {
                        s += 0.3 * a * (TAU * f * t).sin() * (-LN_1000 * t / t60).exp();
                    }
                }
                s as f32
            })
            .collect();
        Sound { rate, left: samples.clone(), right: samples }
    }

    #[test]
    fn the_modes_of_a_struck_sound_are_found_with_their_decays() {
        let prepared = prepare(&struck(48_000)).unwrap();
        let modes = find_modes(&prepared.x, prepared.rate, 16, None, &[]);
        for (f, t60) in [(440.0, 2.0), (1210.0, 1.0), (2380.0, 0.5)] {
            let m = modes.iter().find(|m| (m.hertz / f - 1.0).abs() < 0.002).unwrap_or_else(|| panic!("no mode at {f} Hz in {modes:?}"));
            assert!((m.t60 / t60 - 1.0).abs() < 0.15, "{f} Hz rings {} s, not {t60}", m.t60);
        }
    }

    #[test]
    fn a_struck_sound_is_imitated_at_its_key_and_near() {
        let imitation =
            imitate(&struck(44_100), &Options { modes: 16, budget: 0, name: "test".into(), kind: None, engine: Engine::Physical, seed: 1, tuned: None, sustain: false, tune: Tune::default() }, &mut |_| {}).unwrap();
        assert_eq!(imitation.key, 69, "{:?}", imitation.said);
        assert!(imitation.said.iter().any(|l| l.contains("struck or plucked")), "{:?}", imitation.said);
        assert!(imitation.heard_db < 5.0, "{} dB apart: {:?}", imitation.heard_db, imitation.said);
        assert!(imitation.said.iter().any(|l| l.contains("offset")), "{:?}", imitation.said);
        let saved = calmsynth_patchfile::from_text(&imitation.text).unwrap();
        calmsynth_patchfile::load(&saved).unwrap();
    }

    #[test]
    fn a_held_harmonic_sound_is_not_taken_for_struck() {
        let rate = 44_100u32;
        let f0 = 220.0;
        let samples: Vec<f32> = (0..rate as usize * 2)
            .map(|n| {
                let t = n as f64 / f64::from(rate);
                let rise = (t / 0.08).min(1.0);
                let s: f64 = (1..=20).map(|k| (TAU * f0 * k as f64 * t).sin() / k as f64).sum();
                (0.2 * rise * s) as f32
            })
            .collect();
        let sound = Sound { rate, left: samples.clone(), right: samples };
        let imitation = imitate(&sound, &Options { modes: 32, budget: 0, name: "held".into(), kind: None, engine: Engine::Physical, seed: 1, tuned: None, sustain: false, tune: Tune::default() }, &mut |_| {}).unwrap();
        assert_eq!(imitation.key, 57, "{:?}", imitation.said);
        assert!(imitation.said.iter().any(|l| l.contains("as long as it is played")), "{:?}", imitation.said);
    }

    #[test]
    fn a_held_sine_is_a_held_tone_at_its_own_pitch() {
        let rate = 44_100u32;
        let samples: Vec<f32> = (0..rate as usize)
            .map(|n| (0.1 * (TAU * 440.0 * n as f64 / f64::from(rate)).sin()) as f32)
            .collect();
        let sound = Sound { rate, left: samples.clone(), right: samples };
        let imitation = imitate(&sound, &Options { modes: 32, budget: 40, name: "sine".into(), kind: None, engine: Engine::Physical, seed: 1, tuned: None, sustain: false, tune: Tune::default() }, &mut |_| {}).unwrap();
        assert_eq!(imitation.key, 69, "{:?}", imitation.said);
        assert!(imitation.said.iter().any(|l| l.contains("a held tone")), "{:?}", imitation.said);
        assert!(imitation.heard_db < 8.0, "{} dB apart: {:?}", imitation.heard_db, imitation.said);
    }

    /// A saw pluck: every harmonic, falling fast, as an analog shot.
    fn pluck(rate: u32) -> Sound {
        let samples: Vec<f32> = (0..rate as usize / 2)
            .map(|n| {
                let t = n as f64 / f64::from(rate);
                let s: f64 = (1..=30).map(|k| (TAU * 110.0 * k as f64 * t).sin() / k as f64).sum();
                (0.2 * s * (-6.0 * t).exp()) as f32
            })
            .collect();
        Sound { rate, left: samples.clone(), right: samples }
    }

    #[test]
    fn the_players_settings_reach_the_patch() {
        let made = |engine, tune| {
            let options = Options { modes: 32, budget: 20, name: "pluck".into(), kind: None, engine, seed: 1, tuned: None, sustain: false, tune };
            imitate(&pluck(44_100), &options, &mut |_| {}).unwrap().text
        };
        let plain = made(Engine::Additive, Tune::default());
        assert!(plain.contains("\"time tracking\": 0.0"), "it lasts as long at every key unless asked");
        assert!(plain.contains("length follows pitch"), "with a macro to bring it back");
        let tuned = made(Engine::Additive, Tune { length_follows_pitch: 0.5, fixed_formants: false, ..Tune::default() });
        assert!(tuned.contains("\"time tracking\": 0.5"));
        assert!(tuned.contains("\"formants\": 0.0"));
        assert!(made(Engine::Analog, Tune::default()).contains("\"reverb\""));
        let dry = made(Engine::Analog, Tune { room: false, tone_match: false, ..Tune::default() });
        assert!(!dry.contains("\"reverb\""), "no room");
        assert!(!dry.contains("\"filter table\""), "no tone through time");
    }

    #[test]
    fn a_wavetable_plays_a_pluck_at_its_key_near_and_refuses_noise() {
        let options = |engine| Options { modes: 32, budget: 30, name: "pluck".into(), kind: None, engine, seed: 1, tuned: None, sustain: false, tune: Tune::default() };
        let imitation = imitate(&pluck(44_100), &options(Engine::Wavetable), &mut |_| {}).unwrap();
        assert_eq!(imitation.key, 45, "{:?}", imitation.said);
        assert!(imitation.heard_db < 4.0, "{} dB apart: {:?}", imitation.heard_db, imitation.said);
        calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&imitation.text).unwrap()).unwrap();
        assert!(imitate(&hiss(44_100), &options(Engine::Wavetable), &mut |_| {}).is_err());
    }

    /// A burst of hiss, a sixth of a second, falling: a puff of air.
    fn hiss(rate: u32) -> Sound {
        let mut rolls = Rolls::new(3);
        let samples: Vec<f32> = (0..rate as usize / 2)
            .map(|n| {
                let t = n as f64 / f64::from(rate);
                (0.5 * (2.0 * rolls.next() - 1.0) * (-12.0 * t).exp()) as f32
            })
            .collect();
        Sound { rate, left: samples.clone(), right: samples }
    }

    #[test]
    fn shaped_noise_follows_a_puff_of_air_at_middle_c() {
        let options = Options { modes: 32, budget: 30, name: "puff".into(), kind: None, engine: Engine::Noise, seed: 1, tuned: None, sustain: false, tune: Tune::default() };
        let imitation = imitate(&hiss(44_100), &options, &mut |_| {}).unwrap();
        assert_eq!(imitation.key, 60, "{:?}", imitation.said);
        assert!(imitation.text.contains("It plays as recorded at C4, velocity"), "the description names the patch's key");
        assert!(imitation.heard_db < 4.0, "{} dB apart: {:?}", imitation.heard_db, imitation.said);
        calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&imitation.text).unwrap()).unwrap();
    }

    #[test]
    fn an_additive_imitation_stays_under_full_scale_across_the_keys() {
        // A puff of air near full scale, whose partials line up into more than it at some keys.
        let mut sound = hiss(44_100);
        for s in sound.left.iter_mut().chain(&mut sound.right) {
            *s *= 1.9;
        }
        let options = Options { modes: 32, budget: 30, name: "puff".into(), kind: None, engine: Engine::Additive, seed: 1, tuned: None, sustain: false, tune: Tune::default() };
        let imitation = imitate(&sound, &options, &mut |_| {}).unwrap();
        for key in (24..=108).step_by(12) {
            let pressed = [play::Timed { seconds: 0.0, played: calmsynth_engine::Played::Pressed { key, velocity: 1.0 } }];
            let heard = play::render_unlimited(&imitation.document, 44_100, &pressed, &[], Tail::Seconds(1.0), &[]).unwrap();
            let peak = heard.left.iter().chain(&heard.right).fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak <= 1.0, "{} peaks at {peak}", key_name(key));
        }
    }

    #[test]
    fn a_recording_is_not_measured_by_what_was_in_its_place_in_memory() {
        let tone = |hertz: f64| (0..22_050).map(|n| 0.3 * (TAU * hertz * n as f64 / 44_100.0).sin()).collect::<Vec<f64>>();
        let (low, high) = (tone(220.0), tone(1760.0));
        let mut place = low.clone();
        let own = heard_against(&low, &place, &[], 44_100.0);
        place.copy_from_slice(&high);
        assert!(heard_against(&low, &place, &[], 44_100.0) > own + 3.0);
        assert!((heard_against(&high, &place, &[], 44_100.0) - own).abs() < 1.0);
    }

    #[test]
    fn the_kit_finds_a_blueprint_for_a_puff_of_air() {
        let options = Options { modes: 32, budget: 30, name: "puff".into(), kind: None, engine: Engine::Kit, seed: 1, tuned: None, sustain: false, tune: Tune::default() };
        let imitation = imitate(&hiss(44_100), &options, &mut |_| {}).unwrap();
        assert!(imitation.said.iter().any(|l| l.contains("blueprint")), "{:?}", imitation.said);
        assert!(imitation.text.contains("sound script"), "the patch plays the kit");
        calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&imitation.text).unwrap()).unwrap();
    }

    #[test]
    fn the_synthesizers_play_a_pluck_at_its_key_and_load() {
        for engine in [Engine::Fm, Engine::Analog, Engine::Additive] {
            let options = Options { modes: 32, budget: 30, name: "pluck".into(), kind: None, engine, seed: 1, tuned: None, sustain: false, tune: Tune::default() };
            let imitation = imitate(&pluck(44_100), &options, &mut |_| {}).unwrap();
            assert_eq!(imitation.key, 45, "{engine:?}: {:?}", imitation.said);
            assert!(imitation.heard_db < 12.0, "{engine:?}: {} dB apart: {:?}", imitation.heard_db, imitation.said);
            let saved = calmsynth_patchfile::from_text(&imitation.text).unwrap();
            calmsynth_patchfile::load(&saved).unwrap();
        }
    }

    /// A voice of sorts: ten harmonics through a formant about 700 Hz, its pitch sliding from
    /// 150 Hz up an octave over `seconds`, then a quarter second of hiss.
    fn sliding(rate: u32, seconds: f64) -> (Vec<f32>, impl Fn(f64) -> f64) {
        let pitch = move |t: f64| 150.0 * (0.5 * (1.0 - (TAU * t / (2.0 * seconds)).cos())).exp2();
        let mut seed = 7u32;
        let mut cycles = 0.0;
        let total = ((seconds + 0.25) * f64::from(rate)) as usize;
        let samples = (0..total)
            .map(|n| {
                let t = n as f64 / f64::from(rate);
                if t >= seconds {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    return (0.05 * ((seed >> 8) as f64 / (1u32 << 24) as f64 - 0.5)) as f32;
                }
                let f = pitch(t);
                let mut v = 0.0;
                for k in 1..=10 {
                    let h = k as f64 * f;
                    let shape = 1.0 / (1.0 + ((h - 700.0) / 300.0).powi(2));
                    v += 0.3 * shape * (TAU * k as f64 * cycles).sin();
                }
                cycles += f / f64::from(rate);
                v as f32
            })
            .collect();
        (samples, pitch)
    }

    #[test]
    fn a_click_at_the_start_is_played_by_the_attack() {
        // A decaying tone above where a pitch is followed, with a sharp click of noise in its
        // first 5 ms, which the partials, measured over periods of the tone, smear: the attack's
        // sines play it.
        let rate = 44_100u32;
        let mut seed = 3u32;
        let samples: Vec<f32> = (0..rate as usize)
            .map(|n| {
                let t = n as f64 / f64::from(rate);
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let click = if t < 0.005 { 1.6 * ((seed >> 8) as f64 / (1u32 << 24) as f64 - 0.5) } else { 0.0 };
                (0.2 * (-4.0 * t).exp() * (TAU * 2500.0 * t).sin() + click) as f32
            })
            .collect();
        let sound = Sound { rate, left: samples.clone(), right: samples };
        let options = Options { modes: 16, budget: 30, name: "click".into(), kind: None, engine: Engine::Additive, seed: 1, tuned: None, sustain: false, tune: Tune::default() };
        let imitation = imitate(&sound, &options, &mut |_| {}).unwrap();
        assert!(imitation.said.iter().any(|l| l.contains("click or scrape")), "{:?}", imitation.said);
        assert!(imitation.text.contains("attack sines"), "no attack in the patch");
        assert!(imitation.text.contains("\"one shot\": true"), "the attack would stop where the key is let go");
        calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&imitation.text).unwrap()).unwrap();
    }

    #[test]
    fn a_sliding_pitch_is_followed_to_a_few_cents_and_hiss_is_not_voiced() {
        let rate = 44_100u32;
        let (samples, pitch) = sliding(rate, 1.0);
        let x: Vec<f64> = samples.iter().map(|&v| f64::from(v)).collect();
        let followed = track::track(&x, f64::from(rate));
        for m in (20..180).step_by(10) {
            let t = m as f64 * track::HOP;
            let cents = 1200.0 * (followed.hertz[m] / pitch(t)).log2();
            assert!(cents.abs() < 15.0, "at {t:.2} s: {} Hz, not {} Hz", followed.hertz[m], pitch(t));
            assert!(followed.voiced[m] > 0.9, "at {t:.2} s: voiced {}", followed.voiced[m]);
        }
        let hiss = &followed.voiced[(1.08 / track::HOP) as usize..(1.2 / track::HOP) as usize];
        assert!(hiss.iter().all(|&v| v < 0.3), "the hiss is voiced: {hiss:?}");
    }

    #[test]
    fn a_harmonic_of_a_sliding_pitch_is_measured_at_its_level() {
        let rate = 44_100u32;
        let (samples, pitch) = sliding(rate, 1.0);
        let x: Vec<f64> = samples.iter().map(|&v| f64::from(v)).collect();
        let hertz: Vec<f64> = (0..x.len()).map(|n| pitch(n as f64 / f64::from(rate))).collect();
        let cycles = track::cycles_of(&hertz, f64::from(rate));
        let (levels, _) = track::harmonic(&x, &cycles, 3, (f64::from(rate) / 150.0) as usize, f64::from(rate));
        for t in [0.2, 0.5, 0.8] {
            let h = 3.0 * pitch(t);
            let wanted = 0.3 / (1.0 + ((h - 700.0) / 300.0).powi(2));
            let got = levels[(t / HOP_SECONDS) as usize];
            assert!((got / wanted - 1.0).abs() < 0.05, "at {t} s: {got}, not {wanted}");
        }
    }

    #[test]
    fn a_voice_that_slides_is_rebuilt_along_its_pitch() {
        let rate = 44_100u32;
        let (samples, _) = sliding(rate, 1.0);
        let sound = Sound { rate, left: samples.clone(), right: samples };
        let options = Options { modes: 32, budget: 30, name: "slide".into(), kind: None, engine: Engine::Additive, seed: 1, tuned: None, sustain: false, tune: Tune::default() };
        let imitation = imitate(&sound, &options, &mut |_| {}).unwrap();
        assert!(imitation.said.iter().any(|l| l.contains("followed along it")), "{:?}", imitation.said);
        assert!(imitation.heard_db < 5.0, "{} dB apart: {:?}", imitation.heard_db, imitation.said);
        assert!(imitation.text.contains("\"pitch track\": true"), "no pitch track in the patch");
        calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&imitation.text).unwrap()).unwrap();
    }

    #[test]
    fn additive_rebuilds_partials_that_swell_and_beat_closely() {
        // Two partials an ADSR could never draw: a fundamental beating at 3 Hz as it dies, and
        // a fifth harmonic swelling in after it, then falling. The table follows both.
        let rate = 44_100u32;
        let samples: Vec<f32> = (0..rate as usize)
            .map(|n| {
                let t = n as f64 / f64::from(rate);
                let first = (-3.0 * t).exp() * (0.6 + 0.4 * (TAU * 3.0 * t).cos()) * (TAU * 220.0 * t).sin();
                let fifth = 0.5 * (t / 0.3).min(1.0) * (-4.0 * (t - 0.3).max(0.0)).exp() * (TAU * 1100.0 * t).sin();
                (0.3 * (first + fifth)) as f32
            })
            .collect();
        let sound = Sound { rate, left: samples.clone(), right: samples };
        let options = Options { modes: 32, budget: 30, name: "swell".into(), kind: None, engine: Engine::Additive, seed: 1, tuned: None, sustain: false, tune: Tune::default() };
        let imitation = imitate(&sound, &options, &mut |_| {}).unwrap();
        assert!(imitation.heard_db < 1.5, "{} dB apart: {:?}", imitation.heard_db, imitation.said);
    }

    #[test]
    fn a_table_frames_an_envelope_by_its_means_and_holds_each_partial_s_level_and_phase() {
        // Every hop's value 0.5 up to 0.1 s and then 1: frames 50 ms apart are the means.
        let envelope: Vec<f64> = (0..100).map(|i| if (i as f64) * HOP_SECONDS < 0.1 { 0.5 } else { 1.0 }).collect();
        let frames = framed(&envelope, 0.198, 4);
        assert!((frames[0] - 0.5).abs() < 1e-9 && (frames[3] - 1.0).abs() < 1e-9, "{frames:?}");
        // A partial of amplitude 0.25 at a quarter cycle is that harmonic of the frame.
        let table = table_of(&[vec![0.0, 0.0], vec![0.25, 0.25]], &[vec![0.0, 0.0], vec![0.25, 0.25]]);
        let bin = table.spectrum(1)[2];
        let amplitude = 2.0 * bin.abs() / calmsynth_dsp::wavetable::FRAME as f32;
        let phase = (f64::from(bin.im).atan2(f64::from(bin.re)) / TAU + 0.25).rem_euclid(1.0);
        assert!((amplitude - 0.25).abs() < 1e-5 && (phase - 0.25).abs() < 1e-5, "{amplitude} at {phase}");
    }

    #[test]
    fn another_seed_makes_another_version() {
        let options = |seed| Options { modes: 32, budget: 30, name: "pluck".into(), kind: None, engine: Engine::Analog, seed, tuned: None, sustain: false, tune: Tune::default() };
        let first = imitate(&pluck(44_100), &options(1), &mut |_| {}).unwrap();
        let again = imitate(&pluck(44_100), &options(1), &mut |_| {}).unwrap();
        let other = imitate(&pluck(44_100), &options(7), &mut |_| {}).unwrap();
        assert_eq!(first.text, again.text, "the same seed makes the same patch");
        assert_ne!(first.text, other.text, "another seed makes another");
    }

    #[test]
    fn an_envelope_is_fitted_to_what_it_makes() {
        // A partial made by a known attack, decay, sustain, and release, found again.
        let hold = 0.6;
        let envelope: Vec<f64> =
            (0..500).map(|i| 0.3 * adsr_at(i as f64 * HOP_SECONDS, 0.02, 0.25, 0.4, 0.15, hold)).collect();
        let s = shown(&envelope, 64, 44_100.0, hold, true, true).unwrap();
        // The curve it draws is the curve made, within 1.5 dB everywhere above 40 dB down, and
        // what it holds and how it lets go are the same.
        for (i, &e) in envelope.iter().enumerate() {
            let t = i as f64 * HOP_SECONDS;
            let f = s.peak * adsr_at(t, s.peak_at, s.decay, s.sustain, s.release, hold);
            if e > 0.003 && t > 0.03 {
                assert!((20.0 * (f / e).log10()).abs() < 1.5, "at {t} s: {f} for {e}: {s:?}");
            }
        }
        assert!((s.peak * s.sustain / 0.12 - 1.0).abs() < 0.05, "{s:?}");
        assert!((s.release / 0.15 - 1.0).abs() < 0.1, "{s:?}");
    }

    #[test]
    fn a_sound_stopped_short_is_let_go_where_it_stops() {
        let rate = 44_100.0;
        let x: Vec<f64> = (0..(rate * 0.8) as usize)
            .map(|n| if (n as f64) < 0.42 * rate { 0.3 * (TAU * 110.0 * n as f64 / rate).sin() } else { 0.0 })
            .collect();
        let cut = cut_at(&x, rate);
        assert!((cut - 0.42).abs() < 0.015, "{cut}");
    }

    #[test]
    #[ignore]
    fn time_envelope_modules() {
        for count in [1usize, 16, 64] {
            let mut modules = vec![
                module("output", "master", "global", json!({}), json!({})),
                module("note", "note", "per_voice", json!({}), json!({})),
                module("summed voices", "voice sum", "per_voice", json!({}), json!({})),
                module("harmonics", "partials", "per_voice", json!({ "shape": "saw", "partials": 64 }), json!({})),
                module("render", "render", "per_voice", json!({}), json!({})),
            ];
            let mut wires = vec![wire(("voice sum", "audio"), ("master", "audio"), "adds"), wire(("render", "audio"), ("voice sum", "audio"), "adds")];
            let mut last = "partials".to_string();
            for i in 0..count {
                let name = format!("env {i}");
                modules.push(module("envelopes", &name, "per_voice", json!({ "choose": "by number", "numbers": format!("{}", i + 1), "invert": false }), json!({ "decay": 1.0, "ratio": 1.0 })));
                wires.push(wire((&last, "partials"), (&name, "partials"), "adds"));
                last = name;
            }
            wires.push(wire((&last, "partials"), ("render", "partials"), "adds"));
            let v = json!({ "calmsynth": calmsynth_patchfile::FORMAT, "name": "t", "voices": 16, "modules": modules, "connections": wires, "tables": [] });
            let saved = calmsynth_patchfile::from_text(&v.to_string()).unwrap();
            let document = calmsynth_patchfile::load(&saved).unwrap();
            let t = std::time::Instant::now();
            for _ in 0..3 {
                played(&document, 48, 3.0, 44_100.0, 3.0).unwrap();
            }
            eprintln!("{count} envelopes modules: {:.1} ms a render of 3 s", t.elapsed().as_secs_f64() * 1000.0 / 3.0);
        }
    }

    /// A dive from 3 kHz to 500 Hz in 150 ms over a burst of hiss, dying away: a blaster's shot.
    fn shot(rate: u32) -> Sound {
        let mut phase = 0.0;
        let hiss = hiss(rate);
        let samples: Vec<f32> = (0..rate as usize * 7 / 10)
            .map(|n| {
                let t = n as f64 / f64::from(rate);
                phase += if t < 0.15 { 3000.0 * (1.0f64 / 6.0).powf(t / 0.15) } else { 500.0 } / f64::from(rate);
                let fall = (-7.0 * t).exp();
                (0.5 * fall * (TAU * phase).sin()) as f32 + 0.4 * fall as f32 * hiss.left[n % hiss.left.len()]
            })
            .collect();
        Sound { rate, left: samples.clone(), right: samples }
    }

    #[test]
    fn layers_play_a_shot_nearer_than_noise_and_once_however_long_it_is_held() {
        let sound = shot(44_100);
        let of = |engine| {
            let options = Options { modes: 32, budget: 30, name: "shot".into(), kind: None, engine, seed: 1, tuned: None, sustain: false, tune: Tune::default() };
            imitate(&sound, &options, &mut |_| {}).unwrap()
        };
        let (layers, noise) = (of(Engine::Layers), of(Engine::Noise));
        assert!(layers.heard_db < noise.heard_db, "{:.2} dB, noise {:.2}", layers.heard_db, noise.heard_db);
        assert_eq!(layers.key, 60);
        let seconds = sound.seconds();
        let held = played(&layers.document, 60, 3.0, 44_100.0, 3.0).unwrap();
        let tapped = played(&layers.document, 60, 0.05, 44_100.0, 3.0).unwrap();
        let rms = |v: &[f64], from: f64, to: f64| {
            let v = &v[(from * 44_100.0) as usize..(to * 44_100.0) as usize];
            (v.iter().map(|s| s * s).sum::<f64>() / v.len() as f64).sqrt()
        };
        // Held on, it is over; tapped, its tail is heard.
        assert!(rms(&held, seconds + 0.6, 3.0) < 1e-3 * rms(&held, 0.0, 0.2));
        assert!(rms(&tapped, 0.2, 0.3) > 0.4 * rms(&held, 0.2, 0.3));
        // Its file is the patch, tables and all.
        let read = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&layers.text).unwrap()).unwrap();
        assert!(judge(&read, &sound, 60, seconds).unwrap() < layers.heard_db + 0.5);
    }

    /// Three notes a fifth of a second apart, each ringing on through the next: 400, 1000, and
    /// 640 Hz.
    fn jingle(rate: u32) -> Sound {
        let samples: Vec<f32> = (0..rate as usize * 9 / 10)
            .map(|n| {
                let t = n as f64 / f64::from(rate);
                [(0.0, 400.0), (0.2, 1000.0), (0.4, 640.0)]
                    .iter()
                    .filter(|(start, _)| t >= *start)
                    .map(|(start, hertz)| {
                        let since = t - start;
                        0.3 * (since / 0.003).min(1.0) * (-8.0 * since).exp() * (TAU * hertz * since).sin()
                    })
                    .sum::<f64>() as f32
            })
            .collect();
        Sound { rate, left: samples.clone(), right: samples }
    }

    #[test]
    fn a_jingle_is_a_key_for_each_note_and_a_sequence_of_them_all() {
        let sound = jingle(44_100);
        let options =
            Options { modes: 32, budget: 30, name: "jingle".into(), kind: None, engine: Engine::Sequence, seed: 1, tuned: None, sustain: false, tune: Tune::default() };
        let imitation = imitate(&sound, &options, &mut |_| {}).unwrap();
        assert!(imitation.said.iter().any(|l| l.starts_with("3 notes were found in it")), "{:?}", imitation.said);
        // Over digital silence, which hears what no recording's floor would let through.
        assert!(imitation.heard_db < 4.5, "{:.2} dB", imitation.heard_db);
        assert_eq!(imitation.key, ALL_NOTES);
        // From the file, as a player has it.
        let read = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&imitation.text).unwrap()).unwrap();
        let play = |key: u8, hold: f64| played(&read, key, hold, 44_100.0, 1.6).unwrap();
        let level = |v: &[f64], from: f64, hertz: f64| {
            let v = &v[(from * 44_100.0) as usize..((from + 0.05) * 44_100.0) as usize];
            let (s, c) = v.iter().enumerate().fold((0.0, 0.0), |(s, c), (n, x)| {
                let a = TAU * hertz * n as f64 / 44_100.0;
                (s + x * a.sin(), c + x * a.cos())
            });
            2.0 * (s * s + c * c).sqrt() / v.len() as f64
        };
        // Each key its note alone, whole though it is only tapped.
        for (key, own, others) in [(60, 400.0, [1000.0, 640.0]), (61, 1000.0, [400.0, 640.0]), (62, 640.0, [400.0, 1000.0])] {
            let y = play(key, 0.05);
            for from in [0.02, 0.15] {
                for other in others {
                    assert!(level(&y, from, own) > 8.0 * level(&y, from, other), "{key} at {from}: {other} Hz in it");
                }
            }
            assert!(level(&y, 0.15, own) > 0.02, "{key} is cut short");
            assert!(y[(1.3 * 44_100.0) as usize..].iter().all(|s| s.abs() < 1e-3), "{key} does not end");
        }
        // Each by itself is a recording that makes an instrument of that note, at its own pitch.
        assert_eq!(imitation.notes.len(), 3);
        for note in &imitation.notes {
            let alone = Sound { rate: 44_100, left: note.sound.clone(), right: note.sound.clone() };
            let options = Options { engine: Engine::Additive, tuned: note.hertz, ..options.clone() };
            let made = imitate(&alone, &options, &mut |_| {}).unwrap();
            assert_eq!(Some(made.key), note.pitch);
            for (up, ratio) in [(0, 1.0), (4, (4.0f64 / 12.0).exp2()), (12, 2.0)] {
                let y = played(&made.document, made.key + up, 0.3, 44_100.0, 0.5).unwrap();
                // In tune: the key's own pitch, and not the recording's.
                let hertz = 440.0 * ((f64::from(made.key) - 69.0) / 12.0).exp2();
                assert!(level(&y, 0.05, hertz * ratio) > 0.025, "{hertz} Hz, {up} semitones up");
            }
        }
        // And one that goes on while it is held, a chord of it too, and ends when let go.
        let note = &imitation.notes[1];
        let alone = Sound { rate: 44_100, left: note.sound.clone(), right: note.sound.clone() };
        let options_held = Options { engine: Engine::Additive, tuned: note.hertz, sustain: true, ..options.clone() };
        let made = imitate(&alone, &options_held, &mut |_| {}).unwrap();
        let y = played(&made.document, made.key, 2.0, 44_100.0, 3.5).unwrap();
        let rms = |from: f64| {
            let v = &y[(from * 44_100.0) as usize..((from + 0.1) * 44_100.0) as usize];
            (v.iter().map(|s| s * s).sum::<f64>() / v.len() as f64).sqrt()
        };
        assert!((rms(1.8) / rms(0.5) - 1.0).abs() < 0.1, "{:.3} then {:.3}", rms(0.5), rms(1.8));
        assert!(rms(1.8) > 0.3 * rms(0.05) && rms(3.2) < 1e-3 * rms(1.8));
        // C3 all three in their time, and G3 a fifth up; a key with no note, nothing.
        let (all, up) = (play(48, 0.8), play(55, 0.8));
        for (from, hertz) in [(0.05, 400.0), (0.25, 1000.0), (0.45, 640.0)] {
            assert!(level(&all, from, hertz) > 0.1, "{hertz} Hz at {from}");
            assert!(level(&up, from, hertz * (7.0f64 / 12.0).exp2()) > 0.1, "{hertz} Hz a fifth up at {from}");
        }
        assert!(play(70, 0.5).iter().all(|s| s.abs() < 1e-3));
        // Held, it comes round; asked to play once, it does not.
        let heard = |document: &Document| {
            let y = played(document, 48, 2.4, 44_100.0, 2.4).unwrap();
            y[(1.1 * 44_100.0) as usize..].iter().any(|s| s.abs() > 0.02)
        };
        assert!(heard(&read));
        let once = Options { tune: Tune { loop_past_end: false, ..Tune::default() }, ..options.clone() };
        assert!(!heard(&imitate(&sound, &once, &mut |_| {}).unwrap().document));
        // One note is no sequence.
        assert!(imitate(&pluck(44_100), &options, &mut |_| {}).is_err_and(|e| e.contains("only one note")));
    }

    #[test]
    fn engines_are_read_by_their_names() {
        assert_eq!(Engine::parse("FM").unwrap(), Engine::Fm);
        assert_eq!(Engine::parse("analogue").unwrap(), Engine::Analog);
        assert_eq!(Engine::parse("best").unwrap(), Engine::Best);
        assert_eq!(Engine::parse("Additive").unwrap(), Engine::Additive);
        assert_eq!(Engine::parse("wavetable").unwrap(), Engine::Wavetable);
        assert_eq!(Engine::parse("noise").unwrap(), Engine::Noise);
        assert_eq!(Engine::parse("sound script").unwrap(), Engine::Kit);
        assert!(Engine::parse("granular").is_err());
    }

    #[test]
    fn flat_tops_are_drawn_back_in() {
        let truth: Vec<f64> = (0..2000).map(|n| (TAU * 100.0 * n as f64 / 48_000.0).sin()).collect();
        let mut clipped: Vec<f64> = truth.iter().map(|s| s.clamp(-0.95, 0.95)).collect();
        assert!(unclip(&mut clipped) > 0);
        let worst = truth.iter().zip(&clipped).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        assert!(worst < 0.02, "{worst} from the true wave");
    }

    #[test]
    fn silence_is_refused_with_a_reason() {
        let sound = Sound { rate: 44_100, left: vec![0.0; 44_100], right: vec![0.0; 44_100] };
        let result = imitate(&sound, &Options { modes: 8, budget: 0, name: "x".into(), kind: None, engine: Engine::Physical, seed: 1, tuned: None, sustain: false, tune: Tune::default() }, &mut |_| {});
        assert!(matches!(result, Err(ref e) if !e.is_empty()));
    }
}

// ---------------------------------------------------------------------------------------------
// Additive: the recording rebuilt from its own partials, as spectral modelling does it: each
// partial's tuning, level, and envelope measured, the envelopes corrected against the patch as
// it plays, and what the partials leave out given to a noise.

/// The most partials an additive imitation keeps.
const MOST_PARTIALS: usize = 192;
/// How much faster an additive imitation's table plays above its root: none, so the sound lasts
/// as long at every key, as the player asked (29 December 2026); a smaller bar or bell rings
/// shorter, and the length follows pitch macro brings that back.
fn time_tracking(tune: &Tune) -> f64 {
    std::env::var("CALMSYNTH_IMITATE_TIME").ok().and_then(|v| v.parse().ok()).unwrap_or(tune.length_follows_pitch.clamp(0.0, 1.0))
}

/// The most harmonics of a pitch that moves an additive imitation follows.
const MOST_TRACKED: usize = 256;
/// The most envelopes modules an additive imitation has, its partials gathered among them.
const ENVELOPE_GROUPS: usize = 64;

/// One partial of an additive imitation.
#[derive(Clone, Debug)]
struct Partial {
    /// Its frequency over the note's.
    ratio: f64,
    /// Its level at its loudest, where 1 is a sine at full scale.
    level: f64,
    attack: f64,
    /// Seconds to fall 60 dB towards its sustain.
    decay: f64,
    /// What it holds at while the key is, over its loudest.
    sustain: f64,
    /// Seconds to fall 60 dB once the key is let go.
    release: f64,
}

/// What a partial's envelope shows.
#[derive(Clone, Copy, Debug)]
struct Shown {
    peak: f64,
    peak_at: f64,
    sustain: f64,
    decay: f64,
    release: f64,
}

/// A line's slope through the envelope in dB from `from`, until it is 40 dB down, as seconds to
/// fall 60 dB; none where it is too short to tell.
fn fall_from(envelope: &[f64], from: usize) -> Option<f64> {
    let hop = HOP_SECONDS;
    let first = *envelope.get(from)?;
    if first <= 1e-12 {
        return None;
    }
    let points: Vec<(f64, f64)> = envelope[from..]
        .iter()
        .enumerate()
        .take_while(|&(_, &e)| e > first * 0.01)
        .map(|(i, &e)| (i as f64 * hop, 20.0 * e.max(1e-12).log10()))
        .collect();
    if points.len() < 5 {
        return None;
    }
    let n = points.len() as f64;
    let (mx, my) = (points.iter().map(|p| p.0).sum::<f64>() / n, points.iter().map(|p| p.1).sum::<f64>() / n);
    let slope = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>()
        / points.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>().max(1e-12);
    Some(if slope >= -0.5 { 60.0 } else { (-60.0 / slope).clamp(0.005, 60.0) })
}

/// The envelope an attack, decay, sustain, and release make, at `t` seconds, its loudest 1:
/// a straight rise, then a fall of 60 dB in `decay` towards the sustain, and from where it is
/// when the key is let go at `hold` a fall of 60 dB in `release`.
fn adsr_at(t: f64, a: f64, d: f64, s: f64, r: f64, hold: f64) -> f64 {
    // As the envelopes module has it: the rise times the fall, both from the key.
    let before = |t: f64| (t / a.max(1e-9)).min(1.0) * (s + (1.0 - s) * 10f64.powf(-3.0 * t / d));
    if hold > 0.0 && t > hold {
        before(hold) * 10f64.powf(-3.0 * (t - hold) / r)
    } else {
        before(t)
    }
}

/// What a partial's envelope shows, as the attack, decay, sustain, and release nearest it in
/// dB, found by a search from what [`shown_roughly`] reads off it: each of them moved in turn,
/// by less and less, while that brings it nearer.
fn shown(envelope: &[f64], width: usize, rate: f64, hold: f64, held: bool, fitted: bool) -> Option<Shown> {
    let rough = shown_roughly(envelope, width, rate, hold, held)?;
    if !fitted {
        return Some(rough);
    }
    // Every 5 ms, or as often as keeps it to 300 points, floored 50 dB under its loudest.
    let step = (envelope.len() / 300).max(3);
    let floor = rough.peak * 0.003;
    let points: Vec<(f64, f64)> = envelope
        .iter()
        .enumerate()
        .step_by(step)
        .map(|(i, &e)| (i as f64 * HOP_SECONDS, 20.0 * e.max(floor).log10()))
        .collect();
    let floor_db = 20.0 * floor.log10();
    let has_hold = hold > 0.0 && hold < envelope.len() as f64 * HOP_SECONDS - 0.03;
    // Searched as the peak, the attack, the decay, the level held (the peak times the sustain,
    // so that moving the peak does not move what is held), and the release.
    let cost = |v: &[f64; 5]| -> f64 {
        let [peak, a, d, held_level, r] = *v;
        let s = (held_level / peak).clamp(0.0, 1.0);
        points
            .iter()
            .map(|&(t, db)| {
                let m = (20.0 * (peak * adsr_at(t, a, d, s, r, if has_hold { hold } else { 0.0 })).max(1e-12).log10()).max(floor_db);
                (m - db).powi(2)
            })
            .sum()
    };
    let mut v = [
        rough.peak,
        rough.peak_at.max(0.001),
        rough.decay,
        if held { (rough.sustain * rough.peak).max(rough.peak * 1e-3) } else { 0.0 },
        rough.release,
    ];
    let mut best = cost(&v);
    let limits = [(1e-6, 100.0), (0.0005, 4.0), (0.005, 60.0), (0.0, 100.0), (0.005, 60.0)];
    let mut factor: f64 = 2.0;
    for _ in 0..9 {
        for _ in 0..3 {
            for i in 0..5 {
                if (i == 3 && !held) || (i == 4 && !has_hold) {
                    continue;
                }
                for up in [true, false] {
                    let mut trial = v;
                    trial[i] = if up { v[i] * factor } else { v[i] / factor }.clamp(limits[i].0, limits[i].1);
                    // The peak and what is held together, as a level moved whole.
                    if i == 0 && held {
                        trial[3] = if up { v[3] * factor } else { v[3] / factor };
                    }
                    let c = cost(&trial);
                    if c < best {
                        best = c;
                        v = trial;
                    }
                }
            }
        }
        factor = factor.sqrt();
    }
    let [peak, attack, decay, held_level, release] = v;
    let sustain = (held_level / peak).clamp(0.0, 1.0);
    Some(Shown { peak, peak_at: attack, sustain, decay, release: if has_hold { release } else { rough.release } })
}

/// What a partial's envelope shows, read off it, held for `hold` seconds, or to its end
/// where that is 0.
fn shown_roughly(envelope: &[f64], width: usize, rate: f64, hold: f64, held: bool) -> Option<Shown> {
    let hop = HOP_SECONDS;
    let end = if hold > 0.0 { ((hold / hop) as usize).min(envelope.len()) } else { envelope.len() };
    if end < 8 {
        return None;
    }
    let (top_at, &peak) = envelope[..end].iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    if peak <= 1e-9 {
        return None;
    }
    let (sustain, decay) = if held {
        let from = top_at.max((0.6 * end as f64) as usize).min(end - 1);
        let mut part = envelope[from..end].to_vec();
        part.sort_by(f64::total_cmp);
        let s = (part[part.len() / 2] / peak).clamp(0.0, 1.0);
        // Where it falls halfway to its sustain, in dB, says how fast it falls to it.
        let decay = if s < 0.9 {
            let middle = peak * s.max(1e-6).sqrt();
            match envelope[top_at..end].iter().position(|&e| e <= middle) {
                Some(k) if k > 0 && s > 1e-6 => {
                    let r = ((s.sqrt() - s) / (1.0 - s)).clamp(1e-6, 0.999);
                    (-3.0 * k as f64 * hop / r.log10()).clamp(0.005, 30.0)
                }
                _ => fall_from(&envelope[..end], top_at).unwrap_or(0.3),
            }
        } else {
            0.3
        };
        (s, decay)
    } else {
        (0.0, decay_of(&envelope[..end], width, rate).map_or(1.0, |d| d.1).min(60.0))
    };
    let release = if hold > 0.0 && end + 10 < envelope.len() {
        fall_from(envelope, end + ((0.02 / hop) as usize)).unwrap_or(if held { 0.3 } else { decay })
    } else if held {
        0.3
    } else {
        decay
    };
    // How long it takes to rise within 3 dB of its loudest: steadier than where the loudest
    // falls, which on a held partial can be anywhere along it.
    let rise = envelope[..=top_at].iter().position(|&e| e >= 0.708 * peak).unwrap_or(top_at);
    Some(Shown { peak, peak_at: rise as f64 * hop, sustain, decay, release })
}

/// Where a sound loud until then is stopped short: the last 10 ms from which it falls 30 dB
/// within 60 ms, having been within 25 dB of its loudest; 0 where it is not.
fn cut_at(x: &[f64], rate: f64) -> f64 {
    let hop = ((0.01 * rate) as usize).max(1);
    let db: Vec<f64> = x
        .chunks(hop)
        .map(|c| 10.0 * (c.iter().map(|s| s * s).sum::<f64>() / c.len() as f64).max(1e-24).log10())
        .collect();
    let peak = db.iter().copied().fold(f64::MIN, f64::max);
    (0..db.len().saturating_sub(6))
        .rev()
        .find(|&i| db[i] > peak - 25.0 && db[i + 6] < db[i] - 30.0)
        .map_or(0.0, |i| {
            // The frame it falls from, then on to the first frame that is down.
            let fall = (i..i + 6).find(|&j| db[j + 1] < db[i] - 10.0).unwrap_or(i);
            (fall + 1) as f64 * hop as f64 / rate
        })
}

/// The partials' envelopes, as the patch writes them: the partials gathered by how alike their
/// envelopes are, at most [`ENVELOPE_GROUPS`] gatherings, by k-means on their times' logs and
/// their sustains, weighted by their energy; each gathering one envelopes module, its times the
/// geometric mean of its partials' by their energy. Every module costs the engine as much each
/// sample whatever it does, so fewer is faster, and partials alike lose little by sharing.
fn envelope_groups(partials: &[Partial], hold: f64) -> Vec<(String, Partial)> {
    // As few as keep every partial's envelope within 0.75 dB of its own, on average over its
    // first seconds, by their energy: worked out from the envelopes, not played.
    let horizon = (hold + 1.5).clamp(0.5, 8.0);
    let times: Vec<f64> = (1..=120).map(|i| horizon * i as f64 / 120.0).collect();
    let curve = |q: &Partial| -> Vec<f64> {
        times.iter().map(|&t| 20.0 * adsr_at(t, q.attack, q.decay, q.sustain, q.release, hold).max(1e-3).log10()).collect()
    };
    let own: Vec<Vec<f64>> = partials.iter().map(curve).collect();
    let weights: Vec<f64> = partials.iter().map(|q| q.level * q.level + 1e-12).collect();
    let total: f64 = weights.iter().sum();
    let most = partials.len().min(ENVELOPE_GROUPS);
    let mut k = most.min(4);
    loop {
        let groups = gathered(partials, k);
        if k >= most {
            return groups;
        }
        let mut off = 0.0;
        for (numbers, q) in &groups {
            let shared = curve(q);
            for place in places_of(numbers) {
                let d = own[place].iter().zip(&shared).map(|(a, b)| (a - b).abs()).sum::<f64>() / times.len() as f64;
                off += weights[place] * d;
            }
        }
        if off / total <= -1.0 {
            return groups;
        }
        k = (k + 2).min(most);
    }
}

/// The places from 0 of the partials a numbers setting names: "1, 3, 5-9".
fn places_of(numbers: &str) -> Vec<usize> {
    numbers
        .split(',')
        .flat_map(|part| {
            let part = part.trim();
            let (a, b) = part.split_once('-').unwrap_or((part, part));
            let (a, b) = (a.trim().parse::<usize>().unwrap_or(1), b.trim().parse::<usize>().unwrap_or(1));
            (a..=b).map(|n| n - 1).collect::<Vec<_>>()
        })
        .collect()
}

/// The band of what the recording has and the patch lacks while the partials sound, after
/// the start's burst: the centre and Q of a band pass that holds it, from the surplus of the
/// recording's power over the patch's, frame by frame, where the patch has under half of it;
/// none where that surplus is under a hundredth of the recording.
fn leftover_band(model: &Model, x: &[f64], rate: f64) -> Result<Option<(f64, f64)>, String> {
    let seconds = (x.len() as f64 / rate).min(3.0);
    let y = played(&model.document(Heard::All)?, model.key, model.hold, rate, seconds)?;
    let frame = ((0.09 * rate) as usize).next_power_of_two();
    let from = (0.1 * rate) as usize;
    let to = ((model.hold.min(seconds) * rate) as usize).min(y.len()).min(x.len());
    if to < from + frame {
        return Ok(None);
    }
    let (mut surplus, mut whole, mut bin) = (Vec::<f64>::new(), 0.0, 0.0);
    let mut at = from;
    while at + frame <= to {
        let (mx, b) = spectrum(x, at, frame, rate);
        let (my, _) = spectrum(&y, at, frame, rate);
        bin = b;
        if surplus.is_empty() {
            surplus = vec![0.0; mx.len()];
        }
        for k in 0..mx.len() {
            let (t, p) = (mx[k] * mx[k], my[k] * my[k]);
            whole += t;
            if p < 0.5 * t {
                surplus[k] += t - p;
            }
        }
        at += frame / 2;
    }
    let total: f64 = surplus.iter().sum();
    if total < 0.01 * whole || total <= 0.0 {
        return Ok(None);
    }
    let octave = |k: usize| (k.max(1) as f64 * bin).log2();
    let centre = surplus.iter().enumerate().map(|(k, &e)| e * octave(k)).sum::<f64>() / total;
    let spread = (surplus.iter().enumerate().map(|(k, &e)| e * (octave(k) - centre).powi(2)).sum::<f64>() / total).sqrt();
    // A band two spreads wide, in octaves, as a Q.
    let width = (2.0 * spread).clamp(0.2, 6.0);
    let q = (1.0 / (2.0 * (std::f64::consts::LN_2 * width / 2.0).sinh())).clamp(0.3, 8.0);
    Ok(Some((2f64.powf(centre).clamp(60.0, 16_000.0), q)))
}

/// The partials gathered into `k` by k-means, as [`envelope_groups`] has it.
fn gathered(partials: &[Partial], k: usize) -> Vec<(String, Partial)> {
    let n = partials.len();
    if n == 0 {
        return Vec::new();
    }
    let features: Vec<[f64; 4]> = partials
        .iter()
        .map(|q| [q.attack.max(1e-4).ln(), q.decay.max(1e-3).ln(), 3.0 * q.sustain, q.release.max(1e-3).ln()])
        .collect();
    let weights: Vec<f64> = partials.iter().map(|q| q.level * q.level + 1e-12).collect();
    let k = n.min(k).max(1);
    // Started from the loudest partials, each a gathering of its own.
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| weights[b].total_cmp(&weights[a]));
    let mut centres: Vec<[f64; 4]> = order[..k].iter().map(|&i| features[i]).collect();
    let distance = |a: &[f64; 4], b: &[f64; 4]| a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f64>();
    let mut member = vec![0usize; n];
    for _ in 0..30 {
        let mut moved = false;
        for i in 0..n {
            let nearest = (0..k).min_by(|&a, &b| distance(&features[i], &centres[a]).total_cmp(&distance(&features[i], &centres[b]))).unwrap_or(0);
            if nearest != member[i] {
                member[i] = nearest;
                moved = true;
            }
        }
        for (c, centre) in centres.iter_mut().enumerate() {
            let total: f64 = (0..n).filter(|&i| member[i] == c).map(|i| weights[i]).sum();
            if total > 0.0 {
                for d in 0..4 {
                    centre[d] = (0..n).filter(|&i| member[i] == c).map(|i| weights[i] * features[i][d]).sum::<f64>() / total;
                }
            }
        }
        if !moved {
            break;
        }
    }
    let mut out = Vec::new();
    for c in 0..k {
        let members: Vec<usize> = (0..n).filter(|&i| member[i] == c).collect();
        if members.is_empty() {
            continue;
        }
        let total: f64 = members.iter().map(|&i| weights[i]).sum();
        let geometric = |f: fn(&Partial) -> f64| {
            (members.iter().map(|&i| weights[i] * f(&partials[i]).max(1e-6).ln()).sum::<f64>() / total).exp()
        };
        let q = Partial {
            ratio: partials[members[0]].ratio,
            level: partials[members[0]].level,
            attack: geometric(|q| q.attack),
            decay: geometric(|q| q.decay),
            sustain: members.iter().map(|&i| weights[i] * partials[i].sustain).sum::<f64>() / total,
            release: geometric(|q| q.release),
        };
        out.push((numbers_of(&members), q));
    }
    // In the order of their lowest partial, as a player reads them.
    out.sort_by_key(|(numbers, _)| numbers.split(|c: char| !c.is_ascii_digit()).next().and_then(|d| d.parse::<usize>().ok()).unwrap_or(0));
    out
}

/// Partials by their places from 0, as the envelopes module's numbers have them from 1, runs
/// joined: "1, 3, 5-9".
fn numbers_of(places: &[usize]) -> String {
    let mut parts = Vec::new();
    let mut k = 0;
    while k < places.len() {
        let mut end = k;
        while end + 1 < places.len() && places[end + 1] == places[end] + 1 {
            end += 1;
        }
        parts.push(if end == k { format!("{}", places[k] + 1) } else { format!("{}-{}", places[k] + 1, places[end] + 1) });
        k = end + 1;
    }
    parts.join(", ")
}

/// The partials that are harmonics of `lowest`, one to each, the louder where two are near one,
/// rising; and the rest, rising: where the harmonics hold half the partials' energy or more, at
/// the stretch measured or the one of a few that gathers the most.
fn harmonics_apart<'a>(chosen: &[&'a Mode], lowest: f64, stretch: Option<f64>) -> Option<(Vec<&'a Mode>, Vec<&'a Mode>)> {
    let number = |hertz: f64, b: f64| -> Option<usize> {
        let n = (hertz / lowest).round().max(1.0);
        // The stretched series rises faster than whole numbers: the number is the nearest whose
        // stretched place is within 2 percent.
        (1..=3).map(|d| n as i64 + 1 - d).filter(|&m| m >= 1).find_map(|m| {
            let m = m as f64;
            let at = lowest * m * (1.0 + b * m * m).sqrt();
            ((hertz / at - 1.0).abs() < 0.02).then_some(m as usize)
        })
    };
    let total: f64 = chosen.iter().map(|m| m.energy).sum();
    let gathered = |b: f64| chosen.iter().filter(|m| number(m.hertz, b).is_some()).map(|m| m.energy).sum::<f64>();
    let tries = [0.0, 1e-5, 3e-5, 1e-4, 3e-4, 1e-3];
    let b = stretch.unwrap_or_else(|| tries.into_iter().max_by(|&x, &y| gathered(x).total_cmp(&gathered(y))).unwrap_or(0.0));
    if total <= 0.0 || gathered(b) < 0.5 * total {
        return None;
    }
    // And a series a body shapes: of the first six harmonics, three or more within 30 dB of the
    // loudest. A marimba's bar has modes near 1, 4, and 10 times its lowest, whole numbers with
    // next to nothing between: modes of the bar itself, which move together with its size.
    let mut by_number = [0.0f64; 7];
    for m in chosen {
        if let Some(n) = number(m.hertz, b).filter(|&n| n <= 6) {
            by_number[n] = by_number[n].max(m.energy);
        }
    }
    let most = by_number.iter().copied().fold(0.0, f64::max);
    if most <= 0.0 || by_number[1..].iter().filter(|&&e| e >= 1e-3 * most).count() < 3 {
        return None;
    }
    let mut harmonics: Vec<&Mode> = Vec::new();
    let mut between: Vec<&Mode> = Vec::new();
    for &m in chosen {
        let Some(n) = number(m.hertz, b) else {
            between.push(m);
            continue;
        };
        match harmonics.last() {
            Some(&h) if number(h.hertz, b) == Some(n) => {
                // A second at the same harmonic, as a piano's second string: the louder stays.
                let (louder, quieter) = if m.heard() > h.heard() { (m, h) } else { (h, m) };
                harmonics.pop();
                harmonics.push(louder);
                between.push(quieter);
            }
            _ => harmonics.push(m),
        }
    }
    between.sort_by(|a, b| a.hertz.total_cmp(&b.hertz));
    Some((harmonics, between))
}

/// Seconds between the table's frames, at most: the table's own limit of frames spaces them
/// further for a long sound.
const FRAME_SECONDS: f64 = 0.003;

/// An envelope, read every [`HOP_SECONDS`], as `frames` evenly over the first `hold` seconds:
/// each the mean of the envelope over its share of the time, so nothing between is lost.
fn framed(envelope: &[f64], hold: f64, frames: usize) -> Vec<f64> {
    let spacing = hold / (frames - 1) as f64;
    (0..frames)
        .map(|j| {
            let at = j as f64 * spacing / HOP_SECONDS;
            let half = (0.5 * spacing / HOP_SECONDS).max(0.5);
            let (from, to) = (((at - half).ceil().max(0.0)) as usize, ((at + half).floor() as usize).min(envelope.len().saturating_sub(1)));
            if envelope.is_empty() {
                0.0
            } else if to < from {
                envelope[(at.round() as usize).min(envelope.len() - 1)]
            } else {
                envelope[from..=to].iter().sum::<f64>() / (to - from + 1) as f64
            }
        })
        .collect()
}

/// A partial's phase, read every [`HOP_SECONDS`], as `frames` evenly over the first `hold`
/// seconds: the mean of each frame's share, weighed by the partial's power, so that where it is
/// too quiet to say its phase does not shake it; where it is silent through a frame, the frame
/// before's.
fn framed_phase(levels: &[f64], phases: &[f64], hold: f64, frames: usize) -> Vec<f64> {
    let spacing = hold / (frames - 1) as f64;
    let loudest = levels.iter().copied().fold(0.0, f64::max);
    let mut made: Vec<f64> = Vec::with_capacity(frames);
    for j in 0..frames {
        let at = j as f64 * spacing / HOP_SECONDS;
        let half = (0.5 * spacing / HOP_SECONDS).max(0.5);
        let last = phases.len().min(levels.len()).saturating_sub(1);
        let (from, to) = (((at - half).ceil().max(0.0)) as usize, ((at + half).floor() as usize).min(last));
        let (mut sum, mut weight) = (0.0, 0.0);
        for k in from..=to.max(from).min(last) {
            let w = levels[k] * levels[k];
            sum += w * phases[k];
            weight += w;
        }
        let before = made.last().copied();
        made.push(if weight > (1e-3 * loudest).powi(2) { sum / weight } else { before.unwrap_or(0.0) });
    }
    made
}

/// The table of partials' levels: frame j has partial k's level `levels[k][j]` at harmonic
/// k + 1, as a sine.
fn table_of(levels: &[Vec<f64>], phases: &[Vec<f64>]) -> Wavetable {
    table_bent(levels, phases, &[])
}

/// As [`table_of`], each frame's offset its pitch in octaves from the root, from `bends`, where
/// there are any (wavetable (additive)'s pitch track).
fn table_bent(levels: &[Vec<f64>], phases: &[Vec<f64>], bends: &[f64]) -> Wavetable {
    use calmsynth_dsp::wavetable::{BINS, FRAME};
    let frames = levels.first().map_or(1, Vec::len).max(1);
    let spectra: Vec<Vec<calmsynth_dsp::fft::Complex>> = (0..frames)
        .map(|j| {
            let mut bins = vec![calmsynth_dsp::fft::Complex::ZERO; BINS];
            if let Some(&bend) = bends.get(j) {
                bins[0] = calmsynth_dsp::fft::Complex::new((bend * FRAME as f64) as f32, 0.0);
            }
            for (k, row) in levels.iter().enumerate().take(BINS - 2) {
                // A sine of amplitude a and phase p cycles is the bin -i a N / 2 e^(i tau p).
                let a = row[j] * FRAME as f64 / 2.0;
                let p = phases.get(k).and_then(|r| r.get(j)).copied().unwrap_or(0.0) * TAU;
                bins[k + 1] = calmsynth_dsp::fft::Complex::new((a * p.sin()) as f32, (-a * p.cos()) as f32);
            }
            bins
        })
        .collect();
    Wavetable::from_spectra(&spectra)
}

/// Each partial's release, at the pivot, and how it changes an octave up, as the envelopes
/// module has them: the line through the partials' releases in octaves, the louder weighed
/// more.
fn release_law(partials: &[Partial], pivot: f64) -> (f64, f64) {
    let points: Vec<(f64, f64, f64)> = partials
        .iter()
        .filter(|q| q.release > 0.0 && q.level > 0.0)
        .map(|q| ((q.ratio * pivot / pivot).max(1e-6).log2(), q.release.log2(), q.level.sqrt()))
        .collect();
    let total: f64 = points.iter().map(|p| p.2).sum();
    if total <= 0.0 {
        return (1.0, 1.0);
    }
    let (mx, my) = (
        points.iter().map(|p| p.0 * p.2).sum::<f64>() / total,
        points.iter().map(|p| p.1 * p.2).sum::<f64>() / total,
    );
    let sxx: f64 = points.iter().map(|p| p.2 * (p.0 - mx).powi(2)).sum();
    let sxy: f64 = points.iter().map(|p| p.2 * (p.0 - mx) * (p.1 - my)).sum();
    let slope = if sxx > 1e-9 { (sxy / sxx).clamp(-1.7, 0.6) } else { 0.0 };
    let at_pivot = 2f64.powf(my - slope * mx).clamp(0.01, 60.0);
    (at_pivot, 2f64.powf(slope))
}

/// A noise sine's phase, from its number: spread evenly at random, the same every time.
fn noise_phase(i: usize) -> f64 {
    let mut h = (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// Sines of the noise, evenly in pitch across the spectrum, half a semitone apart.
const NOISE_PARTIALS: usize = 200;

/// How the noise's sines wander: in level, dB; in pitch, cents; how often, hertz. A semitone
/// either way, two of their places, so that between them they leave no gaps.
const NOISE_WANDER: (f64, f64, f64) = (3.0, 100.0, 40.0);

/// Where the noise's sines sit, in hertz, from 60 Hz to below half the rate.
fn noise_places(rate: f64) -> Vec<f64> {
    let (low, high) = (60.0f64, (0.45 * rate).min(18_000.0));
    (0..NOISE_PARTIALS).map(|i| low * (high / low).powf((i as f64 + 0.5) / NOISE_PARTIALS as f64)).collect()
}

/// The power of `x` in each partial of noise's share of the spectrum, the bands meeting halfway
/// between neighbours in pitch, over a short window about each of the table's frames.
fn band_powers(x: &[f64], rate: f64, places: &[f64], hold: f64, frames: usize) -> Vec<Vec<f64>> {
    band_powers_over(x, rate, places, hold, frames, 0.02)
}

/// As [`band_powers`], on windows of about `window` seconds.
fn band_powers_over(x: &[f64], rate: f64, places: &[f64], hold: f64, frames: usize, window: f64) -> Vec<Vec<f64>> {
    let window = ((window * rate) as usize).next_power_of_two();
    let edges: Vec<f64> = (0..=places.len())
        .map(|i| match i {
            0 => places[0] * (places[0] / places[1]).sqrt(),
            i if i == places.len() => places[i - 1] * (places[i - 1] / places[i - 2]).sqrt(),
            i => (places[i - 1] * places[i]).sqrt(),
        })
        .collect();
    let rows: Vec<Vec<f64>> = crate::fit::in_parallel(frames, |j| {
        let centre = (j as f64 * hold / (frames - 1) as f64 * rate) as usize;
        let (m, bin) = spectrum(x, centre.saturating_sub(window / 2), window, rate);
        (0..places.len())
            .map(|i| {
                let (a, b) = ((edges[i] / bin).ceil() as usize, ((edges[i + 1] / bin).ceil() as usize).min(m.len()));
                (a..b.max(a)).map(|k| m[k] * m[k]).sum::<f64>()
            })
            .collect()
    });
    // Partial by partial, frame by frame, as the levels are kept.
    (0..places.len()).map(|i| rows.iter().map(|r| r[i]).collect()).collect()
}

/// The table set against the patch: the patch played, each partial measured as the recording
/// was, and each frame of each partial moved by how far its measure is from the recording's,
/// so that what the measuring smears, and what neighbours leak into one another, is taken out;
/// the nearest pass kept, as heard.
#[allow(clippy::too_many_arguments)]
fn correct_frames(
    model: &mut Model,
    levels: &mut Vec<Vec<f64>>,
    phases: &[Vec<f64>],
    target: &[Vec<f64>],
    rate: f64,
    count: usize,
    measure: &(dyn Fn(&[f64], usize) -> Vec<f64> + Sync),
    hold: f64,
    seconds: f64,
    noise: &[f64],
    whole: &[f64],
) -> Result<f64, String> {
    let frames = levels.first().map_or(2, Vec::len);
    let wanted: Vec<Vec<f64>> = target.iter().map(|e| framed(e, hold, frames)).collect();
    let mut kept = (f64::INFINITY, levels.clone(), model.gain_db);
    for pass in 0..CORRECTIONS {
        if let Some(s) = &mut model.synth {
            s.table = Some(Arc::new(table_bent(levels, phases, &s.bends)));
        }
        let y = played(&model.document(Heard::Modes)?, model.key, model.hold, rate, seconds)?;
        let apart = heard_of(&y, whole, noise, rate);
        if apart < kept.0 {
            kept = (apart, levels.clone(), model.gain_db);
        }
        if pass + 1 == CORRECTIONS {
            break;
        }
        let measured: Vec<Vec<f64>> =
            crate::fit::in_parallel(count, |k| framed(&measure(&y, k), hold, frames));
        let wide = if pass == 0 { (0.05, 20.0) } else { (0.5, 2.0) };
        for (k, row) in levels.iter_mut().enumerate() {
            let floor = wanted[k].iter().copied().fold(0.0, f64::max) * 1e-4;
            for (j, v) in row.iter_mut().enumerate() {
                let (t, made) = (wanted[k][j].max(floor), measured[k][j].max(floor));
                *v = (*v * (t / made).clamp(wide.0, wide.1)).clamp(0.0, 1e3);
            }
        }
    }
    let (apart, best, gain_db) = kept;
    *levels = best;
    model.gain_db = gain_db;
    if let Some(s) = &mut model.synth {
        s.table = Some(Arc::new(table_bent(levels, phases, &s.bends)));
    }
    Ok(apart)
}

/// The noise beside the partials: white noise through a vocoder, each band's level through time
/// measured from what the recording has beyond what the partials play, then set against the
/// patch, the patch's own power in a band less the partials' alone being what its noise plays
/// there. Kept only where it brings the patch nearer, as heard; how far under the partials it
/// is, in dB, where kept.
fn add_noise(
    model: &mut Model,
    frames: usize,
    rate: f64,
    hold: f64,
    seconds: f64,
    noise: &[f64],
    whole: &[f64],
) -> Result<Option<f64>, String> {
    let places = noise_places(rate);
    let bands = places.len();
    let play = |model: &Model| -> Result<Vec<f64>, String> {
        played(&model.document(Heard::Modes)?, model.key, model.hold, rate, seconds)
    };
    let alone = play(model)?;
    let before = heard_of(&alone, whole, noise, rate);
    let wanted = band_powers(whole, rate, &places, hold, frames);
    let partials_only = band_powers(&alone, rate, &places, hold, frames);
    let leftover: Vec<Vec<f64>> = wanted
        .iter()
        .zip(&partials_only)
        .map(|(t, p)| t.iter().zip(p).map(|(t, p)| if *p < 0.7 * t { t - p } else { 0.0 }).collect())
        .collect();
    let total_left: f64 = leftover.iter().flatten().sum();
    let total: f64 = wanted.iter().flatten().sum();
    if total <= 0.0 || total_left < 1e-3 * total {
        return Ok(None);
    }
    // A phase of each sine's own, the same in every frame: a sine that does not jump.
    let still: Vec<Vec<f64>> = (0..bands).map(|i| vec![noise_phase(i); frames]).collect();
    let mut with_noise = model.clone();
    let set = |model: &mut Model, levels: &[Vec<f64>]| {
        if let Some(s) = &mut model.synth {
            s.noise_table = Some(Arc::new(table_of(levels, &still)));
            s.noise_hertz = places.clone();
        }
    };
    // What a band plays for a guide of one: the guide held, and the noise measured while it is.
    // Measured with the partials silent, so that nothing of theirs is taken for noise.
    const GUIDE: f64 = 0.1;
    let mut calibrating = model.clone();
    set(&mut calibrating, &vec![vec![GUIDE; frames]; bands]);
    if let Some(s) = &mut calibrating.synth {
        let silent = s.table.as_ref().map_or(0, |t| t.frames().max(1));
        let count = s.partials.len().max(1);
        s.table = Some(Arc::new(table_of(&vec![vec![0.0; silent]; count], &vec![vec![0.0; silent]; count])));
    }
    let heard = band_powers(&play(&calibrating)?, rate, &places, hold, frames);
    let held_frames = ((hold / seconds.max(1e-9)) * frames as f64).clamp(1.0, frames as f64) as usize;
    let per_unit: Vec<f64> = heard
        .iter()
        .map(|row| {
            let mut v: Vec<f64> = row[..held_frames.min(row.len())].to_vec();
            v.sort_by(f64::total_cmp);
            v.get(v.len() / 2).copied().unwrap_or(0.0) / (GUIDE * GUIDE)
        })
        .collect();
    // A band that hardly answers its guide, at the edge of the spectrum, is not driven harder
    // than its neighbours' answer would need: the guide stays within full scale.
    let typical = {
        let mut v = per_unit.clone();
        v.sort_by(f64::total_cmp);
        v[v.len() / 2].max(1e-30)
    };
    let per_unit: Vec<f64> = per_unit.into_iter().map(|u| u.max(0.1 * typical)).collect();
    // The noise's shape smoothed, a few bands across and some tens of milliseconds along: a
    // vocoder's bands overlap, and what one band of it is set to is heard in its neighbours,
    // so a shape finer than they are is not what they play. And noise is noise: its level from
    // one moment to the next is not what any one short window of it shows.
    let across = 0usize;
    let along = ((0.004 / FRAME_SECONDS.max(hold / frames as f64)).round() as usize).max(1);
    let smooth: Vec<Vec<f64>> = (0..bands)
        .map(|i| {
            (0..frames)
                .map(|j| {
                    let (b0, b1) = (i.saturating_sub(across), (i + across).min(bands - 1));
                    let (f0, f1) = (j.saturating_sub(along), (j + along).min(frames - 1));
                    let mut sum = 0.0;
                    for row in &leftover[b0..=b1] {
                        sum += row[f0..=f1].iter().sum::<f64>();
                    }
                    sum / ((b1 - b0 + 1) * (f1 - f0 + 1)) as f64
                })
                .collect()
        })
        .collect();
    let mut shaped: Vec<Vec<f64>> =
        smooth.iter().zip(&per_unit).map(|(row, unit)| row.iter().map(|e| (e / unit).sqrt().min(1.0)).collect()).collect();
    // Set against the noise alone, measured as the recording was: what its wandering spreads
    // into its neighbours is taken out.
    for _ in 0..2 {
        set(&mut calibrating, &shaped);
        let made = band_powers(&play(&calibrating)?, rate, &places, hold, frames);
        for i in 0..bands {
            for j in 0..frames {
                if smooth[i][j] > 0.0 {
                    let made = made[i][j].max(1e-3 * smooth[i][j]).max(1e-30);
                    shaped[i][j] = (shaped[i][j] * (smooth[i][j] / made).sqrt().clamp(0.5, 2.0)).min(1.0);
                }
            }
        }
    }
    // How loud, as heard: a few levels about the measured one, the nearest kept.
    let mut best = (before, None::<Vec<Vec<f64>>>);
    for db in [-24.0, -18.0, -14.0, -10.0, -6.0] {
        let gain = 10f64.powf(db / 20.0);
        let levels: Vec<Vec<f64>> = shaped.iter().map(|row| row.iter().map(|v| (v * gain).min(1.0)).collect()).collect();
        set(&mut with_noise, &levels);
        let apart = heard_of(&play(&with_noise)?, whole, noise, rate);
        if std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some() {
            eprintln!("noise at {db:+} dB: {apart:.2} dB against {before:.2}");
        }
        if apart < best.0 {
            best = (apart, Some(levels));
        }
    }
    let (_, Some(kept)) = best else {
        return Ok(None);
    };
    let sine_power: f64 = alone.iter().map(|v| v * v).sum();
    set(model, &kept);
    let noise_power = {
        let y = play(model)?;
        y.iter().zip(&alone).map(|(a, b)| (a - b) * (a - b)).sum::<f64>()
    };
    Ok(Some(10.0 * (sine_power.max(1e-30) / noise_power.max(1e-30)).log10()))
}

/// How long the attack layer lasts at most, and how many frames it has: one a millisecond.
const ATTACK_SECONDS: f64 = 0.08;
const ATTACK_FRAMES: usize = 81;

/// The attack beside the partials and the noise: what the recording has in each band of the
/// noise's beyond what the patch plays, over its first [`ATTACK_SECONDS`], measured on windows
/// of about 6 ms a millisecond apart, played by sines at the noise's places in a table of their
/// own, a frame a millisecond; set against the attack alone twice, then tried at a few levels
/// about the measured one, with the sines' phases all one way, which makes a click at the start
/// of a note, and at random, which makes a burst; the nearest kept, as heard, and none where none
/// is nearer. What it brought, in dB, where kept.
fn add_attack(model: &mut Model, rate: f64, seconds: f64, noise: &[f64], whole: &[f64]) -> Result<Option<f64>, String> {
    if std::env::var_os("CALMSYNTH_IMITATE_NOATTACK").is_some() {
        return Ok(None);
    }
    let span = ATTACK_SECONDS.min(0.5 * seconds);
    if span < 0.02 {
        return Ok(None);
    }
    let frames = ATTACK_FRAMES;
    let places = noise_places(rate);
    let bands = places.len();
    let play = |model: &Model| -> Result<Vec<f64>, String> {
        played(&model.document(Heard::All)?, model.key, model.hold, rate, seconds)
    };
    let before_y = play(model)?;
    let before = heard_of(&before_y, whole, noise, rate);
    const WINDOW: f64 = 0.006;
    let wanted = band_powers_over(whole, rate, &places, span, frames, WINDOW);
    let made = band_powers_over(&before_y, rate, &places, span, frames, WINDOW);
    let leftover: Vec<Vec<f64>> = wanted
        .iter()
        .zip(&made)
        .map(|(t, p)| t.iter().zip(p).map(|(t, p)| if *p < 0.5 * t { t - p } else { 0.0 }).collect())
        .collect();
    let total_left: f64 = leftover.iter().flatten().sum();
    let total: f64 = wanted.iter().flatten().sum();
    if total <= 0.0 || total_left < 0.02 * total {
        return Ok(None);
    }
    let aligned: Vec<Vec<f64>> = (0..bands).map(|_| vec![0.25; frames]).collect();
    let spread: Vec<Vec<f64>> = (0..bands).map(|i| vec![noise_phase(i + 7919); frames]).collect();
    let set = |model: &mut Model, levels: &[Vec<f64>], phases: &[Vec<f64>]| {
        if let Some(s) = &mut model.synth {
            // Silent at its last frame, where the table holds once it is through.
            let mut levels = levels.to_vec();
            for row in &mut levels {
                let n = row.len();
                for (j, v) in row.iter_mut().enumerate() {
                    let left = (n - 1 - j) as f64;
                    *v *= (left / 8.0).min(1.0);
                }
            }
            s.attack_table = Some(Arc::new(table_of(&levels, phases)));
            s.attack_hertz = places.clone();
            s.attack_seconds = span;
        }
    };
    // What a band plays for a guide of one, the rest silent.
    const GUIDE: f64 = 0.1;
    let mut alone = model.clone();
    alone.burst = None;
    if let Some(s) = &mut alone.synth {
        let silent = s.table.as_ref().map_or(0, |t| t.frames().max(1));
        let count = s.partials.len().max(1);
        s.table = Some(Arc::new(table_of(&vec![vec![0.0; silent]; count], &vec![vec![0.0; silent]; count])));
        s.noise_table = None;
    }
    let play_alone = |model: &Model| -> Result<Vec<f64>, String> {
        played(&model.document(Heard::Modes)?, model.key, model.hold, rate, seconds)
    };
    let mut guide = alone.clone();
    set(&mut guide, &vec![vec![GUIDE; frames]; bands], &spread);
    let heard = band_powers_over(&play_alone(&guide)?, rate, &places, span, frames, WINDOW);
    let per_unit: Vec<f64> = heard
        .iter()
        .map(|row| {
            let mut v: Vec<f64> = row[frames / 8..frames / 2].to_vec();
            v.sort_by(f64::total_cmp);
            v.get(v.len() / 2).copied().unwrap_or(0.0) / (GUIDE * GUIDE)
        })
        .collect();
    let typical = {
        let mut v = per_unit.clone();
        v.sort_by(f64::total_cmp);
        v[v.len() / 2].max(1e-30)
    };
    let per_unit: Vec<f64> = per_unit.into_iter().map(|u| u.max(0.1 * typical)).collect();
    let mut best = (before, None::<(Vec<Vec<f64>>, &Vec<Vec<f64>>)>);
    for phases in [&aligned, &spread] {
        let mut shaped: Vec<Vec<f64>> =
            leftover.iter().zip(&per_unit).map(|(row, unit)| row.iter().map(|e| (e / unit).sqrt().min(1.0)).collect()).collect();
        for _ in 0..2 {
            let mut trial = alone.clone();
            set(&mut trial, &shaped, phases);
            let made = band_powers_over(&play_alone(&trial)?, rate, &places, span, frames, WINDOW);
            for i in 0..bands {
                for j in 0..frames {
                    if leftover[i][j] > 0.0 {
                        let m = made[i][j].max(1e-3 * leftover[i][j]).max(1e-30);
                        shaped[i][j] = (shaped[i][j] * (leftover[i][j] / m).sqrt().clamp(0.5, 2.0)).min(1.0);
                    }
                }
            }
        }
        for db in [-24.0, -18.0, -12.0, -6.0, -3.0, 0.0] {
            let gain = 10f64.powf(db / 20.0);
            let levels: Vec<Vec<f64>> = shaped.iter().map(|row| row.iter().map(|v| (v * gain).min(1.0)).collect()).collect();
            let mut trial = model.clone();
            set(&mut trial, &levels, phases);
            let apart = heard_of(&play(&trial)?, whole, noise, rate);
            if std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some() {
                eprintln!("attack {} at {db:+} dB: {apart:.2} dB against {before:.2}", if std::ptr::eq(phases, &aligned) { "aligned" } else { "spread" });
            }
            if apart < best.0 {
                best = (apart, Some((levels, phases)));
            }
        }
    }
    let (apart, Some((levels, phases))) = best else {
        return Ok(None);
    };
    set(model, &levels, phases);
    Ok(Some(before - apart))
}

/// How many times the table is played and set against the recording.
const CORRECTIONS: usize = 4;

/// The recording rebuilt from its partials: each measured, then set against the patch, then a
/// noise for what they leave out and the room swept in.
#[allow(clippy::too_many_arguments)]
fn additive(
    model: &mut Model,
    kind: Kind,
    modes: &[Mode],
    x: &[f64],
    noise: &[f64],
    rate: f64,
    seed: u64,
    phased: bool,
    track: Option<&track::Track>,
    weighed: bool,
    report: &mut Vec<String>,
    progress: &mut dyn FnMut(&str),
) -> Result<(f64, f64), String> {
    let held = kind != Kind::Struck;
    let seconds = x.len() as f64 / rate;
    let cut = cut_at(x, rate);
    let let_go = match cut {
        _ if model.once => 0.0,
        0.0 => hold_of(x, rate),
        cut => cut,
    };
    // A key let go within a few tens of milliseconds is a sound that dies that fast by itself,
    // a woodblock's: the table plays it through.
    let let_go = if let_go < 0.08 { 0.0 } else { let_go };
    model.hold = if let_go > 0.0 { let_go } else { seconds };
    if let_go > 0.0 && let_go < seconds - 0.05 {
        report.push(format!("It is let go after {let_go:.2} seconds, and the patch is played as long."));
    }
    // Measured over at most eight seconds, which is all a fit hears of most sounds.
    let measured_seconds = seconds;
    let xs = &x[..((measured_seconds * rate) as usize).min(x.len())];
    let hold = model.hold.min(measured_seconds);
    let mut formants = 0.0;
    // Following a pitch that moves: its cycles at every sample, and how voiced it is every hop.
    let mut following: Option<(Vec<f64>, Vec<f64>)> = None;
    let (hertz, widths): (Vec<f64>, Vec<usize>) = if let Some(track) = track {
        // Every harmonic of the pitch as it moves, up to 16 kHz or near half the rate at the
        // pitch it plays at; each heard over three of its lowest periods.
        let root = model.lowest;
        let count = ((16_000.0f64.min(0.45 * rate) / root).floor() as usize).clamp(1, MOST_TRACKED);
        let width = (rate / track.quantile(0.1).max(40.0)).round() as usize;
        let cycles = track::cycles_of(&track.per_sample(rate, xs.len()), rate);
        let hops = xs.len().div_ceil(((HOP_SECONDS * rate) as usize).max(1));
        // Weighed by how voiced it is, or not: a rough voice, a growl or a creak, is voiced
        // through moments its pitch is too irregular to be sure of.
        let floor = if weighed { 0.0 } else { 1.0 };
        let voicing = (0..hops).map(|j| track.voiced_at(j as f64 * HOP_SECONDS).max(floor)).collect();
        following = Some((cycles, voicing));
        formants = 1.0;
        ((1..=count).map(|k| k as f64 * root).collect(), vec![width; count])
    } else {
        let loudest = modes.iter().map(|m| m.amplitude).fold(0.0, f64::max);
        // Nothing under 30 Hz: rumble beneath hearing at the key it was recorded at is heard once
        // the patch is played higher.
        let mut chosen: Vec<&Mode> = modes.iter().filter(|m| m.amplitude > 1e-3 * loudest && m.hertz >= 30.0).collect();
        chosen.sort_by(|a, b| b.heard().total_cmp(&a.heard()));
        chosen.truncate(MOST_PARTIALS);
        chosen.sort_by(|a, b| a.hertz.total_cmp(&b.hertz));
        // A harmonic sound's harmonics first, one to each, then what falls between them, each run
        // rising: the formants are read along each run by itself (wavetable (additive)), so a body's
        // quiet mode between two harmonics is not given the level of the harmonic it sits beside.
        if let Some((harmonics, between)) =
            harmonics_apart(&chosen, model.lowest, model.stretch)
        {
            chosen = harmonics;
            chosen.extend(between);
            // A held instrument's brightness follows its pitch a little, as a clarinet's and a
            // flute's do across their range: kept wholly where it was, an octave up came out 4 to
            // 6 dB darker than the real note above the fourth harmonic, and an octave down 2 to 3
            // brighter; three quarters of the way halves that (work/imitate timbre.py).
            formants = if held { 0.75 } else { 1.0 };
        }
        if chosen.is_empty() {
            return Err("no partials could be found in it".into());
        }
        let hertz: Vec<f64> = chosen.iter().map(|m| m.hertz).collect();
        let widths: Vec<usize> = chosen.iter().map(|m| m.width).collect();
        (hertz, widths)
    };
    progress(&format!("Measuring {} partials.", hertz.len()));
    let clock = std::time::Instant::now();
    let both: Vec<(Option<Shown>, (Vec<f64>, Vec<f64>), f64, f64)> = crate::fit::in_parallel(hertz.len(), |k| {
        let t = std::time::Instant::now();
        let (envelope, phase) = match &following {
            Some((cycles, voicing)) => {
                let (mut envelope, phase) = track::harmonic(xs, cycles, k + 1, widths[k], rate);
                for (v, w) in envelope.iter_mut().zip(voicing) {
                    *v *= w;
                }
                (envelope, phase)
            }
            None => envelope_and_phase(xs, rate, hertz[k], widths[k]),
        };
        let enveloped = t.elapsed().as_secs_f64();
        let t = std::time::Instant::now();
        let fitted = shown(&envelope, widths[k], rate, hold, held, true);
        (fitted, (envelope, phase), enveloped, t.elapsed().as_secs_f64())
    });
    if std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some() {
        eprintln!(
            "measuring: {:.2} s wall, envelopes {:.2} s, shown {:.2} s (thread time)",
            clock.elapsed().as_secs_f64(),
            both.iter().map(|b| b.2).sum::<f64>(),
            both.iter().map(|b| b.3).sum::<f64>()
        );
    }
    let target: Vec<Option<Shown>> = both.iter().map(|b| b.0).collect();
    let (envelopes, phase_tracks): (Vec<Vec<f64>>, Vec<Vec<f64>>) = both.into_iter().map(|b| b.1).unzip();
    // The table: each partial's level every few milliseconds while the key is held, as many
    // frames as a table holds at most.
    let frames = ((hold / FRAME_SECONDS).round() as usize + 1).clamp(2, calmsynth_dsp::files::MOST_FRAMES);
    let mut levels: Vec<Vec<f64>> = envelopes.iter().map(|e| framed(e, hold, frames)).collect();
    // Each partial's phase through time: its own tuning, drift, and vibrato, as it was.
    let phases: Vec<Vec<f64>> = if !phased {
        Vec::new()
    } else {
        envelopes.iter().zip(&phase_tracks).map(|(e, p)| framed_phase(e, p, hold, frames)).collect()
    };
    let partials: Vec<Partial> = (0..hertz.len())
        .map(|k| {
            let t = target[k].unwrap_or(Shown { peak: 1e-4, peak_at: 0.0, sustain: 0.0, decay: 0.5, release: 0.3 });
            Partial {
                ratio: hertz[k] / model.lowest,
                level: t.peak,
                attack: t.peak_at.max(0.001),
                decay: t.decay,
                sustain: t.sustain,
                // Let go before it was in the recording, a partial dies as it did after the key,
                // or where the key was held to the end, as it was dying then.
                release: if hold < seconds - 0.05 { t.release } else { t.decay },
            }
        })
        .collect();
    let clock = std::time::Instant::now();
    let debug = std::env::var_os("CALMSYNTH_IMITATE_DEBUG").is_some();
    let (vibrato_hertz, vibrato_cents) =
        if held && phases.is_empty() { vibrato(x, rate, model.lowest, model.hold) } else { (5.0, 0.0) };
    if debug {
        eprintln!("vibrato: {:.2} s", clock.elapsed().as_secs_f64());
    }
    if vibrato_cents > 1.0 {
        report.push(format!("Its vibrato is {vibrato_cents:.0} cents at {vibrato_hertz:.1} Hz."));
    }
    let strongest = (0..partials.len()).max_by(|&a, &b| partials[a].level.total_cmp(&partials[b].level)).unwrap_or(0);
    let mut p = vec![0.0; at::COUNT];
    p[at::ATTACK] = partials[strongest].attack;
    p[at::DECAY] = partials[strongest].decay;
    p[at::SUSTAIN] = if held { 1.0 } else { 0.0 };
    p[at::RELEASE] = partials[strongest].release;
    p[at::NOISE_DB] = -60.0;
    p[at::CUTOFF] = 2000.0 / 440.0;
    p[at::Q] = 0.7;
    p[at::ROOM_DECAY] = 1.0;
    p[at::ROOM_MIX] = 0.0;
    model.tone = Vec::new();
    (p[at::LET_GO], p[at::LET_GO_RATIO]) = release_law(&partials, model.lowest);
    // Where it follows a pitch that moves, the pitch at every frame, in octaves from the root.
    let bends: Vec<f64> = match track {
        Some(track) => {
            let spacing = hold / (frames - 1) as f64;
            (0..frames).map(|j| (track.hertz_at(j as f64 * spacing) / model.lowest).log2()).collect()
        }
        None => Vec::new(),
    };
    let table = Arc::new(table_bent(&levels, &phases, &bends));
    // A struck or plucked harmonic sound's register, from the real instruments most like it.
    // Tried on real notes a few semitones to an octave away (work/imitate ptest.py), bells came
    // 2.4 dB nearer at 9 to 11 semitones, but a clarinet 1 dB and a flute 0.3 dB further: held
    // winds keep their body three quarters instead, as NSynth's reeds, brass, and voices did best.
    let register = if formants > 0.0 && !held && model.tune.register {
        let ratios: Vec<f64> = hertz.iter().map(|h| h / model.lowest).collect();
        let (own, decay) = register::measured(&ratios, &levels, hold);
        register::register(&own, decay, 69.0 + 12.0 * (model.lowest / 440.0).log2()).unwrap_or_default()
    } else {
        Vec::new()
    };
    let formants = if register.is_empty() { formants } else { 0.0 };
    model.synth = Some(Synth {
        engine: Engine::Additive,
        shape: "saw",
        p,
        vibrato_hertz,
        vibrato_cents,
        partials,
        table: Some(table),
        scan: hold,
        formants: if model.tune.fixed_formants { formants } else { 0.0 },
        noise_table: None,
        noise_hertz: Vec::new(),
        bends,
        time_tracking: time_tracking(&model.tune),
        // Measured on real notes a few semitones to an octave away (work/imitate timbre.py,
        // judgedir.py): a struck bar's or bell's higher modes die sooner against its lowest the
        // higher it is played, as their own damping has it. Half of it came nearest the real
        // notes above, heard moment by moment, on marimbas and a xylophone, a bell 0.1 dB
        // further; the whole of it brought the timbre nearer still but the sound as heard less.
        timbre_tracking: if held { 0.0 } else { 0.5 },
        attack_table: None,
        attack_hertz: Vec::new(),
        attack_seconds: 0.0,
        register,
        register_frames: 0,
        looped: None,
        tail: 0.0,
    });
    report.push(format!(
        "It is rebuilt from {} partials, from {:.1} Hz to {:.0} Hz, each following its own level{} through time, read every {:.0} milliseconds.",
        hertz.len(),
        hertz.iter().copied().fold(f64::INFINITY, f64::min),
        hertz.iter().copied().fold(0.0, f64::max),
        if phased { " and pitch" } else { "" },
        1000.0 * hold / (frames - 1) as f64
    ));
    let clock = std::time::Instant::now();
    level_whole(model, x, rate)?;
    if debug {
        eprintln!("level: {:.2} s", clock.elapsed().as_secs_f64());
    }
    let began = heard_apart(model, x, noise, rate)?;
    if debug {
        eprintln!("began: {:.2} s", clock.elapsed().as_secs_f64());
    }
    progress("Measuring the patch against it.");
    let clock = std::time::Instant::now();
    let measure = |y: &[f64], k: usize| match &following {
        Some((cycles, voicing)) => {
            let mut envelope = track::harmonic(y, cycles, k + 1, widths[k], rate).0;
            for (v, w) in envelope.iter_mut().zip(voicing) {
                *v *= w;
            }
            envelope
        }
        None => envelope_at(y, rate, hertz[k], widths[k]),
    };
    correct_frames(model, &mut levels, &phases, &envelopes, rate, hertz.len(), &measure, hold, measured_seconds, noise, x)?;
    if debug {
        eprintln!("correcting: {:.2} s", clock.elapsed().as_secs_f64());
    }
    // Held past its end, as a player may hold a key longer than the recording: a held sound loops
    // through where it is steadiest, and one that falls away falls on as it was falling; either
    // way its partials no longer hold the last frame, stuck.
    let looping = model.tune.loop_past_end && !model.once;
    let model_unpitched = model.stretch.is_none();
    if let Some(s) = model.synth.as_mut().filter(|_| looping) {
        // A sound of no pitch that dies by itself, a blaster's, an explosion's, has nothing steady to
        // loop: held, it came round again louder than it had fallen to. An engine's hum, cut off
        // at its end, has.
        let dies = cut == 0.0 && model_unpitched && track.is_none();
        if held && !dies {
            s.looped = loop_points(&levels, hold);
        } else {
            s.tail = tail_decay(&levels, hold);
        }
        if debug {
            eprintln!("past its end: loop {:?}, tail {:.2} s", s.looped, s.tail);
        }
    }
    let clock = std::time::Instant::now();
    // What the partials leave out, as noise that follows it band by band through time.
    let phases = phases;
    let added = add_noise(model, levels.first().map_or(2, Vec::len), rate, hold, measured_seconds, noise, x)?;
    if debug {
        eprintln!("noise: {:.2} s", clock.elapsed().as_secs_f64());
    }
    if let Some(found) = added {
        report.push(format!(
            "Beside them, {NOISE_PARTIALS} partials of noise follow what they leave out, band by band through time, {:.0} dB under them.",
            found
        ));
    }
    // Another seed: another version, each partial's level and release moved a little.
    if seed != 1 {
        let mut rolls = Rolls::new(seed);
        for (k, row) in levels.iter_mut().enumerate() {
            let spread = if k == 0 { 0.1 } else { 0.35 };
            let gain = 10f64.powf(spread * 0.3 * (2.0 * rolls.next() - 1.0));
            // A tilt through time: louder at the start and quieter at the end, or the other way.
            let lean = spread * 0.5 * (2.0 * rolls.next() - 1.0);
            let n = row.len().max(2) as f64;
            for (j, v) in row.iter_mut().enumerate() {
                *v *= gain * 10f64.powf(lean * (j as f64 / (n - 1.0) - 0.5));
            }
        }
        if let Some(s) = &mut model.synth {
            s.p[at::LET_GO] = (s.p[at::LET_GO] * (1.0 + 0.3 * (2.0 * rolls.next() - 1.0))).clamp(0.01, 60.0);
            s.table = Some(Arc::new(table_bent(&levels, &phases, &s.bends)));
        }
    }
    progress("Listening for what the partials leave out.");
    model.burst = find_burst(model, x, rate)?;
    if let Some(b) = model.burst {
        report.push(format!(
            "Its start has a noise the partials don't make, centred on {:.0} Hz, lasting about {:.0} milliseconds: a burst of filtered noise.",
            b.hertz,
            1000.0 * b.decay
        ));
    }
    if debug {
        eprintln!("after the burst: {:.2} dB", heard_apart(model, x, noise, rate)?);
    }
    level_whole(model, x, rate)?;
    if debug {
        eprintln!("after the level: {:.2} dB", heard_apart(model, x, noise, rate)?);
    }
    progress("Listening to its attack.");
    // The attack measured with the burst and without it, the nearer kept: the attack's sines say
    // band by band what the burst's one filter can only sketch.
    let mut unburst = model.clone();
    let attacked = if unburst.burst.is_some() {
        unburst.burst = None;
        let gained = add_attack(&mut unburst, rate, measured_seconds, noise, x)?;
        let mut burst = model.clone();
        let with = add_attack(&mut burst, rate, measured_seconds, noise, x)?;
        let (a, b) = (heard_apart(&unburst, x, noise, rate)?, heard_apart(&burst, x, noise, rate)?);
        if debug {
            eprintln!("attack without the burst {a:.2} dB, with it {b:.2} dB");
        }
        if a < b {
            *model = unburst;
            report.retain(|l| !l.starts_with("Its start has a noise the partials don't make"));
            gained
        } else {
            *model = burst;
            with
        }
    } else {
        add_attack(model, rate, measured_seconds, noise, x)?
    };
    if let Some(gained) = attacked {
        report.push(format!(
            "Its first {:.0} milliseconds have a click or scrape the partials smear: sines at fixed pitches play it, a frame every millisecond, {gained:.1} dB nearer.",
            1000.0 * ATTACK_SECONDS.min(0.5 * measured_seconds)
        ));
    }
    // What the partials leave out while they sound, measured: its band.
    if let Some((centre, q)) = leftover_band(model, x, rate)? {
        if let Some(s) = &mut model.synth {
            s.p[at::CUTOFF] = centre / 440.0;
            s.p[at::Q] = q;
        }
    }
    let mut controls = vec![
        synth_control(at::NOISE_DB, -60.0, 0.0, false),
        synth_control(at::CUTOFF, 0.25, 40.0, true),
        synth_control(at::Q, 0.3, 8.0, true),
        synth_control(at::ROOM_DECAY, 0.2, 8.0, true),
        synth_control(at::ROOM_MIX, 0.0, 0.6, false),
    ];
    // Let go before the recording ends: how it dies after is heard, so it is swept too, over
    // the whole of it.
    let let_go_heard = model.hold < seconds - 0.05;
    if let_go_heard {
        controls.push(synth_control(at::LET_GO, 0.01, 30.0, true));
        controls.push(synth_control(at::LET_GO_RATIO, 0.3, 1.5, true));
        // When the key is let go, near where it was found: the table plays on at its own pace,
        // so this moves only where the dying begins.
        controls.push(Control {
            get: |m, _| m.hold,
            set: |m, _, v| m.hold = v,
            index: 0,
            low: (model.hold - 0.25).max(0.5 * model.hold),
            high: (model.hold + 0.1).min(seconds),
            ratio: false,
        });
    }
    progress(&format!("Sweeping {} controls one by one.", controls.len()));
    // Over no more than the recording: past its end the sweep would match silence.
    let window = if let_go_heard { (model.hold + 1.0).max(2.0) } else { 2.0 }.min(seconds);
    let (unswept, before) = (model.clone(), heard_apart(model, x, noise, rate)?);
    sweep_controls_for(model, &controls, x, noise, rate, window, 2)?;
    if heard_apart(model, x, noise, rate)? > before {
        *model = unswept;
    }
    if let Some(s) = &model.synth {
        if s.p[at::NOISE_DB] > -59.0 {
            report.push(format!(
                "A noise around {:.0} Hz, {:.0} dB, sounds with the partials, for what they leave out.",
                s.p[at::CUTOFF] * 440.0,
                s.p[at::NOISE_DB]
            ));
        }
    }
    let ended = heard_apart(model, x, noise, rate)?;
    Ok((began, ended))
}

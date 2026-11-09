//! Measuring a sound, in words a player can read as well as Claude: how loud, how its loudness
//! moves, its pitch, its harmonics, where its energy lies, how bright it is over time, and how
//! wide.

use std::path::Path;

use calmsynth_dsp::fft::{Complex, ComplexFft, Direction};
use clap::Args;
use serde::Serialize;

use crate::play::Rendered;
use crate::said::Said;
use crate::show;

/// How a sound is measured, and how it is told.
#[derive(Args, Clone, Debug)]
pub struct Options {
    /// Prints the measurements as JSON.
    #[arg(long)]
    pub json: bool,
    /// Prints what is said as a tree of JSON, each node its text and the nodes under it: what
    /// the controller shows as a tree and saves as a report.
    #[arg(long, conflicts_with = "json")]
    pub tree: bool,
    /// How many harmonics to measure.
    #[arg(long, default_value_t = 16)]
    pub harmonics: usize,
    /// Writes a spectrogram of the sound to this PNG file, low frequencies at the bottom, time
    /// from left to right. Compare writes four, named after it: the pair, the target on the
    /// left and the patch on the right on one scale; the patch's; the target's; and where they
    /// differ.
    #[arg(long)]
    pub png: Option<std::path::PathBuf>,
    /// Draws the spectrogram on a linear frequency axis, from 0 to half the rate, where
    /// otherwise it is logarithmic from 20 Hz.
    #[arg(long, requires = "png")]
    pub linear: bool,
    /// Whether the spectrogram is sharp in time or in frequency, where it cannot be both:
    /// time for onsets, kicks, and sweeps; frequency to part a low note's harmonics; balanced,
    /// bins about two semitones wide, between.
    #[arg(long, value_enum, default_value_t)]
    pub resolution: crate::picture::Resolution,
}

impl Options {
    /// How a picture is drawn.
    pub fn view(&self) -> crate::picture::View {
        crate::picture::view(self.linear, self.resolution)
    }
}

/// Two channels at a rate.
#[derive(Clone)]
pub struct Sound {
    pub rate: u32,
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

impl Sound {
    /// The two channels' mean.
    pub fn mid(&self) -> Vec<f32> {
        self.left.iter().zip(&self.right).map(|(l, r)| 0.5 * (l + r)).collect()
    }

    pub fn seconds(&self) -> f64 {
        self.left.len() as f64 / f64::from(self.rate)
    }

    /// Reads a WAV file: whole numbers of 8 to 32 bits or 32-bit floats, one channel heard alike
    /// on both, more than two read as the first two.
    pub fn read(path: &Path) -> Result<Self, String> {
        let reader =
            hound::WavReader::open(path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
        let spec = reader.spec();
        let samples: Vec<f32> = match spec.sample_format {
            hound::SampleFormat::Float => {
                reader.into_samples::<f32>().collect::<Result<_, _>>().map_err(|error| error.to_string())?
            }
            hound::SampleFormat::Int => {
                let scale = 1.0 / (1u64 << (spec.bits_per_sample - 1)) as f32;
                reader
                    .into_samples::<i32>()
                    .map(|s| s.map(|s| s as f32 * scale))
                    .collect::<Result<_, _>>()
                    .map_err(|error| error.to_string())?
            }
        };
        let channels = usize::from(spec.channels.max(1));
        let left: Vec<f32> = samples.iter().step_by(channels).copied().collect();
        let right =
            if channels == 1 { left.clone() } else { samples.iter().skip(1).step_by(channels).copied().collect() };
        Ok(Self { rate: spec.sample_rate, left, right })
    }
}

fn db(power_or_amplitude: f64, power: bool) -> f64 {
    let x = power_or_amplitude.max(1e-30);
    if power { 10.0 * x.log10() } else { 20.0 * x.log10() }
}

/// Everything measured of one sound.
#[derive(Serialize, Debug, Clone)]
pub struct Report {
    pub seconds: f64,
    pub rate: u32,
    pub level: Level,
    pub loudness: crate::loudness::Loudness,
    pub envelope: Option<Envelope>,
    pub pitch: Option<Pitch>,
    /// Each harmonic's level in dB from the first's, from the second on, at the sound's
    /// loudest.
    pub harmonics: Vec<f64>,
    /// The analyser's floor at each harmonic: what a pure sine at the pitch, as long, measures
    /// there, the window's own leakage. A harmonic within 3 dB of it ([`under_floor`]) cannot be
    /// told from the analysis.
    pub harmonic_floor: Vec<f64>,
    pub spectrum: Spectrum,
    /// The spectral centroid in hertz at the envelope's checkpoints.
    pub brightness: Vec<(f64, f64)>,
    pub stereo: Stereo,
}

#[derive(Serialize, Debug, Clone)]
pub struct Level {
    pub peak_left_db: f64,
    pub peak_right_db: f64,
    pub rms_db: f64,
    pub not_finite: usize,
}

#[derive(Serialize, Debug, Clone)]
pub struct Envelope {
    /// Seconds from the start of the file to where the sound begins.
    pub onset: f64,
    /// Seconds from the onset to the loudest moment, and how loud, in dB RMS over 10 ms.
    pub peak_after: f64,
    pub peak_db: f64,
    /// Seconds from the onset to where it is first within 3 dB of its loudest, which is where
    /// its pitch and harmonics are measured from: a held note is as loud as its loudest from
    /// the start, and its loudest moment may be anywhere, its last among them.
    #[serde(skip)]
    pub loud_after: f64,
    /// Seconds from the onset until it has fallen for good to 60 dB below its peak.
    pub length: f64,
    /// Seconds after the onset, and the level then in dB from the peak.
    pub checkpoints: Vec<(f64, f64)>,
    /// How fast the last of the sound falls, in dB a second, from where it last passes 20 dB
    /// down to where it last passes 50; none where it never falls so far.
    pub final_fall: Option<f64>,
}

#[derive(Serialize, Debug, Clone)]
pub struct Pitch {
    pub hertz: f64,
    pub note: String,
    /// How far it strays, as the spread of its frames in cents.
    pub spread_cents: f64,
    /// From 0 to 1, how much of the sound repeats at the pitch: 1 for a steady tone.
    pub periodicity: f64,
}

#[derive(Serialize, Debug, Clone)]
pub struct Spectrum {
    pub centroid: f64,
    /// Below this frequency lies 85 percent of the energy.
    pub rolloff: f64,
    /// From 0, a pure tone, to 1, white noise.
    pub flatness: f64,
    /// Third-octave bands: each centre, and its level in dB from the loudest band.
    pub bands: Vec<(f64, f64)>,
}

#[derive(Serialize, Debug, Clone)]
pub struct Stereo {
    /// From -1 to 1; 1 is the same on both sides.
    pub correlation: f64,
    /// How far below the middle the sides are, in dB; none where the sound is mono.
    pub side_below_mid_db: Option<f64>,
}

/// Where a sound begins, in samples: the first sample more than 60 dB below its loudest, on
/// either side.
pub fn onset(sound: &Sound) -> usize {
    let peak = sound.left.iter().chain(&sound.right).filter(|s| s.is_finite()).fold(0.0f32, |m, s| m.max(s.abs()));
    let threshold = peak * 1e-3;
    sound.left.iter().zip(&sound.right).position(|(l, r)| l.abs() > threshold || r.abs() > threshold).unwrap_or(0)
}

/// Loudness in 10 ms frames, every 5 ms, in power, from the mid: frame k covers from 5k ms.
fn frames(mid: &[f32], rate: u32) -> (Vec<f64>, f64) {
    let hop = (rate as usize / 200).max(1);
    let length = 2 * hop;
    let mut powers = Vec::new();
    let mut at = 0;
    while at < mid.len() {
        let frame = &mid[at..(at + length).min(mid.len())];
        powers.push(frame.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / length as f64);
        at += hop;
    }
    (powers, hop as f64 / f64::from(rate))
}

const CHECKPOINTS: [f64; 17] =
    [0.01, 0.02, 0.05, 0.1, 0.2, 0.3, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 5.0, 7.5, 10.0, 15.0, 20.0];

fn envelope(sound: &Sound, mid: &[f32]) -> Option<Envelope> {
    let (powers, hop) = frames(mid, sound.rate);
    let onset_sample = onset(sound);
    let onset = onset_sample as f64 / f64::from(sound.rate);
    let first = (onset / hop).floor() as usize;
    let (peak_at, &peak) = powers.iter().enumerate().skip(first).max_by(|a, b| a.1.total_cmp(b.1))?;
    if peak <= 0.0 {
        return None;
    }
    let peak_db = db(peak, true);
    // The last frame within 60 dB of the peak.
    let last = powers.iter().rposition(|&p| db(p, true) > peak_db - 60.0).unwrap_or(peak_at);
    let loud_at =
        powers[first..peak_at].iter().position(|&p| db(p, true) > peak_db - 3.0).map_or(peak_at, |frame| first + frame);
    let at = |frame: usize| frame as f64 * hop;
    let checkpoints = CHECKPOINTS
        .iter()
        .map(|&t| (t, first + (t / hop).round() as usize))
        .filter(|&(_, frame)| frame <= last)
        .map(|(t, frame)| (t, db(powers[frame], true) - peak_db))
        .collect();
    // The fall of the last of it: from where it last passes 20 dB down to where it last
    // passes 50 dB down, which is a release or a decay's tail and not what came before.
    let last_above = |below: f64| powers.iter().rposition(|&p| db(p, true) > peak_db - below).filter(|&f| f > peak_at);
    let final_fall = match (last_above(20.0), last_above(50.0)) {
        (Some(a), Some(b)) if b > a => Some(30.0 / (at(b) - at(a))),
        _ => None,
    };
    Some(Envelope {
        onset,
        peak_after: at(peak_at) - at(first),
        peak_db,
        loud_after: at(loud_at) - at(first),
        length: at(last) - at(first),
        checkpoints,
        final_fall,
    })
}

/// A forward transform of a power-of-two length, of real samples.
pub(crate) struct Transform {
    fft: ComplexFft,
    buffer: Vec<Complex>,
}

impl Transform {
    pub(crate) fn new(bits: u32) -> Self {
        Self { fft: ComplexFft::new(bits, Direction::Forward), buffer: vec![Complex::ZERO; 1 << bits] }
    }

    fn len(&self) -> usize {
        self.buffer.len()
    }

    /// The power in each bin from nothing to half the rate, of `samples` times `window`,
    /// padded with nothing.
    fn power(&mut self, samples: &[f32], window: &[f32]) -> Vec<f64> {
        for (n, slot) in self.buffer.iter_mut().enumerate() {
            let x = samples.get(n).copied().unwrap_or(0.0) * window.get(n).copied().unwrap_or(0.0);
            *slot = Complex::new(x, 0.0);
        }
        self.fft.run(&mut self.buffer);
        self.buffer[..=self.len() / 2]
            .iter()
            .map(|c| f64::from(c.re) * f64::from(c.re) + f64::from(c.im) * f64::from(c.im))
            .collect()
    }
}

fn hann(length: usize) -> Vec<f32> {
    (0..length)
        .map(|n| {
            let x = std::f64::consts::PI * n as f64 / length as f64;
            (x.sin() * x.sin()) as f32
        })
        .collect()
}

pub(crate) fn bits_for(length: usize) -> u32 {
    length.next_power_of_two().trailing_zeros()
}

/// The mean power spectrum of a stretch, by Welch's method: Hann windows of 2^bits, half
/// overlapping, the last ending where the stretch does. No window is cut short: one filled out
/// with nothing past the stretch's end is a step where the window is still open, which leaks as
/// a step does, falling only 6 dB an octave (a sine's harmonics read -92 dB with the step at a
/// hundredth of the window, -155 without it). A stretch shorter than a window has a window of its
/// own length, filled out with nothing after it closes.
fn welch(samples: &[f32], bits: u32) -> Vec<f64> {
    let mut transform = Transform::new(bits);
    let length = transform.len();
    let window = hann(length.min(samples.len()).max(1));
    let mut sum = vec![0.0; length / 2 + 1];
    let last = samples.len().saturating_sub(length);
    let mut starts: Vec<usize> = (0..=last).step_by((length / 2).max(1)).collect();
    if starts.last() != Some(&last) {
        starts.push(last);
    }
    for &at in &starts {
        let power = transform.power(&samples[at..(at + length).min(samples.len())], &window);
        for (s, p) in sum.iter_mut().zip(power) {
            *s += p;
        }
    }
    sum.iter().map(|s| s / starts.len() as f64).collect()
}

fn centroid(power: &[f64], bin_hz: f64) -> f64 {
    let total: f64 = power.iter().sum();
    if total <= 0.0 {
        return 0.0;
    }
    power.iter().enumerate().map(|(k, p)| k as f64 * bin_hz * p).sum::<f64>() / total
}

fn spectrum(mid: &[f32], rate: u32) -> Spectrum {
    // Fine enough that the lowest third octave, 3 Hz wide, has bins in it.
    let bits = bits_for(16_384.min(mid.len().max(2)));
    let power = welch(mid, bits);
    let bin_hz = f64::from(rate) / (1usize << bits) as f64;
    let total: f64 = power.iter().sum();
    let rolloff = {
        let mut running = 0.0;
        power
            .iter()
            .position(|p| {
                running += p;
                running >= 0.85 * total
            })
            .unwrap_or(0) as f64
            * bin_hz
    };
    // Flatness over what can be heard, 20 Hz to 20 kHz or half the rate.
    let audible: Vec<f64> = power
        .iter()
        .enumerate()
        .filter(|&(k, _)| {
            let f = k as f64 * bin_hz;
            (20.0..=20_000.0).contains(&f)
        })
        .map(|(_, &p)| p.max(1e-30))
        .collect();
    let flatness = if audible.is_empty() {
        0.0
    } else {
        let n = audible.len() as f64;
        let geometric = (audible.iter().map(|p| p.ln()).sum::<f64>() / n).exp();
        let arithmetic = audible.iter().sum::<f64>() / n;
        if arithmetic > 0.0 { geometric / arithmetic } else { 0.0 }
    };
    Spectrum { centroid: centroid(&power, bin_hz), rolloff, flatness, bands: bands(&power, bin_hz, f64::from(rate)) }
}

/// The quietest a band is said to be, in dB from the loudest.
pub const FLOOR: f64 = -120.0;

/// Third-octave bands from 25 Hz, as far as half the rate allows, as dB from the loudest.
pub fn bands(power: &[f64], bin_hz: f64, rate: f64) -> Vec<(f64, f64)> {
    let mut sums = Vec::new();
    let mut n = -16i32;
    loop {
        let centre = 1000.0 * 2f64.powf(f64::from(n) / 3.0);
        let (low, high) = (centre * 2f64.powf(-1.0 / 6.0), centre * 2f64.powf(1.0 / 6.0));
        if high > rate / 2.0 || centre > 20_000.0 {
            break;
        }
        let sum: f64 = power
            .iter()
            .enumerate()
            .filter(|&(k, _)| {
                let f = k as f64 * bin_hz;
                f >= low && f < high
            })
            .map(|(_, p)| p)
            .sum();
        sums.push((nominal(centre), sum));
        n += 1;
    }
    let loudest = sums.iter().map(|b| b.1).fold(0.0, f64::max);
    sums.into_iter().map(|(c, s)| (c, (db(s, true) - db(loudest, true)).max(FLOOR))).collect()
}

/// A band's centre as it is usually named: 25, 31.5, 40, 50, 63, 80, 100 and on by tens.
fn nominal(centre: f64) -> f64 {
    const NAMES: [f64; 10] = [10.0, 12.5, 16.0, 20.0, 25.0, 31.5, 40.0, 50.0, 63.0, 80.0];
    let decade = 10f64.powf(centre.log10().floor());
    let within = centre / decade * 10.0;
    let nearest = NAMES
        .iter()
        .copied()
        .chain([100.0])
        .min_by(|a, b| (a - within).abs().total_cmp(&(b - within).abs()))
        .unwrap_or(within);
    nearest * decade / 10.0
}

/// YIN's pitch of one frame: the period in samples, and how periodic, from 0 to 1.
pub(crate) fn yin(frame: &[f32], longest: usize, shortest: usize, transform: &mut Transform) -> Option<(f64, f64)> {
    // d(tau) = sum over j below w of (x_j - x_{j+tau})^2, with w = the frame less the longest
    // period, from the correlation of the first w samples with the whole frame.
    let w = frame.len() - longest;
    let size = transform.len();
    let spectrum = |samples: &[f32], transform: &mut Transform| {
        for (n, slot) in transform.buffer.iter_mut().enumerate() {
            *slot = Complex::new(samples.get(n).copied().unwrap_or(0.0), 0.0);
        }
        transform.fft.run(&mut transform.buffer);
        transform.buffer.clone()
    };
    let a = spectrum(&frame[..w], transform);
    let b = spectrum(frame, transform);
    // The correlation r(tau) = sum of a_j b_{j+tau}: the inverse of conj(A) B.
    let mut inverse = ComplexFft::new(size.trailing_zeros(), Direction::Inverse);
    let mut product: Vec<Complex> = a.iter().zip(&b).map(|(a, b)| a.conj() * *b).collect();
    inverse.run(&mut product);
    let _ = &mut inverse;
    let r = |tau: usize| f64::from(product[tau].re) / size as f64;
    let squares: Vec<f64> = std::iter::once(0.0)
        .chain(frame.iter().scan(0.0, |sum, &x| {
            *sum += f64::from(x) * f64::from(x);
            Some(*sum)
        }))
        .collect();
    let energy = |from: usize| squares[from + w] - squares[from];
    let mut normalized = vec![1.0; longest + 1];
    let mut running = 0.0;
    for tau in 1..=longest {
        let d = (energy(0) + energy(tau) - 2.0 * r(tau)).max(0.0);
        running += d;
        normalized[tau] = if running > 0.0 { d * tau as f64 / running } else { 1.0 };
    }
    // The first dip below the threshold, followed to its bottom; failing that, the lowest.
    let mut best = None;
    let mut tau = shortest.max(2);
    while tau < longest {
        if normalized[tau] < 0.15 {
            while tau + 1 < longest && normalized[tau + 1] < normalized[tau] {
                tau += 1;
            }
            best = Some(tau);
            break;
        }
        tau += 1;
    }
    let tau = best.or_else(|| (shortest.max(2)..longest).min_by(|&a, &b| normalized[a].total_cmp(&normalized[b])))?;
    // Between samples by a parabola through the dip.
    let (y0, y1, y2) = (normalized[tau - 1], normalized[tau], normalized[tau + 1]);
    let bend = y0 - 2.0 * y1 + y2;
    let shift = if bend > 0.0 { 0.5 * (y0 - y2) / bend } else { 0.0 };
    Some((tau as f64 + shift.clamp(-1.0, 1.0), (1.0 - y1).clamp(0.0, 1.0)))
}

fn note_name(hertz: f64) -> String {
    let semitones = 12.0 * (hertz / 440.0).log2() + 69.0;
    let key = semitones.round();
    let cents = ((semitones - key) * 100.0).round();
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let name = format!("{}{}", NAMES[(key as i64).rem_euclid(12) as usize], (key as i64).div_euclid(12) - 1);
    match cents as i64 {
        0 => name,
        c if c > 0 => format!("{name} plus {c} cents"),
        c => format!("{name} minus {} cents", -c),
    }
}

/// The pitch over the sound from one sample to another, by YIN, frame by frame.
pub(crate) fn pitch(mid: &[f32], rate: u32, from: usize, to: usize) -> Option<Pitch> {
    let longest = (f64::from(rate) / 30.0).ceil() as usize;
    let shortest = (f64::from(rate) / 4000.0).floor() as usize;
    let length = longest * 2;
    let mut transform = Transform::new(bits_for(length + longest));
    let hop = (rate / 100) as usize;
    let mut found = Vec::new();
    let mut at = from;
    while at + length <= to.min(mid.len()) {
        if let Some((period, periodic)) = yin(&mid[at..at + length], longest, shortest, &mut transform) {
            found.push((f64::from(rate) / period, periodic));
        }
        at += hop;
    }
    if found.is_empty() {
        return None;
    }
    let periodicity = found.iter().map(|f| f.1).sum::<f64>() / found.len() as f64;
    let mut cents: Vec<f64> = found.iter().filter(|f| f.1 > 0.8).map(|f| 1200.0 * (f.0 / 440.0).log2()).collect();
    if cents.is_empty() {
        return Some(Pitch { hertz: 0.0, note: "no steady pitch".into(), spread_cents: 0.0, periodicity });
    }
    cents.sort_by(f64::total_cmp);
    let median = cents[cents.len() / 2];
    let spread = (cents.iter().map(|c| (c - median).powi(2)).sum::<f64>() / cents.len() as f64).sqrt();
    let hertz = 440.0 * 2f64.powf(median / 1200.0);
    Some(Pitch { hertz, note: note_name(hertz), spread_cents: spread, periodicity })
}

/// Each harmonic's level in dB from the first's, over a stretch, found about the loudest bin
/// within a quarter of the fundamental of where it should be.
fn harmonics(stretch: &[f32], rate: u32, fundamental: f64, count: usize) -> Vec<f64> {
    let bits = bits_for(stretch.len().clamp(4096, 1 << 16)).min(16);
    let bits = if (1usize << bits) > stretch.len() && bits > 12 { bits - 1 } else { bits };
    let power = welch(stretch, bits);
    let bin_hz = f64::from(rate) / (1usize << bits) as f64;
    let level = |n: usize| {
        let centre = n as f64 * fundamental / bin_hz;
        let reach = (fundamental / 4.0 / bin_hz).max(1.0);
        let low = (centre - reach).floor().max(0.0) as usize;
        let high = ((centre + reach).ceil() as usize).min(power.len() - 1);
        // The loudest bin, and the energy of the window's main lobe about it, two bins either
        // side, so that a harmonic between bins is not heard quieter than one on a bin.
        let peak = (low..=high).max_by(|&a, &b| power[a].total_cmp(&power[b])).unwrap_or(low);
        power[peak.saturating_sub(2)..=(peak + 2).min(power.len() - 1)].iter().sum::<f64>()
    };
    let first = level(1);
    (2..=count)
        .take_while(|&n| n as f64 * fundamental < 0.95 * f64::from(rate) / 2.0)
        .map(|n| db(level(n), true) - db(first, true))
        .collect()
}

/// A pure sine at `hertz`, half of full scale, `length` samples long: what the analyser's floor
/// is measured from.
fn pure(hertz: f64, rate: u32, length: usize) -> Vec<f32> {
    let step = std::f64::consts::TAU * hertz / f64::from(rate);
    (0..length).map(|n| (0.5 * (step * n as f64).sin()) as f32).collect()
}

/// The lowest a harmonic can be told at all, in dB from the first: a 32-bit sample's rounding
/// is about 2^-24 of full scale, -144 dB, and spreads over the harmonics at random about there.
const PRECISION: f64 = -140.0;

/// Whether a harmonic's level is under the analyser's floor there: within 3 dB of what a pure
/// sine measures, the window's leakage, or under 32-bit precision, not the sound either way.
pub fn under_floor(level: f64, floor: f64) -> bool {
    level <= (floor + 3.0).max(PRECISION)
}

/// Each harmonic said by its number and level, a run of them under the analyser's floor said
/// once: "2 -6.0, 3 -12.0, 4 to 16 under the analyser's floor".
fn harmonics_said(levels: &[f64], floors: &[f64]) -> Vec<String> {
    let mut said = Vec::new();
    let mut k = 0;
    while k < levels.len() {
        let under = |k: usize| floors.get(k).is_some_and(|&floor| under_floor(levels[k], floor));
        if under(k) {
            let first = k;
            while k + 1 < levels.len() && under(k + 1) {
                k += 1;
            }
            said.push(if k == first {
                format!("{} under the analyser's floor", first + 2)
            } else {
                format!("{} to {} under the analyser's floor", first + 2, k + 2)
            });
        } else {
            said.push(format!("{} {:.1}", k + 2, levels[k]));
        }
        k += 1;
    }
    said
}

fn brightness(mid: &[f32], rate: u32, envelope: &Envelope) -> Vec<(f64, f64)> {
    let bits = 11;
    let mut transform = Transform::new(bits);
    let window = hann(1 << bits);
    let bin_hz = f64::from(rate) / (1usize << bits) as f64;
    envelope
        .checkpoints
        .iter()
        .map(|&(t, _)| {
            let centre = ((envelope.onset + t) * f64::from(rate)) as usize;
            let from = centre.saturating_sub(1 << (bits - 1)).min(mid.len());
            let to = (from + (1 << bits)).min(mid.len());
            (t, centroid(&transform.power(&mid[from..to], &window), bin_hz))
        })
        .collect()
}

fn stereo(sound: &Sound) -> Stereo {
    let (mut ll, mut rr, mut lr, mut mid, mut side) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (&l, &r) in sound.left.iter().zip(&sound.right) {
        let (l, r) = (f64::from(l), f64::from(r));
        ll += l * l;
        rr += r * r;
        lr += l * r;
        mid += (l + r) * (l + r) / 4.0;
        side += (l - r) * (l - r) / 4.0;
    }
    Stereo {
        correlation: if ll > 0.0 && rr > 0.0 { lr / (ll * rr).sqrt() } else { 1.0 },
        side_below_mid_db: (side > 0.0 && mid > 0.0).then(|| db(mid, true) - db(side, true)),
    }
}

pub fn analyze(sound: &Sound, options: &Options) -> Report {
    let rate = sound.rate;
    let mid = sound.mid();
    let peak = |channel: &[f32]| channel.iter().filter(|s| s.is_finite()).fold(0.0f32, |m, s| m.max(s.abs()));
    let not_finite = sound.left.iter().chain(&sound.right).filter(|s| !s.is_finite()).count();
    let mean_square = mid.iter().filter(|s| s.is_finite()).map(|&s| f64::from(s) * f64::from(s)).sum::<f64>()
        / mid.len().max(1) as f64;
    let level = Level {
        peak_left_db: db(f64::from(peak(&sound.left)), false),
        peak_right_db: db(f64::from(peak(&sound.right)), false),
        rms_db: db(mean_square, true),
        not_finite,
    };
    let clean: Vec<f32> = mid.iter().map(|s| if s.is_finite() { *s } else { 0.0 }).collect();
    let envelope = envelope(sound, &clean);
    let (pitch, harmonics, brightness) = match &envelope {
        Some(envelope) => {
            // The envelope's times are by its windows, and one still sounding when the render
            // ends can reach a few milliseconds past it.
            let sample = |seconds: f64| ((seconds * f64::from(rate)) as usize).min(clean.len());
            let start = sample(envelope.onset + envelope.loud_after);
            let end = sample(envelope.onset + envelope.length);
            // Measured from where it is first within 3 dB of its peak, over at most two seconds.
            let to = end.min(start + 2 * rate as usize).max(start);
            let pitch = pitch(&clean, rate, start, to);
            let harmonics = match &pitch {
                Some(p) if p.hertz > 0.0 && to > start => {
                    let floor = harmonics(&pure(p.hertz, rate, to - start), rate, p.hertz, options.harmonics);
                    (harmonics(&clean[start..to], rate, p.hertz, options.harmonics), floor)
                }
                _ => (Vec::new(), Vec::new()),
            };
            (pitch, harmonics, brightness(&clean, rate, envelope))
        }
        None => (None, (Vec::new(), Vec::new()), Vec::new()),
    };
    let (harmonics, harmonic_floor) = harmonics;
    Report {
        seconds: sound.seconds(),
        rate,
        level,
        loudness: crate::loudness::loudness(&sound.left, &sound.right, rate),
        pitch,
        harmonics,
        harmonic_floor,
        spectrum: spectrum(&clean, rate),
        brightness,
        stereo: stereo(sound),
        envelope,
    }
}

fn seconds(value: f64) -> String {
    if value < 0.1 { format!("{:.1} ms", value * 1000.0) } else { format!("{value:.2} s") }
}

fn hertz(value: f64) -> String {
    if value >= 1000.0 { format!("{:.2} kHz", value / 1000.0) } else { format!("{value:.0} Hz") }
}

/// The report as a tree: a line for each measure, the envelope a branch of three, and the
/// measures by time or by harmonic as lists.
pub fn said(report: &Report) -> Vec<Said> {
    let mut said = Vec::new();
    let l = &report.level;
    said.push(Said::leaf(format!(
        "level: peak {:.1} dB left, {:.1} dB right; RMS {:.1} dB{}",
        l.peak_left_db,
        l.peak_right_db,
        l.rms_db,
        if l.not_finite > 0 { format!("; {} samples not finite", l.not_finite) } else { String::new() }
    )));
    said.push(Said::leaf(crate::loudness::line(&report.loudness)));
    match &report.envelope {
        None => said.push(Said::leaf("envelope: silence")),
        Some(e) => {
            let mut envelope = vec![Said::leaf(format!(
                "begins at {}, peaks {} later at {:.1} dB RMS, sounds for {} until 60 dB down",
                seconds(e.onset),
                seconds(e.peak_after),
                e.peak_db,
                seconds(e.length)
            ))];
            envelope.push(Said::list(
                "dB from the peak, by time from the onset",
                e.checkpoints.iter().map(|(t, level)| format!("{} {:.1}", seconds(*t), level)),
            ));
            if let Some(fall) = e.final_fall {
                if fall > 0.5 {
                    envelope.push(Said::leaf(format!(
                        "its last falls {fall:.1} dB a second, 60 dB in {}",
                        seconds(60.0 / fall)
                    )));
                } else {
                    envelope.push(Said::leaf("its last is steady, then stops"));
                }
            }
            said.push(Said::branch("envelope", envelope));
        }
    }
    said.push(Said::leaf(match &report.pitch {
        Some(p) if p.hertz > 0.0 => format!(
            "pitch: {:.2} Hz, {}; strays {:.1} cents; periodicity {:.2}",
            p.hertz, p.note, p.spread_cents, p.periodicity
        ),
        Some(p) => format!("pitch: none steady; periodicity {:.2}", p.periodicity),
        None => "pitch: none".into(),
    }));
    if !report.harmonics.is_empty() {
        said.push(Said::list(
            "harmonics, dB from the first",
            harmonics_said(&report.harmonics, &report.harmonic_floor),
        ));
    }
    let s = &report.spectrum;
    said.push(Said::leaf(format!(
        "spectrum: centroid {}, 85 percent below {}, flatness {:.3}",
        hertz(s.centroid),
        hertz(s.rolloff),
        s.flatness
    )));
    said.push(Said::list(
        "bands, third octaves, dB from the loudest",
        s.bands.iter().map(|(c, level)| {
            if *level <= FLOOR { format!("{} below {FLOOR}", hertz(*c)) } else { format!("{} {:.1}", hertz(*c), level) }
        }),
    ));
    if !report.brightness.is_empty() {
        said.push(Said::list(
            "brightness, centroid by time from the onset",
            report.brightness.iter().map(|(t, c)| format!("{} {}", seconds(*t), hertz(*c))),
        ));
    }
    let st = &report.stereo;
    said.push(Said::leaf(match st.side_below_mid_db {
        None => "stereo: mono".into(),
        Some(side) => format!("stereo: correlation {:.3}; sides {side:.1} dB below the middle", st.correlation),
    }));
    said
}

/// The report as printed lines.
pub fn lines(report: &Report) -> Vec<String> {
    crate::said::lines(&said(report))
}

/// Measures a sound and says it, after whatever was said before it (a rendering's taps): as
/// JSON, as a tree, or as lines, and pictured where asked.
pub fn tell(sound: &Sound, options: &Options, mut before: Vec<Said>) -> Result<(), String> {
    let report = analyze(sound, options);
    before.extend(said(&report));
    crate::said::emit(options.json, options.tree, &report, &before)?;
    if let Some(png) = &options.png {
        crate::picture::spectrogram(sound, png, options.view())?;
        println!("spectrogram: {}", png.display());
    }
    Ok(())
}

pub fn analyze_file(path: &Path, options: &Options) -> Result<(), String> {
    let sound = Sound::read(path)?;
    let heading = Said::leaf(format!("file: {}, {:.2} seconds at {} Hz", path.display(), sound.seconds(), sound.rate));
    tell(&sound, options, vec![heading])
}

/// What a rendering came to, briefly: its level, its latency, and what its probes said.
pub fn summary(rendered: &Rendered, patch: &calmsynth_protocol::Patch) {
    let sound = Sound { rate: rendered.rate, left: rendered.left.clone(), right: rendered.right.clone() };
    let report = analyze(
        &sound,
        &Options { json: false, tree: false, linear: false, resolution: Default::default(), harmonics: 0, png: None },
    );
    for line in &lines(&report)[..2] {
        println!("{line}");
    }
    if rendered.latency > 0 {
        println!("latency: {} samples, taken off the start", rendered.latency);
    }
    for reading in &rendered.readings {
        let module = show::module_by_id(patch, reading.module.number())
            .map_or_else(|| "a module".to_string(), |m| format!("\"{}\"", m.name));
        let report = &reading.report;
        let side = |values: &[f32; 2]| {
            values[..report.values.min(2)].iter().map(|v| format!("{v}")).collect::<Vec<_>>().join(" to ")
        };
        let (left, right) = (side(&report.left), side(&report.right));
        println!(
            "reading: {module} at {:.3} s{}: {} {}",
            reading.time as f64 / f64::from(rendered.rate),
            report.voice.map_or(String::new(), |v| format!(", voice {}", v + 1)),
            report.reads,
            if left == right { left } else { format!("left {left}, right {right}") },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Options {
        Options { json: false, tree: false, linear: false, resolution: Default::default(), harmonics: 8, png: None }
    }

    /// A tone of the given harmonics' amplitudes at `hertz`, falling 60 dB in `t60` seconds
    /// after `hold` seconds, from a quarter of a second of silence.
    fn tone(hertz: f64, amplitudes: &[f64], hold: f64, t60: f64) -> Sound {
        let rate = 48_000;
        let n = (rate as f64 * (0.25 + hold + t60 * 1.2)) as usize;
        let samples: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f64 / f64::from(rate) - 0.25;
                if t < 0.0 {
                    return 0.0;
                }
                let gain = if t < hold { 1.0 } else { 10f64.powf(-3.0 * (t - hold) / t60) };
                let x: f64 = amplitudes
                    .iter()
                    .enumerate()
                    .map(|(k, a)| a * (std::f64::consts::TAU * hertz * (k + 1) as f64 * t).sin())
                    .sum();
                (0.5 * gain * x) as f32
            })
            .collect();
        Sound { rate, left: samples.clone(), right: samples }
    }

    #[test]
    fn a_sound_still_ringing_when_the_render_ends_is_measured_to_its_end() {
        // Held to the last sample from an onset between the envelope's frames: the envelope's
        // end, by its frames, can fall a little after the last sample.
        let rate = 48_000;
        for silence in 0..64 {
            let n = rate as usize + silence * 37;
            let start = 4_800 + silence * 61;
            let samples: Vec<f32> = (0..n)
                .map(|i| {
                    if i < start {
                        return 0.0;
                    }
                    (0.5 * (std::f64::consts::TAU * 220.0 * i as f64 / f64::from(rate)).sin()) as f32
                })
                .collect();
            let sound = Sound { rate, left: samples.clone(), right: samples };
            analyze(&sound, &options());
        }
    }

    #[test]
    fn a_tone_is_heard_at_its_pitch_with_its_harmonics() {
        let report = analyze(&tone(220.0, &[1.0, 0.5, 0.0, 0.25], 1.0, 1.0), &options());
        let pitch = report.pitch.unwrap();
        assert!((pitch.hertz - 220.0).abs() < 0.1, "{}", pitch.hertz);
        assert_eq!(pitch.note, "A3");
        assert!((report.harmonics[0] + 6.02).abs() < 0.2, "{:?}", report.harmonics);
        assert!(report.harmonics[1] < -60.0, "{:?}", report.harmonics);
        assert!((report.harmonics[2] + 12.04).abs() < 0.2, "{:?}", report.harmonics);
        assert_eq!(report.stereo.side_below_mid_db, None);
    }

    #[test]
    fn a_pure_sine_has_no_harmonics_over_the_analyser_s_floor_and_a_quiet_one_is_heard() {
        // Held 2 s, so the stretch is not a whole number of windows: the last window ends with
        // the stretch, not cut off by it, which read the harmonics at -92 dB.
        let pure = analyze(&tone(261.6256, &[1.0], 2.2, 0.1), &options());
        assert!(pure.harmonics.iter().all(|&level| level < -130.0), "{:?}", pure.harmonics);
        assert!(
            pure.harmonics.iter().zip(&pure.harmonic_floor).all(|(&level, &floor)| under_floor(level, floor)),
            "{:?} over {:?}",
            pure.harmonics,
            pure.harmonic_floor
        );
        assert_eq!(harmonics_said(&pure.harmonics, &pure.harmonic_floor), ["2 to 8 under the analyser's floor"]);
        // A third harmonic 100 dB down is heard, and only it.
        let quiet = analyze(&tone(261.6256, &[1.0, 0.0, 1e-5], 2.2, 0.1), &options());
        assert!((quiet.harmonics[1] + 100.0).abs() < 0.5, "{:?}", quiet.harmonics);
        assert_eq!(
            harmonics_said(&quiet.harmonics, &quiet.harmonic_floor),
            [
                "2 under the analyser's floor",
                &format!("3 {:.1}", quiet.harmonics[1]),
                "4 to 8 under the analyser's floor"
            ]
        );
    }

    #[test]
    fn a_held_note_loudest_at_its_end_is_still_heard_at_its_pitch() {
        // A vowel's wave, its sixth harmonic the loudest, held with no envelope and cut off,
        // swelling a little all the while: its loudest moment is its last, and from there to the
        // end is too short to find a pitch in.
        let rate = 48_000;
        let harmonics = [0.13, 0.074, 0.064, 0.073, 0.124, 0.3, 0.104, 0.071, 0.085, 0.114];
        let samples: Vec<f32> = (0..rate * 3 / 2)
            .map(|i| {
                let t = f64::from(i) / f64::from(rate);
                let wave: f64 = harmonics
                    .iter()
                    .enumerate()
                    .map(|(k, a)| a * (std::f64::consts::TAU * 110.0 * (k + 1) as f64 * t).sin())
                    .sum();
                (0.5 * (1.0 + 0.05 * t) * wave) as f32
            })
            .collect();
        let sound = Sound { rate, left: samples.clone(), right: samples };
        let report = analyze(&sound, &options());
        assert!(report.envelope.as_ref().unwrap().peak_after > 1.4);
        let pitch = report.pitch.expect("a pitch");
        assert!((pitch.hertz - 110.0).abs() < 0.1, "{}", pitch.hertz);
        assert_eq!(pitch.note, "A2");
        let sixth = 20.0 * (0.3f64 / 0.13).log10();
        assert!((report.harmonics[4] - sixth).abs() < 0.3, "{:?}", report.harmonics);
    }

    #[test]
    fn the_envelope_finds_the_onset_and_the_fall() {
        let report = analyze(&tone(440.0, &[1.0], 0.5, 0.8), &options());
        let envelope = report.envelope.unwrap();
        assert!((envelope.onset - 0.25).abs() < 0.001, "{}", envelope.onset);
        let fall = envelope.final_fall.unwrap();
        assert!((60.0 / fall - 0.8).abs() < 0.03, "60 dB in {}", 60.0 / fall);
    }

    #[test]
    fn a_band_holds_a_tone_and_the_rest_are_far_below() {
        let report = analyze(&tone(1000.0, &[1.0], 1.0, 0.1), &options());
        let loudest = report.spectrum.bands.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        assert_eq!(loudest.0, 1000.0);
        assert!((report.spectrum.centroid - 1000.0).abs() < 20.0);
    }
}

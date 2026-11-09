//! Resynthesis moved in pitch, against the truth: test sounds made here, each as a sum of sines
//! whose frequencies are all moved by the ratio and whose levels keep their times, so the sound
//! as it should be at a pitch is known exactly. Each is resynthesized at the root key, moved by so
//! many semitones by the key, and scored against the same sound made at that pitch:
//!
//! * snr: the truth's power over that of the difference, in dB, the whole of it; 0 dB is a
//!   difference as loud as the sound.
//! * coherence: how far it is the truth's very wave, 1 where it is, by the cross-spectrum over
//!   the whole of it, each bin weighed by the truth's power, 50 Hz to 12.8 kHz.
//! * shape: how far each 40 ms is the truth's wave but for a lag within 8 ms, the best
//!   correlation, the mean weighed by the truth's power; for a held sound the truth's phases are
//!   only right but for where its time is counted from, which moves every sine's phase by
//!   (ratio - 1) times its frequency times the move, so that its wave is right but for a lag, and
//!   its snr means nothing. 1 is the very shape.
//! * fine: the mean difference in dB, bin by bin of a 4096-point transform, within 70 dB of each
//!   frame's loudest: how far the spectrum alone is right, phases aside.
//! * envelope: of the sounds with attacks, how far the loudness about each attack is the truth's,
//!   the mean difference in dB of each 2 ms's power from 10 ms before to 40 ms after, each held to
//!   60 dB below the attack's loudest: smearing, a softened attack, and an echo before it, as
//!   heard, where each sine's phase at the attack is not, and is no more right in the truth than
//!   others; and pre: the power from 25 ms to 3 ms before each against the 30 ms after, in dB.
//!
//! Run as `cargo run --release -p calmsynth-render --example resynthesis_shift -- [setting=value]...`,
//! settings shifts (semitones, by commas), sounds (by commas: steady, knock, pluck, bell, pulse, buzz, chord), models
//! (by commas: sines, free, peaks, gradient), highest (hertz: no sine above, 10 kHz unless set), speed, and out=<folder> to write each rendering and
//! its truth. Slowed, the truth is still the sound as made, so only a steady sound, steady or
//! buzz, is scored rightly: slowed, it should be just as it was.

use std::f64::consts::TAU;
use std::sync::Arc;

use calmsynth_dsp::fft::{Complex, ComplexFft, Direction};
use calmsynth_engine::modules::{Render, Resynthesis, ResynthesisLocking};
use calmsynth_engine::samples::{SampleAudio, SampleReference};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleSpec, Played};
use calmsynth_render::render;

const RATE: f64 = 48_000.0;
const SECONDS: f64 = 4.0;
const LENGTH: usize = 4096;
const HOP: usize = 1024;

/// A sine of a sound: its phase in cycles at a time, and its level.
struct Sine {
    /// Cycles at time t, at ratio 1; moved, r times as many, as the frequency is r times.
    cycles: Box<dyn Fn(f64) -> f64>,
    /// Its phase at no cycles, kept whatever the ratio: the sound's shape.
    offset: f64,
    level: Box<dyn Fn(f64) -> f64>,
    /// Its highest frequency at ratio 1, so a sound keeps only what stays below 10 kHz unmoved.
    highest: f64,
}

/// A test sound: its sines, and the times of its attacks.
struct Sound {
    name: &'static str,
    sines: Vec<Sine>,
    attacks: Vec<f64>,
}

impl Sound {
    /// The sound at `ratio` times its pitch, its levels at their times.
    fn at(&self, ratio: f64, highest: f64) -> Vec<f32> {
        let frames = (SECONDS * RATE) as usize;
        let mut out = vec![0.0f64; frames];
        for sine in self.sines.iter().filter(|s| s.highest < highest) {
            for (n, o) in out.iter_mut().enumerate() {
                let t = n as f64 / RATE;
                let level = (sine.level)(t);
                if level != 0.0 {
                    *o += level * (TAU * (ratio * (sine.cycles)(t) + sine.offset)).sin();
                }
            }
        }
        out.into_iter().map(|x| x as f32).collect()
    }
}

/// A level from `start`: up in 2 ms, then dying away over `tau` seconds.
fn struck(start: f64, tau: f64, level: f64) -> Box<dyn Fn(f64) -> f64> {
    Box::new(move |t| {
        if t < start {
            return 0.0;
        }
        let since = t - start;
        level * (since / 0.002).min(1.0) * (-since / tau).exp()
    })
}

/// Plucked notes, each a saw's harmonics in sine phase struck at once, overlapping as they die.
fn pluck() -> Sound {
    let notes = [(0.1, 110.0), (0.9, 146.8), (1.7, 196.0), (2.5, 130.8), (3.1, 164.8)];
    let mut sines = Vec::new();
    for &(start, f0) in &notes {
        for k in 1..200 {
            let f = f0 * k as f64;
            sines.push(Sine {
                cycles: Box::new(move |t| f * (t - start)),
                offset: 0.0,
                level: struck(start, 0.5 / (1.0 + 0.05 * k as f64), 0.25 / k as f64),
                highest: f,
            });
        }
    }
    Sound { name: "pluck", sines, attacks: notes.iter().map(|n| n.0).collect() }
}

/// Bell-like strikes: eight inharmonic modes, the higher dying faster, all from sine phase at once.
fn bell() -> Sound {
    let hits = [(0.2, 220.0), (0.7, 330.0), (1.3, 247.0), (1.6, 220.0), (2.4, 294.0), (3.0, 392.0)];
    let modes = [1.0, 1.59, 2.14, 2.65, 3.16, 3.5, 4.15, 5.4, 7.3, 9.8];
    let mut sines = Vec::new();
    for &(start, base) in &hits {
        for (i, &m) in modes.iter().enumerate() {
            let f = base * m;
            sines.push(Sine {
                cycles: Box::new(move |t| f * (t - start)),
                offset: 0.0,
                level: struck(start, 0.4 / (1.0 + 0.4 * i as f64), 0.2 / (1.0 + i as f64).sqrt()),
                highest: f,
            });
        }
    }
    Sound { name: "bell", sines, attacks: hits.iter().map(|h| h.0).collect() }
}

/// Knocks: short inharmonic strikes, each dying within 100 ms, alone in silence; the plainest
/// test of an attack.
fn knock() -> Sound {
    let hits = [(0.3, 400.0), (0.8, 600.0), (1.3, 300.0), (1.8, 900.0), (2.3, 500.0), (2.8, 700.0), (3.3, 350.0)];
    let modes = [1.0, 1.47, 2.09, 2.56, 3.39, 4.1, 5.2];
    let mut sines = Vec::new();
    for &(start, base) in &hits {
        for (i, &m) in modes.iter().enumerate() {
            let f = base * m;
            sines.push(Sine {
                cycles: Box::new(move |t| f * (t - start)),
                offset: 0.0,
                level: struck(start, 0.03 / (1.0 + 0.2 * i as f64), 0.3 / (1.0 + i as f64).sqrt()),
                highest: f,
            });
        }
    }
    Sound { name: "knock", sines, attacks: hits.iter().map(|h| h.0).collect() }
}

/// A voice's pulses: every harmonic of 100 Hz in cosine phase, a train of sharp pulses, with a
/// vibrato of 1 percent at 5 Hz, swelling in and out. Its shape, a pulse each period, is what a
/// moved pitch keeps or smears.
fn pulse() -> Sound {
    pulses("pulse", 0.01)
}

/// The same with no vibrato.
fn buzz() -> Sound {
    pulses("buzz", 0.0)
}

fn pulses(name: &'static str, vibrato: f64) -> Sound {
    let f0 = 100.0;
    // The fundamental's cycles: f0 (t + 0.01 sin(2 pi 5 t) / (2 pi 5)).
    let mut sines = Vec::new();
    for k in 1..100 {
        let kf = k as f64;
        sines.push(Sine {
            cycles: Box::new(move |t| kf * f0 * (t + vibrato * (TAU * 5.0 * t).sin() / (TAU * 5.0))),
            offset: 0.25,
            level: Box::new(move |t| {
                let swell = (t / 0.3).min(1.0) * ((SECONDS - 0.2 - t) / 0.3).clamp(0.0, 1.0);
                0.08 * 0.97f64.powf(kf) * swell
            }),
            highest: kf * f0 * 1.01,
        });
    }
    Sound { name, sines, attacks: Vec::new() }
}

/// A chord held: three saw-like notes, their harmonics at fixed random phases, swelling in one
/// after another; harmonics of the notes near each other beat.
fn chord() -> Sound {
    let notes = [(0.1, 130.8), (0.6, 164.8), (1.1, 196.0)];
    let mut sines = Vec::new();
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    for &(start, f0) in &notes {
        for k in 1..80 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let psi = (seed >> 11) as f64 / (1u64 << 53) as f64;
            let f = f0 * k as f64;
            sines.push(Sine {
                cycles: Box::new(move |t| f * t),
                offset: psi,
                level: Box::new(move |t| {
                    let up = ((t - start) / 0.15).clamp(0.0, 1.0);
                    let down = ((SECONDS - 0.2 - t) / 0.3).clamp(0.0, 1.0);
                    0.15 / k as f64 * up * down
                }),
                highest: f,
            });
        }
    }
    Sound { name: "chord", sines, attacks: Vec::new() }
}

/// Steady sines, one within a band and one on the crossover at 800 Hz: a check, as any locking
/// should keep a steady sine whole.
fn steady() -> Sound {
    let sines = [440.0, 800.0, 1500.0]
        .into_iter()
        .map(|f| Sine {
            cycles: Box::new(move |t| f * t),
            offset: 0.0,
            level: Box::new(|t| 0.2 * (t / 0.05).min(1.0) * ((SECONDS - 0.1 - t) / 0.05).clamp(0.0, 1.0)),
            highest: f,
        })
        .collect();
    Sound { name: "steady", sines, attacks: Vec::new() }
}

/// The sound resynthesized by `model`, at `semitones` from its root.
fn resynthesized(source: &[f32], model: &str, semitones: i32, speed: f32) -> Vec<f32> {
    let audio = Arc::new(SampleAudio::new(vec![source.to_vec(), source.to_vec()], RATE, Some(60), None));
    let mut resynthesis =
        Resynthesis::with(audio, SampleReference { name: "test".into(), ..SampleReference::default() });
    match model {
        "sines" => {}
        "free" => {
            resynthesis.bins = true;
            resynthesis.locking = ResynthesisLocking::Free;
        }
        "peaks" => {
            resynthesis.bins = true;
            resynthesis.locking = ResynthesisLocking::Peaks;
        }
        "gradient" => {
            resynthesis.bins = true;
            resynthesis.locking = ResynthesisLocking::Gradient;
        }
        _ => panic!("no such model as {model}"),
    }
    let mut patch = Document::new();
    let spec: Arc<dyn ModuleSpec> = Arc::new(resynthesis);
    let source_module = patch.add_named(spec, "resynthesis".into());
    let renderer = patch.add(Render { partials: 4096, ..Render::default() });
    let output = patch.output();
    patch.set_rest(source_module.port(Resynthesis::SPEED), speed).unwrap();
    patch.connect(source_module.port(0), renderer.port(Render::PARTIALS)).unwrap();
    patch.connect(renderer.port(0), output.port(0)).unwrap();
    let key = (60 + semitones) as u8;
    let heard = render(
        &patch,
        EngineConfig::at(RATE),
        &[source.len()],
        &[Event { at: 0, played: Played::Pressed { key, velocity: 1.0 } }],
    );
    heard.left
}

fn power(x: &[f32]) -> f64 {
    x.iter().map(|v| f64::from(*v).powi(2)).sum()
}

fn snr(truth: &[f32], made: &[f32]) -> f64 {
    let difference: f64 = truth.iter().zip(made).map(|(a, b)| (f64::from(*a) - f64::from(*b)).powi(2)).sum();
    10.0 * (power(truth) / difference.max(1e-30)).log10()
}

fn hann() -> Vec<f32> {
    (0..LENGTH).map(|j| (0.5 - 0.5 * (TAU * j as f64 / LENGTH as f64).cos()) as f32).collect()
}

/// Coherence over 50 Hz to 12.8 kHz, each bin weighed by the truth's power; and the mean
/// difference in dB bin by bin within 70 dB of each frame's loudest.
fn spectral(truth: &[f32], made: &[f32]) -> (f64, f64, String) {
    let fft = ComplexFft::new(LENGTH.trailing_zeros(), Direction::Forward);
    let window = hann();
    let half = LENGTH / 2;
    let mut cross = vec![(0.0f64, 0.0f64); half];
    let (mut pa, mut pb) = (vec![0.0f64; half], vec![0.0f64; half]);
    let (mut a, mut b) = (vec![Complex::ZERO; LENGTH], vec![Complex::ZERO; LENGTH]);
    let bin = RATE / LENGTH as f64;
    let (low, high) = ((50.0 / bin) as usize, (12_800.0 / bin) as usize);
    let (mut fine, mut count) = (0.0, 0usize);
    let (mut fine_by, mut count_by) = ([0.0f64; 8], [0usize; 8]);
    let db = |p: f64| 10.0 * (p + 1e-20).log10();
    for k in 0..(truth.len().min(made.len()) - LENGTH) / HOP {
        for j in 0..LENGTH {
            a[j] = Complex::new(truth[k * HOP + j] * window[j], 0.0);
            b[j] = Complex::new(made[k * HOP + j] * window[j], 0.0);
        }
        fft.run(&mut a);
        fft.run(&mut b);
        let powers = |x: &[Complex]| -> Vec<f64> {
            x[..half].iter().map(|c| f64::from(c.re).powi(2) + f64::from(c.im).powi(2)).collect()
        };
        let (qa, qb) = (powers(&a), powers(&b));
        let gate = db(qa[low..high].iter().copied().fold(0.0, f64::max)) - 70.0;
        for k in low..high {
            let (x, y) = (db(qa[k]), db(qb[k]));
            if x.max(y) > gate {
                fine += (y.max(gate) - x.max(gate)).abs();
                count += 1;
                let octave = ((k as f64 * bin / 50.0).log2().floor() as usize).min(7);
                fine_by[octave] += (y.max(gate) - x.max(gate)).abs();
                count_by[octave] += 1;
            }
            // a conj(b)
            let (ar, ai, br, bi) = (f64::from(a[k].re), f64::from(a[k].im), f64::from(b[k].re), f64::from(b[k].im));
            cross[k].0 += ar * br + ai * bi;
            cross[k].1 += ai * br - ar * bi;
            pa[k] += qa[k];
            pb[k] += qb[k];
        }
    }
    let (mut sum, mut weight) = (0.0, 0.0);
    for k in low..high {
        let c = cross[k].0.hypot(cross[k].1) / (pa[k] * pb[k]).sqrt().max(1e-30);
        sum += c * pa[k];
        weight += pa[k];
    }
    let octaves: Vec<String> = [50.0, 100.0, 200.0, 400.0, 800.0, 1600.0, 3200.0, 6400.0]
        .iter()
        .map(|&low: &f64| {
            let (mut sum, mut weight) = (0.0, 0.0);
            for k in (low / bin) as usize..((2.0 * low / bin) as usize).min(half) {
                sum += cross[k].0.hypot(cross[k].1) / (pa[k] * pb[k]).sqrt().max(1e-30) * pa[k];
                weight += pa[k];
            }
            let octave = (low / 50.0f64).log2() as usize;
            format!(
                "{low:.0} {:.2} ({:.1} dB)",
                sum / weight.max(1e-30),
                fine_by[octave] / count_by[octave].max(1) as f64
            )
        })
        .collect();
    (sum / weight.max(1e-30), fine / count.max(1) as f64, octaves.join(", "))
}

/// Each 40 ms's best correlation with the truth within 8 ms of lag, the mean weighed by the
/// truth's power.
fn shape(truth: &[f32], made: &[f32]) -> f64 {
    let (span, reach) = ((0.04 * RATE) as usize, (0.008 * RATE) as i64);
    let (mut sum, mut weight) = (0.0, 0.0);
    let mut at = reach as usize;
    while at + span + reach as usize <= truth.len().min(made.len()) {
        let t = &truth[at..at + span];
        let pt = power(t);
        if pt > 1e-9 {
            let mut best = f64::MIN;
            for lag in -reach..=reach {
                let m = &made[(at as i64 + lag) as usize..(at as i64 + lag) as usize + span];
                let dot: f64 = t.iter().zip(m).map(|(a, b)| f64::from(*a) * f64::from(*b)).sum();
                best = best.max(dot / (pt * power(m)).sqrt().max(1e-30));
            }
            sum += best * pt;
            weight += pt;
        }
        at += span;
    }
    sum / weight.max(1e-30)
}

/// About each attack: the envelope's difference in dB, and the power 25 to 3 ms before against the
/// 30 ms after, in dB; each the mean over the attacks.
fn attacks(truth: &[f32], made: &[f32], times: &[f64]) -> Option<(f64, f64)> {
    if times.is_empty() {
        return None;
    }
    let ms = |x: f64| (x * RATE / 1000.0) as usize;
    let (mut s, mut pre) = (0.0, 0.0);
    for &t in times {
        let at = (t * RATE) as usize;
        let blocks: Vec<(f64, f64)> = (0..25)
            .map(|b| {
                let from = at - ms(10.0) + b * ms(2.0);
                (power(&truth[from..from + ms(2.0)]), power(&made[from..from + ms(2.0)]))
            })
            .collect();
        let loudest = blocks.iter().map(|b| b.0).fold(0.0, f64::max);
        let db = |p: f64| 10.0 * p.max(loudest * 1e-6).max(1e-30).log10();
        s += blocks.iter().map(|&(a, b)| (db(a) - db(b)).abs()).sum::<f64>() / blocks.len() as f64;
        let before = power(&made[at - ms(25.0)..at - ms(3.0)]);
        let after = power(&made[at..at + ms(30.0)]);
        pre += 10.0 * (before / after.max(1e-30)).max(1e-12).log10();
    }
    Some((s / times.len() as f64, pre / times.len() as f64))
}

fn write_wav(path: &std::path::Path, samples: &[f32]) {
    let mut bytes = Vec::new();
    let data = (samples.len() * 4) as u32;
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&3u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&(RATE as u32).to_le_bytes());
    bytes.extend_from_slice(&((RATE as u32) * 4).to_le_bytes());
    bytes.extend_from_slice(&4u16.to_le_bytes());
    bytes.extend_from_slice(&32u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for x in samples {
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    std::fs::write(path, bytes).expect("written");
}

fn main() {
    let (mut shifts, mut sounds, mut models, mut out) = (
        vec![0, -7, 4, 12],
        vec!["steady", "knock", "pluck", "bell", "pulse", "buzz", "chord"],
        vec!["sines", "free", "peaks", "gradient"],
        None,
    );
    let mut owned = Vec::new();
    let mut verbose = false;
    let mut speed = 1.0f32;
    let mut highest = 10_000.0;
    for arg in std::env::args().skip(1) {
        let (name, value) = arg.split_once('=').expect("setting=value");
        match name {
            "shifts" => shifts = value.split(',').map(|s| s.parse().expect("semitones")).collect(),
            "sounds" | "models" => owned.push((name.to_string(), value.to_string())),
            "out" => out = Some(std::path::PathBuf::from(value)),
            "octaves" => verbose = value == "on",
            "highest" => highest = value.parse().expect("hertz"),
            "speed" => speed = value.parse().expect("a speed"),
            _ => panic!("no such setting as {name}"),
        }
    }
    for (name, value) in &owned {
        let list: Vec<&str> = value.split(',').collect();
        if name == "sounds" { sounds = list } else { models = list }
    }
    if let Some(folder) = &out {
        std::fs::create_dir_all(folder).expect("the folder");
    }
    for sound in
        [steady(), knock(), pluck(), bell(), pulse(), buzz(), chord()].into_iter().filter(|s| sounds.contains(&s.name))
    {
        let source = sound.at(1.0, highest);
        for &semitones in &shifts {
            let ratio = 2f64.powf(f64::from(semitones) / 12.0);
            let truth = sound.at(ratio, highest);
            if let Some(folder) = &out {
                write_wav(&folder.join(format!("{} {semitones:+} truth.wav", sound.name)), &truth);
            }
            if let Some((_, pre)) = attacks(&truth, &truth, &sound.attacks) {
                println!("{} {semitones:+} truth: pre {pre:.1} dB", sound.name);
            }
            for &model in &models {
                let made = resynthesized(&source, model, semitones, speed);
                if let Some(folder) = &out {
                    write_wav(&folder.join(format!("{} {semitones:+} {model}.wav", sound.name)), &made);
                }
                let (coherence, fine, octaves) = spectral(&truth, &made);
                let mut line = format!(
                    "{} {semitones:+} {model}: snr {:.1} dB, shape {:.3}, coherence {coherence:.3}, fine {fine:.2} dB",
                    sound.name,
                    snr(&truth, &made),
                    shape(&truth, &made)
                );
                if let Some((s, pre)) = attacks(&truth, &made, &sound.attacks) {
                    line += &format!(", envelope {s:.2} dB, pre {pre:.1} dB");
                }
                if verbose {
                    line += &format!("\n    coherence by octave: {octaves}");
                }
                println!("{line}");
            }
        }
    }
}

//! A recording against its resynthesis at its own speed, spectrum by spectrum: the mean
//! difference in dB, bin by bin of a 4096-point transform (fine), and by critical band (coarse),
//! where either is within 70 dB of the frame's loudest, 40 Hz to 16 kHz. Fine much worse than
//! coarse is tones played as noise, or noise as tones. Run as
//! `cargo run --release -p calmsynth-render --example resynthesis_ab -- <file.wav> [setting=value]...`,
//! settings sine_test, noise_density, floor, cycles (octave bands), bins=on, partials (the
//! render's), and speed (for listening: the scores mean nothing but at 1); `out=<file.wav>`
//! writes the resynthesis, and `against=<file.wav>` scores a rendering made elsewhere in its place.

use std::sync::Arc;

use calmsynth_dsp::fft::{Complex, ComplexFft, Direction};
use calmsynth_dsp::files::read_wav_sample;
use calmsynth_engine::modules::{Render, Resynthesis};
use calmsynth_engine::samples::{SampleAudio, SampleReference};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleSpec, Played};
use calmsynth_render::render;

const LENGTH: usize = 4096;
const HOP: usize = 2048;

/// Each frame's power, bin by bin, of each side of a recording, left's frames then right's: each
/// side by itself, as partials keep no difference of phase between the sides, and a middle would
/// hear that as a difference of level.
fn spectra(left: &[f32], right: &[f32]) -> Vec<Vec<f32>> {
    let mut frames = side(left);
    frames.extend(side(right));
    frames
}

fn side(samples: &[f32]) -> Vec<Vec<f32>> {
    let fft = ComplexFft::new(LENGTH.trailing_zeros(), Direction::Forward);
    let window: Vec<f32> =
        (0..LENGTH).map(|j| (0.5 - 0.5 * (std::f64::consts::TAU * j as f64 / LENGTH as f64).cos()) as f32).collect();
    let mut data = vec![Complex::ZERO; LENGTH];
    (0..samples.len().saturating_sub(LENGTH) / HOP)
        .map(|k| {
            for j in 0..LENGTH {
                data[j] = Complex::new(samples[k * HOP + j] * window[j], 0.0);
            }
            fft.run(&mut data);
            data[..LENGTH / 2].iter().map(|x| x.re * x.re + x.im * x.im).collect()
        })
        .collect()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("a WAV file");
    let sample = read_wav_sample(&std::fs::read(&path).expect("the file")).expect("a WAV");
    let rate = sample.rate;
    let mut channels = sample.channels.clone();
    if channels.len() == 1 {
        channels.push(channels[0].clone());
    }
    let audio = Arc::new(SampleAudio::new(channels.clone(), rate, Some(60), None));
    let mut resynthesis =
        Resynthesis::with(audio, SampleReference { name: path.clone(), ..SampleReference::default() });
    let (mut out, mut against, mut partials, mut speed) = (None, None, 1024usize, 1.0f32);
    for arg in args {
        let (name, value) = arg.split_once('=').expect("setting=value");
        let number = || value.parse::<f64>().expect("a number");
        match name {
            "out" => out = Some(value.to_string()),
            "against" => against = Some(value.to_string()),
            "bins" => resynthesis.bins = value == "on",
            "partials" => partials = number() as usize,
            "speed" => speed = number() as f32,
            "sine_test" => resynthesis.sine_test = number(),
            "noise_density" => resynthesis.noise_density = number() as usize,
            "floor" => resynthesis.floor = number(),
            "cycles" => {
                resynthesis.octaves = true;
                resynthesis.cycles = number();
            }
            _ => panic!("no such setting as {name}"),
        }
    }
    // What the analysis holds: each band's tracks' power, the middle of their sides.
    let analysis = resynthesis.analysis();
    let mut held = [0.0f64; 45];
    if let Some(analysis) = &analysis {
        for band in &analysis.bands {
            for i in 0..band.track.len() {
                let (a, pan) = (f64::from(band.amplitude[i]), f64::from(band.pan[i]));
                let middle = 0.5 * a * ((1.0 - pan.max(0.0)) + (1.0 + pan.min(0.0)));
                let erb = (21.4 * (1.0 + 0.00437 * f64::from(band.frequency[i])).log10()) as usize;
                held[erb.min(44)] += 0.5 * middle * middle * band.hop / analysis.seconds;
            }
        }
        let words: Vec<String> = (0..45)
            .step_by(3)
            .filter(|&b| held[b] > 0.0)
            .map(|b| format!("{b}: {:.1}", 10.0 * held[b].log10()))
            .collect();
        println!("tracks' power the analysis holds, dB by critical band: {}", words.join(", "));
    }
    let mut patch = Document::new();
    let spec: Arc<dyn ModuleSpec> = Arc::new(resynthesis);
    let source = patch.add_named(spec, "resynthesis".into());
    let renderer = patch.add(Render { partials, ..Render::default() });
    patch.set_rest(source.port(Resynthesis::SPEED), speed).unwrap();
    let output = patch.output();
    patch.connect(source.port(0), renderer.port(Render::PARTIALS)).unwrap();
    patch.connect(renderer.port(0), output.port(0)).unwrap();
    let frames = (channels[0].len() as f32 / speed.max(0.01)) as usize;
    let started = std::time::Instant::now();
    let (left, right) = match &against {
        // A rendering made elsewhere, as an earlier version's, scored in this one's place.
        Some(file) => {
            let other = read_wav_sample(&std::fs::read(file).expect("the rendering")).expect("a WAV");
            let fit = |c: &Vec<f32>| {
                let mut c = c.clone();
                c.resize(frames, 0.0);
                c
            };
            let right = other.channels.get(1).unwrap_or(&other.channels[0]);
            (fit(&other.channels[0]), fit(right))
        }
        None => {
            let heard = render(
                &patch,
                EngineConfig::at(rate),
                &[frames],
                &[Event { at: 0, played: Played::Pressed { key: 60, velocity: 1.0 } }],
            );
            (heard.left, heard.right)
        }
    };
    eprintln!("analysed and rendered in {:.1} s", started.elapsed().as_secs_f64());
    if let Some(out) = out {
        let mut bytes = Vec::new();
        let data = (frames * 8) as u32;
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&3u16.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&(rate as u32).to_le_bytes());
        bytes.extend_from_slice(&((rate as u32) * 8).to_le_bytes());
        bytes.extend_from_slice(&8u16.to_le_bytes());
        bytes.extend_from_slice(&32u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data.to_le_bytes());
        for k in 0..frames {
            bytes.extend_from_slice(&left[k].to_le_bytes());
            bytes.extend_from_slice(&right[k].to_le_bytes());
        }
        std::fs::write(&out, bytes).expect("written");
    }

    // Drift: for each ten seconds, the lag within 20 ms at which the resynthesis's left side best
    // matches the recording's over a second, and how well.
    {
        let reach = (0.02 * rate) as i64;
        let span = rate as usize;
        let mut words = Vec::new();
        let mut at = span;
        while at + span + reach as usize <= frames.min(channels[0].len()) {
            let (mut best, mut best_lag) = (f64::MIN, 0i64);
            for lag in -reach..=reach {
                let dot: f64 = (0..span)
                    .step_by(2)
                    .map(|n| f64::from(left[(at as i64 + n as i64 + lag) as usize]) * f64::from(channels[0][at + n]))
                    .sum();
                if dot > best {
                    (best, best_lag) = (dot, lag);
                }
            }
            let size = |x: &[f32]| x.iter().step_by(2).map(|v| f64::from(*v).powi(2)).sum::<f64>().sqrt();
            let shifted = &left[(at as i64 + best_lag) as usize..(at as i64 + best_lag) as usize + span];
            let c = best / (size(shifted) * size(&channels[0][at..at + span])).max(1e-30);
            words.push(format!("{:.0} s: {best_lag:+} at {c:.2}", at as f64 / rate));
            at += 10 * span;
        }
        println!("best lag in samples, by time: {}", words.join(", "));
    }
    // Coherence by octave, the left side: how far the resynthesis is the recording's very wave,
    // 1 where it is, by the cross-spectrum over the whole of it.
    {
        let fft = ComplexFft::new(LENGTH.trailing_zeros(), Direction::Forward);
        let window: Vec<f32> = (0..LENGTH)
            .map(|j| (0.5 - 0.5 * (std::f64::consts::TAU * j as f64 / LENGTH as f64).cos()) as f32)
            .collect();
        let mut cross = vec![Complex::ZERO; LENGTH / 2];
        let (mut pa, mut pb) = (vec![0.0f64; LENGTH / 2], vec![0.0f64; LENGTH / 2]);
        let mut a = vec![Complex::ZERO; LENGTH];
        let mut b = vec![Complex::ZERO; LENGTH];
        for k in 0..(frames.min(channels[0].len()).saturating_sub(LENGTH)) / HOP {
            for j in 0..LENGTH {
                a[j] = Complex::new(channels[0][k * HOP + j] * window[j], 0.0);
                b[j] = Complex::new(left[k * HOP + j] * window[j], 0.0);
            }
            fft.run(&mut a);
            fft.run(&mut b);
            for bin in 0..LENGTH / 2 {
                cross[bin] = cross[bin] + a[bin] * b[bin].conj();
                pa[bin] += f64::from(a[bin].abs()).powi(2);
                pb[bin] += f64::from(b[bin].abs()).powi(2);
            }
        }
        let bin = rate / LENGTH as f64;
        let words: Vec<String> = [50.0, 100.0, 200.0, 400.0, 800.0, 1600.0, 3200.0, 6400.0, 12_800.0]
            .iter()
            .map(|&low: &f64| {
                let range = (low / bin) as usize..((2.0 * low / bin) as usize).min(LENGTH / 2);
                // Each bin's coherence, weighed by the recording's power there.
                let (mut sum, mut weight) = (0.0, 0.0);
                for k in range {
                    let c = f64::from(cross[k].abs()) / (pa[k] * pb[k]).sqrt().max(1e-30);
                    sum += c * pa[k];
                    weight += pa[k];
                }
                format!("{low:.0} Hz {:.3}", sum / weight.max(1e-30))
            })
            .collect();
        println!("coherence by octave: {}", words.join(", "));
    }
    let (was, made) = (spectra(&channels[0], &channels[1]), spectra(&left, &right));
    let bin = rate / LENGTH as f64;
    let (low, high) = ((40.0 / bin) as usize, (16_000.0 / bin) as usize);
    let erb = |f: f64| (21.4 * (1.0 + 0.00437 * f).log10()) as usize;
    let db = |p: f32| 10.0 * (f64::from(p) + 1e-20).log10();
    let (mut fine, mut fine_count, mut coarse, mut coarse_count) = (0.0, 0usize, 0.0, 0usize);
    let (mut louder, mut quieter) = (0.0, 0.0);
    let (mut by_band, mut by_band_count) = ([0.0f64; 45], [0usize; 45]);
    let (mut power_was, mut power_made) = ([0.0f64; 45], [0.0f64; 45]);
    for (a, b) in was.iter().zip(&made) {
        let loudest = a[low..high].iter().copied().fold(0.0, f32::max);
        let gate = db(loudest) - 70.0;
        let mut bands_a = [0.0f64; 45];
        let mut bands_b = [0.0f64; 45];
        for k in low..high {
            bands_a[erb(k as f64 * bin)] += f64::from(a[k]);
            bands_b[erb(k as f64 * bin)] += f64::from(b[k]);
            let (x, y) = (db(a[k]), db(b[k]));
            if x.max(y) > gate {
                let d = y.max(gate) - x.max(gate);
                fine += d.abs();
                fine_count += 1;
                if d > 0.0 { louder += d } else { quieter -= d }
            }
        }
        for band in 0..45 {
            power_was[band] += bands_a[band];
            power_made[band] += bands_b[band];
            let (x, y) = (10.0 * (bands_a[band] + 1e-20).log10(), 10.0 * (bands_b[band] + 1e-20).log10());
            if x.max(y) > gate + 20.0 {
                coarse += (y - x).abs();
                coarse_count += 1;
                by_band[band] += y - x;
                by_band_count[band] += 1;
            }
        }
    }
    println!(
        "fine {:.2} dB (resynthesis louder {:.2}, quieter {:.2}), coarse {:.2} dB",
        fine / fine_count as f64,
        louder / fine_count as f64,
        quieter / fine_count as f64,
        coarse / coarse_count as f64
    );
    let words: Vec<String> = (0..45)
        .step_by(3)
        .filter(|&b| by_band_count[b] > 0)
        .map(|b| {
            let f = (10f64.powf(b as f64 / 21.4) - 1.0) / 0.00437;
            format!("{:.0} Hz {:+.1}", f, by_band[b] / by_band_count[b] as f64)
        })
        .collect();
    println!("by band, resynthesis less the recording, mean of each frame's dB: {}", words.join(", "));
    let words: Vec<String> = (0..45)
        .step_by(3)
        .filter(|&b| power_was[b] > 0.0)
        .map(|b| {
            let f = (10f64.powf(b as f64 / 21.4) - 1.0) / 0.00437;
            format!("{:.0} Hz {:+.1}", f, 10.0 * (power_made[b] / power_was[b]).log10())
        })
        .collect();
    println!("by band, resynthesis less the recording, all its power: {}", words.join(", "));
    // The resynthesis's power by critical band, as a mean, beside what the analysis holds.
    let scale = 16.0 / (3.0 * (LENGTH * LENGTH) as f64) / made.len() as f64;
    let words: Vec<String> = (0..45)
        .step_by(3)
        .filter(|&b| power_made[b] > 0.0)
        .map(|b| format!("{b}: {:.1}", 10.0 * (power_made[b] * scale).log10()))
        .collect();
    println!("the resynthesis's power, dB by critical band: {}", words.join(", "));
}

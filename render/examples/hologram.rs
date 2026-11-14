//! Renders the hologram (calmsynth_dsp::hologram) to WAV files in a folder: six seeds at a speed
//! of 356, the first on the grid and fully off it, some with pitches asked for, and the first
//! given at 48000 Hz. Each is six seconds, made at 44100 Hz, brought to a peak of -3 dB so that
//! they are judged at a level; and how long each took is said, against the six seconds.
//!
//! cargo run --release -p calmsynth-render --example hologram -- <folder>
//!
//! With a name after the folder it renders one take of that name instead, set by name=value
//! pairs ([`take`]): `-- <folder> sparse seed=120 density=0.2 seconds=20`.

use std::path::PathBuf;
use std::time::Instant;

use calmsynth_dsp::hologram::{Controls, Form, Piece, Player};
use calmsynth_render::wav;

/// One take, where more than the folder is given: its name, then any of seed, seconds, speed,
/// position, dynamics, bed, humanize, ground, density, patterns, change, regularity, motion,
/// noise, clicks, glides, and variety, each as name=value. Brought to a peak of -3 dB, or with
/// raw=1 left as it is made.
fn take(folder: &std::path::Path, name: &str, set: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let (mut seed, mut seconds, mut position, mut raw) = (1u64, 6.0, 0.0, false);
    let (mut controls, mut form) = (Controls::default(), Form::default());
    for pair in set {
        let (key, value) = pair.split_once('=').ok_or("name=value")?;
        let value: f64 = value.parse()?;
        match key {
            "seed" => seed = value as u64,
            "raw" => raw = value > 0.0,
            "seconds" => seconds = value,
            "position" => position = value,
            "speed" => controls.speed = value,
            "dynamics" => controls.dynamics = value,
            "bed" => controls.bed = value,
            "humanize" => controls.humanize = value,
            "ground" => controls.ground = value,
            "density" => form.density = value,
            "patterns" => form.patterns = value,
            "change" => form.change = value,
            "regularity" => form.regularity = value,
            "motion" => form.motion = value,
            "noise" => form.noise = value,
            "clicks" => form.clicks = value,
            "glides" => form.glides = value,
            "variety" => form.variety = value,
            _ => return Err(format!("no setting called {key}").into()),
        }
    }
    let (piece, mut player) = (Piece::new(seed, form), Player::default());
    let began = Instant::now();
    let (mut left, mut right): (Vec<f32>, Vec<f32>) =
        (0..(controls.rate * seconds) as u64).map(|_| player.next(&piece, &controls, position, controls.rate)).unzip();
    let took = began.elapsed().as_secs_f64();
    let peak = left.iter().chain(&right).fold(0.0f32, |peak, x| peak.max(x.abs()));
    let gain = if raw { 1.0 } else { 0.708 / peak.max(1e-9) };
    left.iter_mut().chain(&mut right).for_each(|x| *x *= gain);
    wav::write(&folder.join(format!("{name}.wav")), controls.rate as u32, &left, &right)?;
    println!("{name}: peak was {:.1} dB, {:.1} percent of its length", 20.0 * peak.log10(), took / seconds * 100.0);
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let folder = PathBuf::from(args.get(1).ok_or("the folder to render into")?);
    std::fs::create_dir_all(&folder)?;
    if let Some(name) = args.get(2) {
        return take(&folder, name, &args[3..]);
    }
    let plain = Controls::default();
    let pitched = |pitches: [f64; 4]| Controls { pitches, ..plain };
    let mut takes: Vec<(String, u64, Controls, f64)> =
        (1..=6).map(|seed| (format!("seed-{seed}"), seed, plain, plain.rate)).collect();
    takes.push(("seed-1-on-the-grid".into(), 1, Controls { humanize: 0.0, ..plain }, plain.rate));
    takes.push(("seed-1-fully-off-the-grid".into(), 1, Controls { humanize: 1.0, ..plain }, plain.rate));
    takes.push(("seed-1-pitches-55-110".into(), 1, pitched([55.0, 110.0, 0.0, 0.0]), plain.rate));
    takes.push(("seed-2-pitches-55-110".into(), 2, pitched([55.0, 110.0, 0.0, 0.0]), plain.rate));
    takes.push(("seed-3-pitches-65-98-262".into(), 3, pitched([65.4, 98.0, 261.6, 0.0]), plain.rate));
    takes.push(("seed-4-pitch-40".into(), 4, pitched([40.0, 0.0, 0.0, 0.0]), plain.rate));
    takes.push(("seed-1-at-48000".into(), 1, plain, 48000.0));
    for (name, seed, controls, host) in takes {
        let (piece, mut player) = (Piece::new(seed, Form::default()), Player::default());
        let began = Instant::now();
        let (mut left, mut right): (Vec<f32>, Vec<f32>) =
            (0..(host * 6.0) as u64).map(|_| player.next(&piece, &controls, 0.0, host)).unzip();
        let took = began.elapsed().as_secs_f64();
        let peak = left.iter().chain(&right).fold(0.0f32, |peak, x| peak.max(x.abs()));
        let gain = 0.708 / peak.max(1e-9);
        left.iter_mut().chain(&mut right).for_each(|x| *x *= gain);
        wav::write(&folder.join(format!("{name}.wav")), host as u32, &left, &right)?;
        println!(
            "{name}: peak was {:.1} dB, took {:.0} ms, {:.1} percent of its length",
            20.0 * peak.log10(),
            took * 1e3,
            took / 6.0 * 100.0
        );
    }
    Ok(())
}

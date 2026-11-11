//! Renders the hologram (calmsynth_dsp::hologram) to WAV files in a folder: six seeds at a speed
//! of 356, the first on the grid and fully off it, some with pitches asked for, and the first
//! given at 48000 Hz. Each is six seconds, made at 44100 Hz, brought to a peak of -3 dB so that
//! they are judged at a level; and how long each took is said, against the six seconds.
//!
//! cargo run --release -p calmsynth-render --example hologram -- <folder>

use std::path::PathBuf;
use std::time::Instant;

use calmsynth_dsp::hologram::{Controls, Form, Piece, Player};
use calmsynth_render::wav;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = PathBuf::from(std::env::args().nth(1).ok_or("the folder to render into")?);
    std::fs::create_dir_all(&folder)?;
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

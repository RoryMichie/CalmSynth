//! Renders the hologram prototype (calmsynth_dsp::hologram) to WAV files in a folder: six seeds at
//! a speed of 356, the first on the grid and fully off it, and some with pitches asked for. Each is
//! six seconds at 44100 Hz, brought to a peak of -3 dB so that they are judged at a level.
//!
//! cargo run --release -p calmsynth-render --example hologram -- <folder>

use std::path::PathBuf;

use calmsynth_dsp::hologram::{Hologram, Settings};
use calmsynth_render::wav;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = PathBuf::from(std::env::args().nth(1).ok_or("the folder to render into")?);
    std::fs::create_dir_all(&folder)?;
    let seed = |seed| Settings { seed, ..Settings::default() };
    let mut takes: Vec<(String, Settings)> = (1..=6).map(|s| (format!("v6-seed-{s}"), seed(s))).collect();
    takes.push(("v6-seed-1-on-the-grid".into(), Settings { humanize: 0.0, ..seed(1) }));
    takes.push(("v6-seed-1-fully-off-the-grid".into(), Settings { humanize: 1.0, ..seed(1) }));
    for s in [1, 2] {
        takes.push((format!("v6-seed-{s}-pitches-55-110"), Settings { pitches: [55.0, 110.0, 0.0, 0.0], ..seed(s) }));
    }
    takes.push(("v6-seed-3-pitches-65-98-262".into(), Settings { pitches: [65.4, 98.0, 261.6, 0.0], ..seed(3) }));
    takes.push(("v6-seed-4-pitch-40".into(), Settings { pitches: [40.0, 0.0, 0.0, 0.0], ..seed(4) }));
    takes.push(("v6-seed-4-pitch-40-speed-1000".into(), Settings { speed: 1000.0, pitches: [40.0, 0.0, 0.0, 0.0], ..seed(4) }));
    for (name, settings) in takes {
        let hologram = Hologram::new(settings);
        let samples = (settings.rate * 6.0) as u64;
        let (mut left, mut right): (Vec<f32>, Vec<f32>) = (0..samples).map(|n| hologram.sample(n)).unzip();
        let peak = left.iter().chain(&right).fold(0.0f32, |peak, x| peak.max(x.abs()));
        let gain = 0.708 / peak.max(1e-9);
        left.iter_mut().chain(&mut right).for_each(|x| *x *= gain);
        wav::write(&folder.join(format!("{name}.wav")), settings.rate as u32, &left, &right)?;
        println!("{name}: peak was {:.1} dB", 20.0 * peak.log10());
    }
    Ok(())
}

//! Renders the hologram prototype (calmsynth_dsp::hologram) to WAV files in a folder: six seeds at
//! a speed of 356, then the first seed at other speeds and with no dynamics and no bed. Each is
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
    let mut takes: Vec<(String, Settings)> = (1..=6).map(|s| (format!("v3-seed-{s}"), seed(s))).collect();
    for speed in [60.0, 150.0, 1000.0, 3000.0] {
        takes.push((format!("v3-seed-1-speed-{speed}"), Settings { speed, ..seed(1) }));
    }
    takes.push(("v3-seed-1-flat-no-bed".into(), Settings { dynamics: 0.0, bed: 0.0, ..seed(1) }));
    takes.push(("v3-seed-1-full-dynamics".into(), Settings { dynamics: 1.0, ..seed(1) }));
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

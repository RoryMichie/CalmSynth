//! What analysing sound as it comes costs (dsp/src/resynthesis/live.rs): for each model and each
//! way of cutting the bands, the share of a core, how long a frame of 64 samples takes, the
//! latency, and the memory, over ten seconds of noise and a chord at 48 kHz. Run as
//! `cargo run --release -p calmsynth-dsp --example resynthesis_live`.

use calmsynth_dsp::resynthesis::{Layout, Live, Settings};

fn main() {
    let rate = 48_000.0;
    let mut z: u64 = 0x1234_5678;
    let sound: Vec<f32> = (0..480_000)
        .map(|n| {
            z ^= z << 13;
            z ^= z >> 7;
            z ^= z << 17;
            let t = n as f64 / rate;
            let chord: f64 = (0..20).map(|k| 0.03 * (std::f64::consts::TAU * 110.0 * f64::from(k + 1) * t).sin()).sum();
            0.1 * ((z >> 40) as f32 / (1u64 << 23) as f32 - 1.0) + chord as f32
        })
        .collect();
    let octaves = Layout::Octaves { cycles: 10.0 };
    for (name, settings) in [
        ("sines, four bands", Settings::default()),
        ("bins, four bands", Settings { bins: true, ..Settings::default() }),
        ("sines, octaves of 10 cycles", Settings { layout: octaves, ..Settings::default() }),
        ("bins, octaves of 10 cycles", Settings { bins: true, layout: octaves, ..Settings::default() }),
    ] {
        let mut live = Live::new(rate, &settings, false);
        let start = std::time::Instant::now();
        // Frames after the first five seconds, by when everything is being done.
        let mut frames = Vec::new();
        for (n, x) in sound.iter().enumerate() {
            live.hear(*x, 0.5 * *x);
            if n % 64 == 0 {
                let frame = std::time::Instant::now();
                live.advance();
                if n > sound.len() / 2 {
                    frames.push(frame.elapsed().as_secs_f64() * 1e6);
                }
            }
        }
        let took = start.elapsed().as_secs_f64();
        frames.sort_by(f64::total_cmp);
        let at = |share: f64| frames[((frames.len() - 1) as f64 * share) as usize];
        let late = Live::latency(rate, &settings);
        println!(
            "{name}: {:.1} percent of a core; a frame {:.0} us at the median, {:.0} at 99 percent, {:.0} at 99.9; \
             {late} samples late, {:.0} ms; {:.1} MB",
            100.0 * took * rate / sound.len() as f64,
            at(0.5),
            at(0.99),
            at(0.999),
            1000.0 * late as f64 / rate,
            Live::memory(rate, &settings) as f64 / 1e6,
        );
    }
}

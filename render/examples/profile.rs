//! Plays a patch file for ten seconds with every voice held, for a profiler to watch, and prints
//! the mean share of each block's real time it took.
//!
//! Built with symbols, and profiled by VTune's command line, whose reports are plain text:
//!
//! ```text
//! $env:CARGO_PROFILE_RELEASE_DEBUG = "true"
//! cargo build --release -p calmsynth-render --example profile
//! vtune -collect hotspots -knob sampling-mode=sw -result-dir <dir> -- target\release\examples\profile.exe "patches\stress\unison wall.calmsynth"
//! vtune -report hotspots -r <dir> -format csv -csv-delimiter tab -column "CPU Time:Self"
//! vtune -report hotspots -r <dir> -source-object "function=<name>" -format csv -csv-delimiter tab
//! vtune -report callstacks -r <dir> -format csv -csv-delimiter tab
//! ```
//!
//! The mean counts every slow block the system caused, so it runs above the benchmarks' median;
//! compare with the stress benchmark for figures.

use calmsynth_engine::{Engine, EngineConfig, Event, Planner, Played};

fn main() {
    let path = std::env::args().nth(1).expect("the path of a .calmsynth file");
    let text = std::fs::read_to_string(path).expect("a readable file");
    let saved = calmsynth_patchfile::from_text(&text).expect("a patch file");
    let patch = calmsynth_patchfile::load(&saved).expect("a patch that loads");
    let mut engine = Engine::new();
    engine.install(Planner::new(EngineConfig { sample_rate: 48_000.0 }).plan(&patch));
    let (mut left, mut right) = (vec![0.0f32; 64], vec![0.0f32; 64]);
    let chord: Vec<Event> = (0..patch.voices() as u8)
        .map(|n| Event {
            at: 0,
            played: Played::Pressed {
                key: 24 + n,
                velocity: 0.8,
            },
        })
        .collect();
    engine.process(&chord, &mut left, &mut right);
    let start = std::time::Instant::now();
    let mut blocks = 0u64;
    while start.elapsed().as_secs_f64() < 10.0 {
        engine.process(&[], std::hint::black_box(&mut left), std::hint::black_box(&mut right));
        blocks += 1;
    }
    let real = blocks as f64 * 64.0 / 48_000.0;
    println!("{blocks} blocks, a mean of {:.1} percent", 100.0 * 10.0 / real);
}

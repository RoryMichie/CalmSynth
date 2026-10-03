//! How long a block takes with the voices split among tasks run side by side.
//!
//! cargo bench -p calmsynth-render --bench threads
//!
//! The stress patches, from patches/stress, each played with every voice held, on a pool of
//! threads kept running and spinning while they wait, as a host's audio workers are; the thread
//! that asks takes tasks as well. Blocks of 64 samples at 48 kHz; the median, 99th percentile,
//! and worst block as a share of the block's real time.

use std::hint::black_box;
use std::time::{Duration, Instant};

use calmsynth_engine::{Engine, EngineConfig, Event, Planner, Played};

mod pool;
use pool::Pool;

const RATE: f64 = 48_000.0;
const BLOCK: usize = 64;
const WARM_UP: usize = 300;
const MEASURED: usize = 2000;

fn share(time: Duration) -> f64 {
    100.0 * time.as_secs_f64() / (BLOCK as f64 / RATE)
}

fn measure(patch: &calmsynth_engine::Document, tasks: usize, pool: &Pool) -> (f64, f64, f64) {
    let config = EngineConfig { sample_rate: RATE };
    let mut engine = Engine::new();
    engine.install(Planner::with_tasks(config, tasks).plan(patch));
    let (mut left, mut right) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let chord: Vec<Event> = (0..patch.voices() as u8)
        .map(|n| Event {
            at: 0,
            played: Played::Pressed {
                key: 24 + n,
                velocity: 0.8,
            },
        })
        .collect();
    engine.process_with(&chord, &mut left, &mut right, pool);
    for _ in 0..WARM_UP {
        engine.process_with(&[], &mut left, &mut right, pool);
    }
    let mut times: Vec<Duration> = (0..MEASURED)
        .map(|_| {
            let start = Instant::now();
            engine.process_with(&[], black_box(&mut left), black_box(&mut right), pool);
            start.elapsed()
        })
        .collect();
    times.sort_unstable();
    (
        share(times[MEASURED / 2]),
        share(times[MEASURED * 99 / 100]),
        share(times[MEASURED - 1]),
    )
}

fn main() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the workspace")
        .join("patches")
        .join("stress");
    println!(
        "Blocks of {BLOCK} samples at {RATE} Hz, every voice held; median, 99th percentile, and \
         worst block, as shares of the block's real time."
    );
    let names = [
        "unison wall",
        "fm ring",
        "ladder stack",
        "modulation tower",
        "sprawl",
        "extreme values",
    ];
    for name in names {
        let text = std::fs::read_to_string(folder.join(format!("{name}.calmsynth")))
            .expect("the stress patch; run the stress bench to write it");
        let saved = calmsynth_patchfile::from_text(&text).expect("a patch file");
        let patch = calmsynth_patchfile::load(&saved).expect("a patch that loads");
        println!();
        println!("{name}, {} voices:", patch.voices());
        for tasks in [1, 2, 4, 8, 12] {
            let pool = Pool::new(tasks - 1);
            let (median, p99, worst) = measure(&patch, tasks, &pool);
            println!(
                "{tasks} tasks: median {median:.1} percent, 99th percentile {p99:.1}, worst {worst:.1}."
            );
        }
    }
}

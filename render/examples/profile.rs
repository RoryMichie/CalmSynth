//! Plays a patch file for ten seconds with every voice held, for a profiler to watch, and prints
//! the mean share of each block's real time it took, with the median, the 99th percentile, and
//! the worst, and what the first block cost, the one in which every voice's note begins: a
//! string fits its allpasses then, and a chord's worth of fitting at once is what a glitch is
//! made of. A second argument, a number, splits the voices among so many tasks on a pool of
//! spinning threads, as the plugin does on the host's; without it everything runs on the one
//! thread, which is what a profiler wants. A third argument, `run`, plays a run of short notes in
//! place of the held chord, a key pressed every block and let go eight blocks on, so that voices
//! begin and end all the while: for what a note's start and a voice's end cost, which the held
//! chord never shows.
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

use calmsynth_engine::{Engine, EngineConfig, Event, Parallel, Planner, Played, Serial};

#[path = "../benches/pool.rs"]
mod pool;

/// Numbers too small to be normal taken as nothing while it lives, as the plugin has them on
/// its audio thread and in its tasks.
struct FlushDenormals(u32);

impl FlushDenormals {
    #[allow(deprecated)]
    fn new() -> Self {
        // SAFETY: reads and sets the SSE control register only; bits 15 and 6 are flush to zero
        // and denormals are zero.
        let before = unsafe { std::arch::x86_64::_mm_getcsr() };
        unsafe { std::arch::x86_64::_mm_setcsr(before | 0x8040) };
        Self(before)
    }
}

impl Drop for FlushDenormals {
    #[allow(deprecated)]
    fn drop(&mut self) {
        // SAFETY: puts back what `new` read.
        unsafe { std::arch::x86_64::_mm_setcsr(self.0) };
    }
}

fn main() {
    let _flushed = FlushDenormals::new();
    let path = std::env::args().nth(1).expect("the path of a .calmsynth file");
    let tasks: usize = std::env::args()
        .nth(2)
        .map(|tasks| tasks.parse().expect("a number of tasks"))
        .unwrap_or(1);
    let run = std::env::args().nth(3).is_some_and(|mode| mode == "run");
    let text = std::fs::read_to_string(path).expect("a readable file");
    let saved = calmsynth_patchfile::from_text(&text).expect("a patch file");
    let patch = calmsynth_patchfile::load(&saved).expect("a patch that loads");
    let pool;
    let parallel: &dyn Parallel = if tasks > 1 {
        pool = pool::Pool::new(tasks - 1);
        &pool
    } else {
        &Serial
    };
    let mut engine = Engine::new();
    engine.install(Planner::with_tasks(EngineConfig { sample_rate: 48_000.0 }, tasks).plan(&patch));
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
    let block_seconds = 64.0 / 48_000.0;
    let first = std::time::Instant::now();
    engine.process_with(&chord, &mut left, &mut right, parallel);
    let first = first.elapsed().as_secs_f64();
    let start = std::time::Instant::now();
    let mut times = Vec::with_capacity(4_000_000);
    let mut block_number = 0u64;
    while start.elapsed().as_secs_f64() < 10.0 {
        let mut events = Vec::new();
        if run {
            let key = |n: u64| 36 + (n * 7 % 48) as u8;
            events.push(Event {
                at: 0,
                played: Played::Pressed {
                    key: key(block_number),
                    velocity: 0.7,
                },
            });
            if block_number >= 8 {
                events.push(Event {
                    at: 0,
                    played: Played::Released {
                        key: key(block_number - 8),
                    },
                });
            }
        }
        block_number += 1;
        let began = std::time::Instant::now();
        engine.process_with(
            &events,
            std::hint::black_box(&mut left),
            std::hint::black_box(&mut right),
            parallel,
        );
        times.push(began.elapsed().as_secs_f64());
    }
    let blocks = times.len();
    let real = blocks as f64 * block_seconds;
    times.sort_by(f64::total_cmp);
    let percent = |seconds: f64| 100.0 * seconds / block_seconds;
    println!(
        "{blocks} blocks on {tasks} task(s), a mean of {:.1} percent; median {:.1}, 99th percentile {:.1}, worst {:.1}",
        100.0 * 10.0 / real,
        percent(times[blocks / 2]),
        percent(times[blocks * 99 / 100]),
        percent(times[blocks - 1]),
    );
    println!(
        "the first block, with {} notes beginning: {:.0} microseconds, {:.0} percent",
        chord.len(),
        first * 1e6,
        percent(first)
    );
}

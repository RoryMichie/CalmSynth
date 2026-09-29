//! How long a block takes with the voices split among tasks run side by side.
//!
//! cargo bench -p calmsynth-render --bench threads
//!
//! The stress patches, from patches/stress, each played with every voice held, on a pool of
//! threads kept running and spinning while they wait, as a host's audio workers are; the thread
//! that asks takes tasks as well. Blocks of 64 samples at 48 kHz; the median, 99th percentile,
//! and worst block as a share of the block's real time.

use std::hint::black_box;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use calmsynth_engine::{Engine, EngineConfig, Event, Parallel, Planner, Played, Shard};

const RATE: f64 = 48_000.0;
const BLOCK: usize = 64;
const WARM_UP: usize = 300;
const MEASURED: usize = 2000;

/// What the pool is asked to do: the shards, and the work.
struct Job {
    shards: *mut Shard,
    count: usize,
    work: *const (dyn Fn(&mut Shard) + Sync),
}

struct Shared {
    /// The job of the present call, or null between calls.
    job: AtomicPtr<Job>,
    /// The next shard not yet taken, and how many have been done.
    next: AtomicUsize,
    done: AtomicUsize,
    /// How many workers may be looking at a job; a worker counts itself in before it looks.
    looking: AtomicUsize,
    stopping: AtomicBool,
}

impl Shared {
    /// Takes shards and works them until none is left.
    fn help(&self, job: &Job) {
        loop {
            let index = self.next.fetch_add(1, Ordering::AcqRel);
            if index >= job.count {
                return;
            }
            // SAFETY: each index is taken by one thread only, and `each` does not return until
            // every shard is done, so the pointers outlive their use and no shard is shared.
            unsafe { (*job.work)(&mut *job.shards.add(index)) };
            self.done.fetch_add(1, Ordering::AcqRel);
        }
    }
}

/// Threads that spin waiting for work.
struct Pool {
    shared: Arc<Shared>,
    workers: Vec<JoinHandle<()>>,
}

// SAFETY: the raw pointers in a job are only followed while `each` waits.
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

impl Pool {
    fn new(threads: usize) -> Self {
        let shared = Arc::new(Shared {
            job: AtomicPtr::new(std::ptr::null_mut()),
            next: AtomicUsize::new(0),
            done: AtomicUsize::new(0),
            looking: AtomicUsize::new(0),
            stopping: AtomicBool::new(false),
        });
        let workers = (0..threads)
            .map(|_| {
                let shared = Arc::clone(&shared);
                std::thread::spawn(move || {
                    while !shared.stopping.load(Ordering::SeqCst) {
                        shared.looking.fetch_add(1, Ordering::SeqCst);
                        let job = shared.job.load(Ordering::SeqCst);
                        if !job.is_null() {
                            // SAFETY: `each` withdraws the job and then waits until no worker
                            // is looking, so a job seen here outlives this use of it.
                            shared.help(unsafe { &*job });
                        }
                        shared.looking.fetch_sub(1, Ordering::SeqCst);
                        if job.is_null() {
                            std::hint::spin_loop();
                        }
                    }
                })
            })
            .collect();
        Self { shared, workers }
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.shared.stopping.store(true, Ordering::Release);
        for worker in self.workers.drain(..) {
            worker.join().expect("a worker ends cleanly");
        }
    }
}

impl Parallel for Pool {
    fn each(&self, shards: &mut [Shard], work: &(dyn Fn(&mut Shard) + Sync)) {
        // SAFETY: the lifetime is only erased for the job's pointer, which is withdrawn before
        // this returns.
        let work: &'static (dyn Fn(&mut Shard) + Sync) = unsafe { std::mem::transmute(work) };
        let mut job = Job {
            shards: shards.as_mut_ptr(),
            count: shards.len(),
            work,
        };
        self.shared.next.store(0, Ordering::Release);
        self.shared.done.store(0, Ordering::Release);
        self.shared.job.store(&mut job, Ordering::SeqCst);
        self.shared.help(&job);
        while self.shared.done.load(Ordering::Acquire) < job.count {
            std::hint::spin_loop();
        }
        self.shared.job.store(std::ptr::null_mut(), Ordering::SeqCst);
        // A worker that saw the job before it was withdrawn may still be looking at it.
        while self.shared.looking.load(Ordering::SeqCst) > 0 {
            std::hint::spin_loop();
        }
    }
}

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

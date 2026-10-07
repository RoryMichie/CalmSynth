//! Threads that spin waiting for work, as a host's audio workers do: the pool the threads bench
//! and the profile example run a plan's shards on. Each file that uses it says `mod pool;` or
//! names this file by its path, as an example must.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};
use std::thread::JoinHandle;

use calmsynth_engine::{Parallel, Shard};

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
pub struct Pool {
    shared: Arc<Shared>,
    workers: Vec<JoinHandle<()>>,
}

// SAFETY: the raw pointers in a job are only followed while `each` waits.
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

impl Pool {
    /// So many threads, besides the one that asks.
    pub fn new(threads: usize) -> Self {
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
                        // Wait for a job with a plain read before counting in: a worker
                        // counted in while it spins on nothing keeps `looking` above 0 nearly
                        // always among eight, and `each` waited on that for up to 50 ms.
                        if shared.job.load(Ordering::Relaxed).is_null() {
                            std::hint::spin_loop();
                            continue;
                        }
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

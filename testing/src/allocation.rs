//! FOR TESTS ONLY. An allocator that counts what each thread asks of it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

thread_local! {
    static COUNTED: Cell<Counted> = const { Cell::new(Counted { allocations: 0, frees: 0, bytes: 0 }) };
}

/// What a thread has asked of the allocator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counted {
    pub allocations: usize,
    pub frees: usize,
    /// The bytes asked for, whether or not they were freed afterwards.
    pub bytes: usize,
}

impl Counted {
    pub const NOTHING: Self = Self {
        allocations: 0,
        frees: 0,
        bytes: 0,
    };
}

fn count(allocations: usize, frees: usize, bytes: usize) {
    // A thread that is being torn down has no counter any more, and nothing to report to.
    let _ = COUNTED.try_with(|counted| {
        let so_far = counted.get();
        counted.set(Counted {
            allocations: so_far.allocations + allocations,
            frees: so_far.frees + frees,
            bytes: so_far.bytes + bytes,
        });
    });
}

// SAFETY: every request is passed to the system allocator unchanged. Counting touches only a
// thread-local cell that is initialised at compile time, so it neither allocates nor re-enters.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(1, 0, layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count(1, 0, layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        count(0, 1, 0);
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count(1, 1, size);
        unsafe { System.realloc(pointer, layout, size) }
    }
}

/// Runs `work` and reports what it asked of the allocator on this thread.
pub fn measure<R>(work: impl FnOnce() -> R) -> (R, Counted) {
    let before = COUNTED.get();
    let result = work();
    let after = COUNTED.get();
    let counted = Counted {
        allocations: after.allocations - before.allocations,
        frees: after.frees - before.frees,
        bytes: after.bytes - before.bytes,
    };
    (result, counted)
}

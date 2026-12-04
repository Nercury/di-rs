//! The counting allocator: the only `unsafe` in this build.
//!
//! `GlobalAlloc` is an unsafe trait, so counting allocations means implementing it. Every method
//! forwards to `System` unchanged. Counting is switched on only around the code whose
//! allocations are being counted: the three atomic updates per allocation and free cost about
//! 10 ns on this machine, half of what the allocation itself costs, and would otherwise be part
//! of every timing. Switched off, each call adds one relaxed load.
//!
//! The harness is one thread, so the difference between two snapshots is exact.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

static COUNTING: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static REALLOCS: AtomicUsize = AtomicUsize::new(0);
static FREES: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

pub struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Relaxed) {
            ALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(layout.size(), Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Relaxed) {
            ALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(layout.size(), Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if COUNTING.load(Relaxed) {
            REALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(new_size.saturating_sub(layout.size()), Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if COUNTING.load(Relaxed) {
            FREES.fetch_add(1, Relaxed);
        }
        unsafe { System.dealloc(ptr, layout) }
    }
}

/// Allocator activity while counting was on. `bytes` is what was requested: the size of every
/// allocation plus the growth of every reallocation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Counts {
    pub allocs: usize,
    pub reallocs: usize,
    pub frees: usize,
    pub bytes: usize,
}

impl Counts {
    /// Allocations and reallocations together, which is what a `RESULT` line reports.
    pub fn events(&self) -> usize {
        self.allocs + self.reallocs
    }
}

/// Runs `f` with counting switched on and returns what it did to the allocator.
pub fn count<R>(f: impl FnOnce() -> R) -> (R, Counts) {
    let before = [ALLOCS.load(Relaxed), REALLOCS.load(Relaxed), FREES.load(Relaxed), BYTES.load(Relaxed)];
    COUNTING.store(true, Relaxed);
    let result = f();
    COUNTING.store(false, Relaxed);
    let counts = Counts {
        allocs: ALLOCS.load(Relaxed) - before[0],
        reallocs: REALLOCS.load(Relaxed) - before[1],
        frees: FREES.load(Relaxed) - before[2],
        bytes: BYTES.load(Relaxed) - before[3],
    };
    (result, counts)
}

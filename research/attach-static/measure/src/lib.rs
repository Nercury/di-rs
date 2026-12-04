//! Allocation counting for the measurement harness (`src/main.rs`) and for the checks of the `app`
//! crate that claim "allocates nothing" or "leaks nothing".
//!
//! Linking this crate installs a counting `#[global_allocator]`. It forwards every call to the
//! system allocator unchanged and bumps relaxed atomic counters. `GlobalAlloc` is an unsafe trait,
//! so this module is the one place in the workspace that contains `unsafe`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static FREES: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(layout.size(), Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(layout.size(), Relaxed);
        unsafe { System.alloc_zeroed(layout) }
    }

    // A growing reallocation counts as one more allocation of the added bytes.
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(new_size.saturating_sub(layout.size()), Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        FREES.fetch_add(1, Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Allocator activity since the start of the process, or between two snapshots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    /// Calls to `alloc`, `alloc_zeroed` and `realloc`.
    pub allocs: usize,
    /// Bytes requested by those calls (for `realloc`, the growth).
    pub bytes: usize,
    /// Calls to `dealloc`.
    pub frees: usize,
}

pub fn snapshot() -> Counts {
    Counts { allocs: ALLOCS.load(Relaxed), bytes: BYTES.load(Relaxed), frees: FREES.load(Relaxed) }
}

/// Runs `f` and returns its result with the allocator activity it caused on this thread, provided
/// no other thread allocates meanwhile.
pub fn count<R>(f: impl FnOnce() -> R) -> (R, Counts) {
    let before = snapshot();
    let result = f();
    let after = snapshot();
    let counts = Counts {
        allocs: after.allocs - before.allocs,
        bytes: after.bytes - before.bytes,
        frees: after.frees - before.frees,
    };
    (result, counts)
}

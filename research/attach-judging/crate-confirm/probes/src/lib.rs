//! Shared by the probes of the confirmation round: an allocator that counts, written here and
//! not taken from the earlier audits, so that their counts are checked by other code.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// How many request sizes of one counted region are kept.
const KEPT: usize = 64;

static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static REALLOCS: AtomicUsize = AtomicUsize::new(0);
static FREES: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
static FREED_BYTES: AtomicUsize = AtomicUsize::new(0);
static SIZES: [AtomicUsize; KEPT] = [const { AtomicUsize::new(0) }; KEPT];

/// The system allocator, counted. A binary installs it with `#[global_allocator]`.
pub struct Counting;

// SAFETY: every call is passed on to `System` unchanged; the counters are atomics.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let index = ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(layout.size(), Relaxed);
        SIZES[index % KEPT].store(layout.size(), Relaxed);
        // SAFETY: the caller's contract is the one of `System.alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let index = ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(layout.size(), Relaxed);
        SIZES[index % KEPT].store(layout.size(), Relaxed);
        // SAFETY: as above.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        FREES.fetch_add(1, Relaxed);
        FREED_BYTES.fetch_add(layout.size(), Relaxed);
        // SAFETY: as above.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        REALLOCS.fetch_add(1, Relaxed);
        // A block that grows is counted with what it grew by, as the earlier audits count it.
        BYTES.fetch_add(new_size.saturating_sub(layout.size()), Relaxed);
        // SAFETY: as above.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

/// What a region of code asked of the allocator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Counts {
    /// Calls of `alloc`.
    pub allocs: usize,
    /// Calls of `realloc`.
    pub reallocs: usize,
    /// Calls of `dealloc`.
    pub frees: usize,
    /// Bytes asked for: every `alloc`, and what a `realloc` grew a block by.
    pub bytes: usize,
    /// Bytes of the blocks that were freed.
    pub freed_bytes: usize,
    /// The sizes of the first allocations, in order.
    pub sizes: Vec<usize>,
}

impl Counts {
    /// Allocations as the docs of the crate count them: calls of `alloc` and of `realloc`.
    pub fn events(&self) -> usize {
        self.allocs + self.reallocs
    }
}

fn now() -> [usize; 5] {
    [ALLOCS.load(Relaxed), REALLOCS.load(Relaxed), FREES.load(Relaxed), BYTES.load(Relaxed), FREED_BYTES.load(Relaxed)]
}

/// Runs `f` and returns what it asked of the allocator. Single-threaded use only.
pub fn counted<R>(f: impl FnOnce() -> R) -> (R, Counts) {
    let before = now();
    let result = f();
    let after = now();
    let allocs = after[0] - before[0];
    // Read before anything here allocates: the vector below is allocated after the region.
    let mut kept = [0usize; KEPT];
    for (index, slot) in kept.iter_mut().enumerate().take(allocs.min(KEPT)) {
        *slot = SIZES[(before[0] + index) % KEPT].load(Relaxed);
    }
    let counts = Counts {
        allocs,
        reallocs: after[1] - before[1],
        frees: after[2] - before[2],
        bytes: after[3] - before[3],
        freed_bytes: after[4] - before[4],
        sizes: kept[..allocs.min(KEPT)].to_vec(),
    };
    (result, counts)
}

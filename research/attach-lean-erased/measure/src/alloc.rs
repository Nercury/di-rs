//! A global allocator that counts on demand. A binary installs it with
//! `#[global_allocator] static ALLOCATOR: Counting = Counting;` and brackets the code under
//! measurement with [`count`]. Outside [`count`] every call costs one relaxed load on top of the
//! system allocator, so timed loops run in the same binary without paying for the counters.
//!
//! The counters are process-wide: counts are exact only while one thread allocates, and [`count`]
//! does not nest.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

static COUNTING: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static REALLOCS: AtomicUsize = AtomicUsize::new(0);
static FREES: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
/// The sizes of the first allocations made while counting, in order.
static SIZES: [AtomicUsize; LOGGED] = [const { AtomicUsize::new(0) }; LOGGED];
const LOGGED: usize = 32;

fn allocated(size: usize) {
    let index = ALLOCS.fetch_add(1, Relaxed);
    BYTES.fetch_add(size, Relaxed);
    if let Some(slot) = SIZES.get(index) {
        slot.store(size, Relaxed);
    }
}

/// Forwards every call to [`System`] unchanged; counts it while [`count`] is running.
pub struct Counting;

// `GlobalAlloc` is an unsafe trait, so counting allocations means implementing it. Each method
// passes its arguments to the system allocator exactly as it received them.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Relaxed) {
            allocated(layout.size());
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Relaxed) {
            allocated(layout.size());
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

/// Allocator calls made while a closure ran.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Calls to `alloc` and `alloc_zeroed`.
    pub allocs: usize,
    /// Calls to `realloc`.
    pub reallocs: usize,
    /// Calls to `dealloc`.
    pub frees: usize,
    /// Bytes requested by `alloc` and `alloc_zeroed`, plus the growth requested by `realloc`.
    pub bytes: usize,
    /// The sizes of the first 32 allocations, in the order they were made.
    pub sizes: Vec<usize>,
}

/// Runs `f` and returns its result with the allocator calls it made. Reports zeros when the
/// binary did not install [`Counting`] as its global allocator.
pub fn count<R>(f: impl FnOnce() -> R) -> (R, Counts) {
    for counter in [&ALLOCS, &REALLOCS, &FREES, &BYTES] {
        counter.store(0, Relaxed);
    }
    COUNTING.store(true, Relaxed);
    let result = f();
    COUNTING.store(false, Relaxed);
    let allocs = ALLOCS.load(Relaxed);
    let sizes = SIZES.iter().take(allocs).map(|size| size.load(Relaxed)).collect();
    let counts = Counts {
        allocs,
        reallocs: REALLOCS.load(Relaxed),
        frees: FREES.load(Relaxed),
        bytes: BYTES.load(Relaxed),
        sizes,
    };
    (result, counts)
}

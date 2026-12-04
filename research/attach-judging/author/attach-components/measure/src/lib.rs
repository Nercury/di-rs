//! The counting allocator of this build, and the only `unsafe` in it.
//!
//! Linking this crate installs [`Counting`] as the global allocator: it forwards every call to the
//! system allocator and, while counting is switched on, bumps counters. [`counted`] switches it
//! on around the code it measures. The `measure` binary uses that for its allocation counts, and
//! the `app` for the checks that claim "no allocation".
//!
//! Outside [`counted`] an allocator call pays one load and a branch for the switch. Timed code
//! runs that way: the counters are atomics, and updating three of them per allocate-and-free
//! pair would otherwise be part of every timing in proportion to its allocations.
//!
//! The counters are process-wide, so a reading is exact only while one thread allocates.

#![deny(unsafe_code)]

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

static COUNTING: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static FREES: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

// `GlobalAlloc` is an unsafe trait, so counting allocations means implementing it. Every method
// forwards its arguments to `System` unchanged.
#[allow(unsafe_code)]
mod counting {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::Ordering::Relaxed;

    use super::{ALLOCS, BYTES, COUNTING, FREES};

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

        // A growing buffer counts as one more allocation of the bytes it grew by.
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            if COUNTING.load(Relaxed) {
                ALLOCS.fetch_add(1, Relaxed);
                FREES.fetch_add(1, Relaxed);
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
}

pub use counting::Counting;

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Allocator activity while counting was on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub allocs: usize,
    pub frees: usize,
    pub bytes: usize,
}

fn snapshot() -> Counts {
    Counts { allocs: ALLOCS.load(Relaxed), frees: FREES.load(Relaxed), bytes: BYTES.load(Relaxed) }
}

/// Runs `f` with counting switched on and returns its result with the allocator activity it
/// caused.
pub fn counted<R>(f: impl FnOnce() -> R) -> (R, Counts) {
    let before = snapshot();
    let was_on = COUNTING.swap(true, Relaxed);
    let result = std::hint::black_box(f());
    COUNTING.store(was_on, Relaxed);
    let now = snapshot();
    (
        result,
        Counts { allocs: now.allocs - before.allocs, frees: now.frees - before.frees, bytes: now.bytes - before.bytes },
    )
}

/// Leaves counting switched on for the rest of the process, so that timed code pays for the
/// counters too. For measuring what they cost.
pub fn count_always() {
    COUNTING.store(true, Relaxed);
}

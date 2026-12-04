//! Create+drop and use on 1, 2, 4 and 8 threads: what sharing one locked registry costs.
//! A port of `../final-evolution/bench/src/bin/threads.rs` to the `di` crate.
//!
//! Flavours (each `ns` is per iteration, per thread):
//!
//! - `alloc`: one allocation of the size of the node of a job and its free, nothing else: what
//!   the machine and the allocator do to N threads that share nothing.
//! - `shared`: ONE registry, shared by all threads by reference.
//! - `private`: a registry per thread, built on that thread. This is the control.
//! - `shared+`: the one shared registry again, with as many unused registries kept alive as
//!   `private` has threads, built on the main thread (the control of the earlier audit).
//! - `warmed`: the one shared registry again, after every thread built a registry of its own on
//!   its own thread and kept it, unused: the allocations of `private` with the sharing of
//!   `shared`.
//! - `far`: the one shared registry again, built between two walls of blocks that stay
//!   allocated, so that no block a thread allocates later lies next to a block of the registry.
//!
//! `shared` and `private` differ in more than the sharing: where the blocks of the registry lie
//! in the heap, next to which other blocks, and what each thread allocated before its loop.
//! The other three flavours take these apart. The feature `lines` does it from the other side:
//! built with it (`--features lines`, into a target directory of its own), every allocation of
//! the program is a multiple of 64 bytes aligned to 64, so that no two blocks share a cache
//! line, whoever allocated them.
//!
//! Workloads: `job` is a parent with one 8-byte child and two hooks; `m4` is the editor scenario
//! with its four mods.
//!
//! Every thread runs the same loop behind a barrier. A run gives one time per thread; a row
//! reports, for the run whose median thread was fastest out of `RUNS`, that median and the
//! slowest thread.
//!
//! Started without arguments, the program takes the larger group of equally fast logical
//! processors (the compact cores on the machine this was written on), picks every second of them
//! so that no two threads share a core, and runs the rows for N threads in other processes
//! pinned to exactly N of those, `PROCESSES` times. `--here N` runs the rows for N threads in
//! this process, unpinned. `--fast` takes the smaller group instead (the four fast cores: at
//! most four threads). `--rows TEXT` runs only the rows whose name contains TEXT, `--threads N`
//! only that number of threads.
//!
//! `target/release/threads.exe [--iterations I] [--fast] [--rows TEXT] [--threads N]`, on a
//! quiet machine.

use std::hint::black_box;

use threads::{alloc_only, job, pin, scenario, timed};

/// Every block on cache lines of its own.
#[cfg(feature = "lines")]
mod lines {
    use std::alloc::{GlobalAlloc, Layout, System};

    pub struct Lines;

    fn whole_lines(layout: Layout) -> Layout {
        let size = layout.size().max(1).next_multiple_of(64);
        Layout::from_size_align(size, layout.align().max(64)).expect("a layout of whole cache lines")
    }

    unsafe impl GlobalAlloc for Lines {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            unsafe { System.alloc(whole_lines(layout)) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, whole_lines(layout)) }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            unsafe {
                let new_layout = Layout::from_size_align_unchecked(new_size, layout.align());
                let new = self.alloc(new_layout);
                if !new.is_null() {
                    std::ptr::copy_nonoverlapping(ptr, new, layout.size().min(new_size));
                    self.dealloc(ptr, layout);
                }
                new
            }
        }
    }

    #[global_allocator]
    static ALLOCATOR: Lines = Lines;
}

const RUNS: usize = 9;
const PROCESSES: usize = 3;
const ALLOCATOR: &str =
    if cfg!(feature = "lines") { "every block on cache lines of its own" } else { "the system heap" };

/// What `--rows` selects.
struct Rows(Option<String>);

impl Rows {
    fn report(&self, flavour: &str, row: &str, threads: usize, iterations: u32, work: impl Fn(u32) -> u64 + Sync) {
        if self.0.as_ref().is_some_and(|wanted| !row.contains(wanted.as_str())) {
            return;
        }
        let mut best = (f64::MAX, f64::MAX);
        for _ in 0..RUNS {
            let times = timed(threads, iterations, &work);
            // The lower median: with two threads, the faster one.
            let run = (times[(times.len() - 1) / 2], times[times.len() - 1]);
            if run.0 < best.0 {
                best = run;
            }
        }
        println!("THREADS {flavour:<8} {row:<16} threads={threads} ns_median={:.1} ns_slowest={:.1}", best.0, best.1);
    }
}

/// Blocks of every small size, kept allocated: a wall in every size class of the heap.
fn wall() -> Vec<Vec<u8>> {
    (8..=512usize).step_by(8).flat_map(|size| (0..512).map(move |_| Vec::with_capacity(black_box(size)))).collect()
}

fn rows(only: &Rows, threads: usize, iterations: u32) {
    println!(
        "THREADS multiplication step where this process runs: {:.2} ns; allocator: {ALLOCATOR}",
        pin::multiplication_step()
    );
    only.report("alloc", "alloc+free", threads, iterations, alloc_only);

    let shared = job::registry();
    only.report("shared", "job create+drop", threads, iterations, |n| job::create_drop(&shared, n));
    only.report("private", "job create+drop", threads, iterations, |n| job::create_drop(&job::registry(), n));
    only.report("shared", "job emit x2", threads, iterations, |n| job::emit(&shared, n));
    only.report("private", "job emit x2", threads, iterations, |n| job::emit(&job::registry(), n));

    let fewer = iterations / 2;
    let shared = scenario::registry();
    only.report("shared", "m4 create+drop", threads, fewer, |n| scenario::create_drop(&shared, n));
    only.report("private", "m4 create+drop", threads, fewer, |n| scenario::create_drop(&scenario::registry(), n));
    let kept_alive: Vec<_> = (0..threads).map(|_| scenario::registry()).collect();
    only.report("shared+", "m4 create+drop", threads, fewer, |n| scenario::create_drop(&shared, n));
    drop(kept_alive);
    only.report("warmed", "m4 create+drop", threads, fewer, |n| {
        let unused = scenario::registry();
        let sum = scenario::create_drop(&shared, n);
        drop(unused);
        sum
    });
    {
        let before = wall();
        let far = scenario::registry();
        let after = wall();
        only.report("far", "m4 create+drop", threads, fewer, |n| scenario::create_drop(&far, n));
        drop((before, after));
    }
    only.report("shared", "m4 resize+render", threads, fewer, |n| scenario::resize_render(&shared, n));
    only.report("private", "m4 resize+render", threads, fewer, |n| scenario::resize_render(&scenario::registry(), n));
}

fn main() {
    pin::calibrate_if_asked();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| args.iter().position(|arg| arg == name).and_then(|at| args.get(at + 1)).cloned();
    let iterations: u32 = value("--iterations").and_then(|text| text.parse().ok()).unwrap_or(2_000_000);
    let only = Rows(value("--rows"));
    if let Some(threads) = value("--here").and_then(|text| text.parse().ok()) {
        rows(&only, threads, iterations);
        return;
    }

    let (fast, slower, fastest) = pin::processors();
    println!(
        "THREADS processors by multiplication step: {} fast {fast:?}, {} slower {slower:?}; fastest step {fastest:.2} ns",
        fast.len(),
        slower.len()
    );
    // One logical processor per core, from the larger group, so that eight threads fit on cores
    // of one kind; with `--fast`, from the group of the fastest ones.
    let want_fast = args.iter().any(|arg| arg == "--fast");
    let group = if want_fast || slower.len() < fast.len() { &fast } else { &slower };
    let cores: Vec<usize> = group.iter().copied().step_by(2).collect();
    let wanted: Option<usize> = value("--threads").and_then(|text| text.parse().ok());
    // Rows that allocate are slower in some processes than in others of the same executable (the
    // state of the system heap), so every thread count is measured in `PROCESSES` processes.
    // `../tools/threads.py` takes the fastest of them.
    for threads in [1usize, 2, 4, 8] {
        if wanted.is_some_and(|wanted| wanted != threads) {
            continue;
        }
        if threads > cores.len() {
            println!("THREADS --- {threads} thread(s): skipped, the group has {} cores", cores.len());
            continue;
        }
        let chosen = &cores[..threads];
        let mask = pin::mask(chosen);
        for process in 1..=PROCESSES {
            println!(
                "THREADS --- {threads} thread(s), pinned to processors {chosen:?} (mask {mask}), process {process}"
            );
            let mut again = pin::again(&["/high", "/affinity", &mask]);
            again.args(["--here", &threads.to_string(), "--iterations", &iterations.to_string()]);
            if let Some(rows) = &only.0 {
                again.args(["--rows", rows]);
            }
            let status = again.status().expect("cmd starts");
            assert!(status.success());
        }
    }
}

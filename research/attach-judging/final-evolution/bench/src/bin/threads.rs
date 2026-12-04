//! Create+drop and use on 1, 2, 4 and 8 threads: what sharing one locked registry costs.
//!
//! Flavours (each `ns` is per iteration, per thread):
//!
//! - `alloc`: one allocation of the job's node size and its free, nothing else.
//! - `step1`: the unchanged di. Its registry cannot be shared, so every thread builds its own.
//!   This is the control: what the machine and the allocator do to N threads that share nothing.
//! - `islands`: di-islands, ONE registry shared by all threads by reference.
//! - `modes-isl`, `modes-send`: di-modes in `Islands` and in `Sendable` mode, one shared registry.
//! - `isl-private`, `isl-shared+`: two controls for the scenario row, explained where they run.
//!
//! Workloads: `job` is a parent with one 8-byte child and two hooks; `m4` is the editor scenario
//! of research/attach with its four mods (for `islands` with the `Send + Sync` test sink).
//!
//! Every thread runs the same loop behind a barrier. A run gives one time per thread; a row
//! reports, for the run whose median thread was fastest out of `RUNS`, that median and the
//! slowest thread.
//!
//! Started without arguments, the program takes the larger group of equally fast logical
//! processors (the compact cores on the machine this was written on), picks every second of them
//! so that no two threads share a core, and runs the rows for N threads in other processes
//! pinned to exactly N of those, `PROCESSES` times. `--here N` runs the rows for N threads in
//! this process, unpinned.
//!
//! `target/release/threads.exe [--iterations I]`, on a quiet machine.

use evo_bench::{alloc_only, job, pin, scenario, timed};

const RUNS: usize = 9;
const PROCESSES: usize = 3;

fn report(flavour: &str, row: &str, threads: usize, iterations: u32, work: impl Fn(u32) -> u64 + Sync) {
    let mut best = (f64::MAX, f64::MAX);
    for _ in 0..RUNS {
        let times = timed(threads, iterations, &work);
        // The lower median: with two threads, the faster one.
        let run = (times[(times.len() - 1) / 2], times[times.len() - 1]);
        if run.0 < best.0 {
            best = run;
        }
    }
    println!("THREADS {flavour:<11} {row:<16} threads={threads} ns_median={:.1} ns_slowest={:.1}", best.0, best.1);
}

fn rows(threads: usize, iterations: u32) {
    println!("THREADS multiplication step where this process runs: {:.2} ns", pin::multiplication_step());
    report("alloc", "alloc+free", threads, iterations, alloc_only);

    // The unchanged registry is neither `Send` nor `Sync`: one per thread.
    report("step1", "job create+drop", threads, iterations, |n| job::step1::create_drop(&job::step1::registry(), n));
    let islands = job::islands::registry();
    report("islands", "job create+drop", threads, iterations, |n| job::islands::create_drop(&islands, n));
    let modes_islands = job::modes_islands::registry();
    report("modes-isl", "job create+drop", threads, iterations, |n| job::modes_islands::create_drop(&modes_islands, n));
    let modes_sendable = job::modes_sendable::registry();
    report("modes-send", "job create+drop", threads, iterations, |n| {
        job::modes_sendable::create_drop(&modes_sendable, n)
    });

    report("step1", "job emit x2", threads, iterations, |n| job::step1::emit(&job::step1::registry(), n));
    report("islands", "job emit x2", threads, iterations, |n| job::islands::emit(&islands, n));
    report("modes-isl", "job emit x2", threads, iterations, |n| job::modes_islands::emit(&modes_islands, n));

    let fewer = iterations / 2;
    report("step1", "m4 create+drop", threads, fewer, |n| {
        scenario::step1::create_drop(&scenario::step1::registry(), n)
    });
    let shared = scenario::islands::registry();
    report("islands", "m4 create+drop", threads, fewer, |n| scenario::islands::create_drop(&shared, n));
    // Two controls for the row above. `step1` differs from `islands` in two ways: nothing is
    // shared, and there is one registry per thread, whose blocks stay allocated while the loop
    // runs, which changes how the system heap serves the sizes the loop allocates.
    // `isl-private`: the islands copy, but a registry per thread like `step1`.
    report("isl-private", "m4 create+drop", threads, fewer, |n| {
        scenario::islands::create_drop(&scenario::islands::registry(), n)
    });
    // `isl-shared+`: the one shared registry again, with as many unused registries kept alive
    // as `step1` has threads.
    let kept_alive: Vec<_> = (0..threads).map(|_| scenario::islands::registry()).collect();
    report("isl-shared+", "m4 create+drop", threads, fewer, |n| scenario::islands::create_drop(&shared, n));
    drop(kept_alive);
    report("step1", "m4 resize+render", threads, fewer, |n| {
        scenario::step1::resize_render(&scenario::step1::registry(), n)
    });
    report("islands", "m4 resize+render", threads, fewer, |n| scenario::islands::resize_render(&shared, n));
}

fn main() {
    pin::calibrate_if_asked();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| args.iter().position(|arg| arg == name).and_then(|at| args.get(at + 1)).cloned();
    let iterations: u32 = value("--iterations").and_then(|text| text.parse().ok()).unwrap_or(2_000_000);
    if let Some(threads) = value("--here").and_then(|text| text.parse().ok()) {
        rows(threads, iterations);
        return;
    }

    let (fast, slower, fastest) = pin::processors();
    println!(
        "THREADS processors by multiplication step: {} fast {fast:?}, {} slower {slower:?}; fastest step {fastest:.2} ns",
        fast.len(),
        slower.len()
    );
    // One logical processor per core, from the larger group, so that eight threads fit on cores
    // of one kind.
    let group = if slower.len() >= fast.len() { &slower } else { &fast };
    let cores: Vec<usize> = group.iter().copied().step_by(2).collect();
    // Rows that allocate are slower in some processes than in others of the same executable (the
    // state of the system heap; the build's `measure::launch` describes it), so every thread
    // count is measured in `PROCESSES` processes. `tools/tabulate.py` takes the fastest of them.
    for threads in [1usize, 2, 4, 8] {
        let chosen = &cores[..threads.min(cores.len())];
        let mask = pin::mask(chosen);
        for process in 1..=PROCESSES {
            println!(
                "THREADS --- {threads} thread(s), pinned to processors {chosen:?} (mask {mask}), process {process}"
            );
            let status = pin::again(&["/high", "/affinity", &mask])
                .args(["--here", &threads.to_string(), "--iterations", &iterations.to_string()])
                .status()
                .expect("cmd starts");
            assert!(status.success());
        }
    }
}

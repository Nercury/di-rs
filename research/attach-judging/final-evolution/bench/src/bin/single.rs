//! What each patched copy of di costs a single-threaded user, on one thread pinned to one fast
//! core: the same loops against the unchanged di and against each copy, in one process.
//!
//! The flavours of a row are timed in turns, `ROUNDS` times round robin, so that a slow phase of
//! the machine or of the heap hits all of them. A row reports each flavour's fastest and median
//! round. Read differences below about 1 ns, or 3% on rows that allocate, as noise: the build's
//! own harness saw rows move by more between two link layouts of one source.
//!
//! `target/release/single.exe [--iterations I]`, on a quiet machine.

use std::hint::black_box;
use std::time::Instant;

use evo_bench::{job, pin, scenario};

const ROUNDS: usize = 15;
const PINNED: &str = "EVO_BENCH_PINNED";

type Work<'a> = (&'a str, Box<dyn Fn(u32) -> u64 + 'a>);

fn row(name: &str, iterations: u32, flavours: Vec<Work<'_>>) {
    let mut times: Vec<Vec<f64>> = vec![Vec::new(); flavours.len()];
    for _ in 0..ROUNDS {
        for (index, (_, work)) in flavours.iter().enumerate() {
            let start = Instant::now();
            black_box(work(black_box(iterations)));
            times[index].push(start.elapsed().as_nanos() as f64 / f64::from(iterations));
        }
    }
    let base = times[0].iter().copied().fold(f64::MAX, f64::min);
    for (index, (flavour, _)) in flavours.iter().enumerate() {
        times[index].sort_by(f64::total_cmp);
        let (fastest, median) = (times[index][0], times[index][ROUNDS / 2]);
        println!(
            "SINGLE {name:<18} {flavour:<12} ns={fastest:6.2} median={median:6.2} against_step1={:+.2}",
            fastest - base
        );
    }
}

fn rows(iterations: u32) {
    println!("SINGLE multiplication step where this process runs: {:.2} ns", pin::multiplication_step());

    let step1 = job::step1::registry();
    let islands = job::islands::registry();
    let sendable = job::sendable::registry();
    let modes_local = job::modes_local::registry();
    let modes_islands = job::modes_islands::registry();
    let modes_sendable = job::modes_sendable::registry();
    let fallible = job::fallible::registry();
    let keys = job::keys::registry();
    row(
        "job create+drop",
        iterations,
        vec![
            ("step1", Box::new(|n| job::step1::create_drop(&step1, n))),
            ("islands", Box::new(|n| job::islands::create_drop(&islands, n))),
            ("sendable", Box::new(|n| job::sendable::create_drop(&sendable, n))),
            ("modes-local", Box::new(|n| job::modes_local::create_drop(&modes_local, n))),
            ("modes-isl", Box::new(|n| job::modes_islands::create_drop(&modes_islands, n))),
            ("modes-send", Box::new(|n| job::modes_sendable::create_drop(&modes_sendable, n))),
            ("fallible", Box::new(|n| job::fallible::create_drop(&fallible, n))),
            ("keys", Box::new(|n| job::keys::create_drop(&keys, n))),
        ],
    );
    row(
        "job emit x2",
        iterations,
        vec![
            ("step1", Box::new(|n| job::step1::emit(&step1, n))),
            ("islands", Box::new(|n| job::islands::emit(&islands, n))),
            ("sendable", Box::new(|n| job::sendable::emit(&sendable, n))),
            ("modes-local", Box::new(|n| job::modes_local::emit(&modes_local, n))),
            ("modes-isl", Box::new(|n| job::modes_islands::emit(&modes_islands, n))),
            ("modes-send", Box::new(|n| job::modes_sendable::emit(&modes_sendable, n))),
            ("fallible", Box::new(|n| job::fallible::emit(&fallible, n))),
            ("keys", Box::new(|n| job::keys::emit(&keys, n))),
        ],
    );

    let step1 = scenario::step1::registry();
    let islands = scenario::islands::registry();
    let modes_local = scenario::modes_local::registry();
    let fallible = scenario::fallible::registry();
    let traits = scenario::traits::registry();
    let keys = scenario::keys::registry();
    row(
        "m4 create+drop",
        iterations / 2,
        vec![
            ("step1", Box::new(|n| scenario::step1::create_drop(&step1, n))),
            ("islands", Box::new(|n| scenario::islands::create_drop(&islands, n))),
            ("modes-local", Box::new(|n| scenario::modes_local::create_drop(&modes_local, n))),
            ("fallible", Box::new(|n| scenario::fallible::create_drop(&fallible, n))),
            ("traits", Box::new(|n| scenario::traits::create_drop(&traits, n))),
            ("keys", Box::new(|n| scenario::keys::create_drop(&keys, n))),
        ],
    );
    row(
        "m4 resize+render",
        iterations / 2,
        vec![
            ("step1", Box::new(|n| scenario::step1::resize_render(&step1, n))),
            ("islands", Box::new(|n| scenario::islands::resize_render(&islands, n))),
            ("modes-local", Box::new(|n| scenario::modes_local::resize_render(&modes_local, n))),
            ("fallible", Box::new(|n| scenario::fallible::resize_render(&fallible, n))),
            ("traits", Box::new(|n| scenario::traits::resize_render(&traits, n))),
            ("keys", Box::new(|n| scenario::keys::resize_render(&keys, n))),
        ],
    );
}

fn main() {
    pin::calibrate_if_asked();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| args.iter().position(|arg| arg == name).and_then(|at| args.get(at + 1)).cloned();
    let iterations: u32 = value("--iterations").and_then(|text| text.parse().ok()).unwrap_or(2_000_000);
    if std::env::var_os(PINNED).is_some() {
        rows(iterations);
        return;
    }
    let (fast, slower, fastest) = pin::processors();
    let chosen = *fast.last().expect("a fastest processor");
    println!(
        "SINGLE pinned to processor {chosen}, one of {} fast ones among {} (fastest step {fastest:.2} ns)",
        fast.len(),
        fast.len() + slower.len()
    );
    let status = pin::again(&["/high", "/affinity", &pin::mask(&[chosen])])
        .args(&args)
        .env(PINNED, "1")
        .status()
        .expect("cmd starts");
    assert!(status.success());
}

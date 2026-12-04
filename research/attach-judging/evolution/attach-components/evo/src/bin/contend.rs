//! What the plan pointer costs once threads create scopes of one parent type at the same time.
//! Each thread creates and drops scopes of `Job` (one small Send component) from one shared
//! registry. Prints ns per create+drop, per thread, best of 5.
use std::hint::black_box;
use std::time::Instant;

use evo::mode::{Mode, Registry, Shared};

struct Job(u64);
struct Tag(#[allow(dead_code)] u64);

fn run<M: Mode>(registry: &Registry<M>, iterations: u32) -> f64
where
    Registry<M>: Sync,
{
    let start = Instant::now();
    for n in 0..iterations {
        let scope = registry.create(black_box(Job(n as u64)));
        black_box(&scope);
        drop(scope);
    }
    start.elapsed().as_nanos() as f64 / f64::from(iterations)
}

fn main() {
    let mut registry = Registry::<Shared>::new();
    registry.attach_send(|_, job: &mut Job| Tag(job.0));
    let iterations = 2_000_000;
    for threads in [1usize, 2, 4, 8] {
        let mut best = f64::MAX;
        for _ in 0..5 {
            let worst_thread = std::thread::scope(|scope| {
                let workers: Vec<_> = (0..threads).map(|_| scope.spawn(|| run(&registry, iterations))).collect();
                workers.into_iter().map(|worker| worker.join().unwrap()).fold(0.0, f64::max)
            });
            best = best.min(worst_thread);
        }
        println!("CONTEND components Shared (Arc plan per scope) threads={threads} ns_per_create_drop={best:.1}");
    }
}

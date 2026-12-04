//! The same loop on the lean-erased mode sketch: a scope holds no pointer to the registry.
use std::hint::black_box;
use std::time::Instant;

use evo_threads::{Builder, Registry, Shared};

struct Job(u64);
struct Tag(#[allow(dead_code)] u64);

fn run(registry: &Registry<Shared>, iterations: u32) -> f64 {
    let start = Instant::now();
    for n in 0..iterations {
        let scope = registry.create(black_box(Job(n as u64)));
        black_box(&scope);
        drop(scope);
    }
    start.elapsed().as_nanos() as f64 / f64::from(iterations)
}

fn main() {
    let mut builder = Builder::<Shared>::new();
    builder.attach_send(|_, job: &mut Job| Tag(job.0));
    let registry = builder.build();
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
        println!("CONTEND lean-erased Shared (no pointer in the scope) threads={threads} ns_per_create_drop={best:.1}");
    }
}

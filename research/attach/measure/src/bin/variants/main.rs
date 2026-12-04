//! The details the design of `di` left open, measured side by side on a synthetic parent with
//! 8-byte children: how a scope keeps its children, how it drops them, where the registry keeps
//! hooks, and how a hook finds its child.
//!
//! Run `cargo +stable run --release -p measure --bin variants` to build it, then the built
//! `target\release\variants.exe` itself for timings that can be trusted on the machine this was
//! written on (`measure::launch` says why).
//!
//! - `STORE` lines: one create plus drop of a scope with 1, 2 and 8 children, for each way to
//!   keep them (`lab::Children`), and for `di` itself with as many mods.
//! - `DROP` lines: the drop alone. What `di` does (reverse the chain, then a loop with one guard
//!   against a destructor that panics); the loop without the reversal, on a chain that is kept
//!   newest first; the loop with a guard per child; and the drop glue of the nodes, which is the
//!   wrong order and recurses, but is the least a drop can cost.
//! - `DISPATCH` lines: calling hooks with their children in a scope of 8, for each way to keep
//!   them, with the child found by its slot and found by its type.
//! - `LOOKUP` lines: finding the hooks of an event in a registry of four parent types and eight
//!   events, by each layout (`lab::Flat`, `lab::PerParent`, `lab::Plan`).
//!
//! Timing follows `measure::timing`: 1,048,576 iterations per run, best of 7 runs, every run
//! bracketed by a calibration. A `?` after a time marks a result that `measure::timing` would
//! not trust. Every row is taken in eight placements (positions of the stack and states of the
//! system heap) and shows the fastest; the `STORE` and `DROP` rows, which allocate, carry a `!`
//! where the slowest placement was more than 10% away. On Windows the measurements run in a
//! second process, pinned to a fast core.

#![forbid(unsafe_code)]

mod lab;

use std::hint::black_box;

use di::{Builder, Event as DiEvent, Registry};
use lab::{Boxes, Children, Event, Flat, Glue, GuardPerChild, NewestFirst, OldestFirst, Parent, PerParent, Val};
use measure::alloc::{Counting, count};
use measure::timing::{Bench, MAX_SPREAD, Timing};

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// A time with a mark if it is not to be trusted.
fn ns(timing: Timing) -> String {
    format!("{:.2}{}", timing.best, if timing.doubt().is_some() { "?" } else { "" })
}

/// The time of a workload that allocates: the fastest of the placements, with a `!` if the
/// slowest one was more than 10% away, which says that the heap or the stack moves this row.
fn states(bench: &Bench, measure: impl FnMut() -> Timing) -> String {
    let (fastest, slowest) = bench.in_placements(measure);
    let moved = if slowest > fastest.best * (1.0 + MAX_SPREAD) { "!" } else { "" };
    format!("{}{moved}", ns(fastest))
}

/// The timing of a workload that does not allocate: the fastest of the placements.
fn placed(bench: &Bench, measure: impl FnMut() -> Timing) -> Timing {
    bench.in_placements(measure).0
}

fn store<S: Children>(bench: &Bench, count_of: usize) {
    let (scope, created) = count(|| S::build(count_of, 1));
    drop(scope);
    let timing = states(bench, || bench.time(|| black_box(1u64), |seed| S::build(black_box(count_of), seed)));
    println!(
        "STORE {:<22} children={count_of} allocs={} bytes={} create_drop_ns={timing}",
        S::NAME,
        created.allocs + created.reallocs,
        created.bytes,
    );
}

/// The parent of the `di` rows.
struct Host {
    seed: u64,
}

/// An event of `Host` whose hooks add their child to the sum.
enum Sum {}

impl DiEvent for Sum {
    type Parent = Host;
    type Args<'a> = u64;
}

/// A registry with `count` mods of `Host`, each with an 8-byte child; the mods in `hooked` hook
/// `Sum` with their child.
fn di_registry(count: usize, hooked: &[u32]) -> Registry {
    fn attach<const N: usize>(builder: &mut Builder, count: usize, hooked: &[u32]) {
        if N < count {
            let attached = builder.attach(|_, host: &mut Host| Val::<N>(host.seed));
            if hooked.contains(&(N as u32)) {
                attached.on::<Sum>(|_, _, val, sum| *sum += val.0);
            }
        }
    }
    let mut builder = Builder::new();
    attach::<0>(&mut builder, count, hooked);
    attach::<1>(&mut builder, count, hooked);
    attach::<2>(&mut builder, count, hooked);
    attach::<3>(&mut builder, count, hooked);
    attach::<4>(&mut builder, count, hooked);
    attach::<5>(&mut builder, count, hooked);
    attach::<6>(&mut builder, count, hooked);
    attach::<7>(&mut builder, count, hooked);
    builder.build()
}

fn store_di(bench: &Bench, count_of: usize) {
    let registry = di_registry(count_of, &[]);
    let cx = registry.cx();
    let (scope, created) = count(|| cx.create(Host { seed: 1 }));
    drop(scope);
    let timing = states(bench, || bench.time(|| black_box(1u64), |seed| black_box(cx).create(Host { seed })));
    println!(
        "STORE {:<22} children={count_of} allocs={} bytes={} create_drop_ns={timing}",
        "di (lookup, mods)",
        created.allocs + created.reallocs,
        created.bytes,
    );
}

fn dispatch<S: Children>(bench: &Bench, slots: &[u32]) {
    let children = S::build(8, 1);
    let (hooks, _) = lab::hooks(slots);
    let mut sum = 0;
    let timing = placed(bench, || bench.time_each(|_| black_box(&children).dispatch(black_box(&hooks), &mut sum)));
    black_box(sum);
    println!("DISPATCH {:<22} children=8 hooks_of_slots={slots:?} by=slot ns={}", S::NAME, ns(timing));
}

fn dispatch_by_type(bench: &Bench, slots: &[u32]) {
    let children = OldestFirst::build(8, 1);
    let (_, hooks) = lab::hooks(slots);
    let mut sum = 0;
    let timing =
        placed(bench, || bench.time_each(|_| black_box(&children).dispatch_by_type(black_box(&hooks), &mut sum)));
    black_box(sum);
    println!("DISPATCH {:<22} children=8 hooks_of_slots={slots:?} by=type ns={}", OldestFirst::NAME, ns(timing));
}

fn dispatch_di(bench: &Bench, slots: &[u32]) {
    let registry = di_registry(8, slots);
    let cx = registry.cx();
    let host = cx.create(Host { seed: 1 });
    let mut sum = 0;
    let timing = placed(bench, || bench.time_each(|_| black_box(&host).emit::<Sum>(black_box(cx), &mut sum)));
    black_box(sum);
    println!("DISPATCH {:<22} children=8 hooks_of_slots={slots:?} by=slot ns={}", "di (lookup, emit)", ns(timing));
}

/// The fastest and the slowest of the times of `lookup` for eight event types that are not
/// registered: where a miss ends depends on the key.
fn misses(lookup: impl Fn(usize) -> Timing) -> String {
    let times: Vec<Timing> = (0..8).map(lookup).collect();
    let doubt = if times.iter().any(|timing| timing.doubt().is_some()) { "?" } else { "" };
    let fastest = times.iter().map(|timing| timing.best).fold(f64::MAX, f64::min);
    let slowest = times.iter().map(|timing| timing.best).fold(0.0, f64::max);
    format!("{fastest:.2}..{slowest:.2}{doubt}")
}

/// Times a lookup of the hooks of `Event<N>` for the `N` that `$index` selects among eight
/// unregistered events.
macro_rules! miss {
    ($bench:expr, $index:expr, |$event:ident| $lookup:expr) => {
        match $index {
            0 => {
                type $event = Event<90>;
                placed($bench, || {
                    $bench.time_each(|_| {
                        black_box($lookup);
                    })
                })
            }
            1 => {
                type $event = Event<91>;
                placed($bench, || {
                    $bench.time_each(|_| {
                        black_box($lookup);
                    })
                })
            }
            2 => {
                type $event = Event<92>;
                placed($bench, || {
                    $bench.time_each(|_| {
                        black_box($lookup);
                    })
                })
            }
            3 => {
                type $event = Event<93>;
                placed($bench, || {
                    $bench.time_each(|_| {
                        black_box($lookup);
                    })
                })
            }
            4 => {
                type $event = Event<94>;
                placed($bench, || {
                    $bench.time_each(|_| {
                        black_box($lookup);
                    })
                })
            }
            5 => {
                type $event = Event<95>;
                placed($bench, || {
                    $bench.time_each(|_| {
                        black_box($lookup);
                    })
                })
            }
            6 => {
                type $event = Event<96>;
                placed($bench, || {
                    $bench.time_each(|_| {
                        black_box($lookup);
                    })
                })
            }
            _ => {
                type $event = Event<97>;
                placed($bench, || {
                    $bench.time_each(|_| {
                        black_box($lookup);
                    })
                })
            }
        }
    };
}

fn lookups(bench: &Bench) {
    let flat = Flat::new();
    let hit = placed(bench, || {
        bench.time_each(|_| {
            black_box(black_box(&flat).hooks::<Event<5>>().map(|hooks| hooks.0.len()));
        })
    });
    let miss = misses(|index| miss!(bench, index, |E| black_box(&flat).hooks::<E>().map(|hooks| hooks.0.len())));
    println!("LOOKUP one map of all tables (di)        hit_ns={} miss_ns={miss}", ns(hit));

    let per_parent = PerParent::new();
    let hit = placed(bench, || {
        bench.time_each(|_| {
            let plan = black_box(&per_parent).plan::<Parent<2>>();
            black_box(plan.and_then(|plan| plan.hooks::<Event<5>>()).map(|hooks| hooks.0.len()));
        })
    });
    let miss = misses(|index| {
        miss!(bench, index, |E| {
            let plan = black_box(&per_parent).plan::<Parent<2>>();
            plan.and_then(|plan| plan.hooks::<E>()).map(|hooks| hooks.0.len())
        })
    });
    println!("LOOKUP map of parents, then its events   hit_ns={} miss_ns={miss}", ns(hit));

    let plan = per_parent.plan::<Parent<2>>().expect("the plan of the third parent");
    let hit = placed(bench, || {
        bench.time_each(|_| {
            black_box(black_box(plan).hooks::<Event<5>>().map(|hooks| hooks.0.len()));
        })
    });
    let miss = misses(|index| miss!(bench, index, |E| black_box(plan).hooks::<E>().map(|hooks| hooks.0.len())));
    println!("LOOKUP pointer to the plan in the scope  hit_ns={} miss_ns={miss}", ns(hit));
}

fn main() {
    measure::launch::settle();
    let bench = Bench::new();

    for count_of in [1, 2, 8] {
        store::<OldestFirst>(&bench, count_of);
        store::<NewestFirst>(&bench, count_of);
        store::<Boxes>(&bench, count_of);
        store_di(&bench, count_of);
    }

    for count_of in [1, 2, 8] {
        let reversed = states(&bench, || bench.time(|| OldestFirst::build(count_of, 1), drop));
        let from_newest = states(&bench, || bench.time(|| NewestFirst::build(count_of, 1), drop));
        let guard_per_child = states(&bench, || bench.time(|| GuardPerChild::build(count_of, 1), drop));
        let glue = states(&bench, || bench.time(|| Glue::build(count_of, 1), drop));
        println!(
            "DROP children={count_of} reverse_then_loop_ns={reversed} loop_ns={from_newest} \
             loop_with_a_guard_per_child_ns={guard_per_child} drop_glue_ns={glue}"
        );
    }

    for slots in [&[0][..], &[7], &[0, 3, 7], &[0, 1, 2, 3, 4, 5, 6, 7]] {
        dispatch::<OldestFirst>(&bench, slots);
        dispatch_by_type(&bench, slots);
        dispatch::<NewestFirst>(&bench, slots);
        dispatch::<Boxes>(&bench, slots);
        dispatch_di(&bench, slots);
    }

    lookups(&bench);

    println!("INFO {}", bench.summary());
}

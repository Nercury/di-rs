//! The scale probe of check r2: up to 10,000 children on one parent.
//!
//! A parent has one child per type, so 10,000 children take 10,000 child types and as many
//! instances of `Builder::attach` and of `Attached::on`. That is what makes this binary slow to
//! compile, and why it is a binary of its own behind the feature `scale`: building the workspace
//! does not build it, the check r2 does, with `cargo run -p app --bin scale --features scale` in
//! the profile the app runs in.
//!
//! It registers the first 1,250, 2,500, 5,000 and 10,000 of the types in turn and prints one
//! `SCALE` line for each, with the nanoseconds of
//!
//! - registering the mods and locking (`registered_ns`),
//! - one create (`created_ns`),
//! - one emit of an event that only the last child hooks, which is the walk along the chain
//!   (`emitted_ns`),
//! - one emit of an event that every child hooks, which runs as many different hooks as there
//!   are children (`census_ns`),
//! - one `Scope::child` for the type of the last child (`lookup_ns`),
//! - the drop (`dropped_ns`),
//!
//! each the fastest of five. Everything runs on a thread with a small stack: a drop that used
//! one frame per child would not fit it.

#![forbid(unsafe_code)]

use std::cell::Cell;
use std::hint::black_box;
use std::process::ExitCode;
use std::time::Instant;

use di::{Builder, Event, Scope};

/// How many children are attached, in turn.
const COUNTS: [usize; 4] = [1250, 2500, 5000, 10000];
/// The stack of the thread the probe runs on, in bytes.
const STACK: usize = 128 * 1024;

thread_local! {
    static DROPPED: Cell<usize> = const { Cell::new(0) };
}

/// The parent. Every constructor counts itself in.
struct Crowded {
    attached: usize,
}

/// One of 10,000 child types.
struct Kid<const K: usize>(Counted);

/// Counts its drop. Not generic, so that the 10,000 child types share one destructor.
struct Counted(usize);

impl Drop for Counted {
    fn drop(&mut self) {
        DROPPED.with(|dropped| dropped.set(dropped.get() + 1));
    }
}

/// Emitted on a crowded parent; the hook of the last child answers with its number.
enum WhoIsLast {}

impl Event for WhoIsLast {
    type Parent = Crowded;
    type Args<'a> = usize;
}

/// Emitted on a crowded parent; every child has a hook, which adds the child's number.
enum Census {}

impl Event for Census {
    type Parent = Crowded;
    type Args<'a> = usize;
}

fn kid<const K: usize>(crowded: &mut Crowded) -> Kid<K> {
    crowded.attached += 1;
    Kid(Counted(K))
}

/// Attaches child type `K` if it is among the first `count` and not the last of them.
// Out of line: `attach_kids` calls this 10,000 times.
#[inline(never)]
fn attach_kid<const K: usize>(builder: &mut Builder, count: usize) {
    if K + 1 < count {
        builder.attach(|_, crowded: &mut Crowded| kid::<K>(crowded)).on::<Census>(|_, _, kid, sum| *sum += kid.0.0);
    }
}

/// Attaches child type `K` with the hook every child has and the one only the last child has.
fn attach_last<const K: usize>(builder: &mut Builder) {
    builder
        .attach(|_, crowded: &mut Crowded| kid::<K>(crowded))
        .on::<Census>(|_, _, kid, sum| *sum += kid.0.0)
        .on::<WhoIsLast>(|_, _, kid, last| *last = kid.0.0);
}

/// The number of the child attached last, found by its type.
fn last_by_type(scope: &Scope<Crowded>, count: usize) -> Option<usize> {
    match count {
        1250 => scope.child::<Kid<1249>>().map(|kid| kid.0.0),
        2500 => scope.child::<Kid<2499>>().map(|kid| kid.0.0),
        5000 => scope.child::<Kid<4999>>().map(|kid| kid.0.0),
        10000 => scope.child::<Kid<9999>>().map(|kid| kid.0.0),
        _ => unreachable!("one of COUNTS"),
    }
}

/// Attaches the first `count` of the 10,000 child types to `Crowded`, the last one with a hook.
fn attach_kids(builder: &mut Builder, count: usize) {
    // One call per number from 0000 to 9999, a digit per macro level.
    macro_rules! each_digit {
        ($next:ident $($digits:tt)*) => {
            $next!($($digits)* 0); $next!($($digits)* 1); $next!($($digits)* 2); $next!($($digits)* 3);
            $next!($($digits)* 4); $next!($($digits)* 5); $next!($($digits)* 6); $next!($($digits)* 7);
            $next!($($digits)* 8); $next!($($digits)* 9);
        };
    }
    macro_rules! hundreds {
        ($a:tt) => { each_digit!(tens $a); };
    }
    macro_rules! tens {
        ($a:tt $b:tt) => { each_digit!(ones $a $b); };
    }
    macro_rules! ones {
        ($a:tt $b:tt $c:tt) => { each_digit!(one $a $b $c); };
    }
    macro_rules! one {
        ($a:tt $b:tt $c:tt $d:tt) => {
            attach_kid::<{ $a * 1000 + $b * 100 + $c * 10 + $d }>(builder, count);
        };
    }
    each_digit!(hundreds);
    match count {
        1250 => attach_last::<1249>(builder),
        2500 => attach_last::<2499>(builder),
        5000 => attach_last::<4999>(builder),
        10000 => attach_last::<9999>(builder),
        _ => unreachable!("one of COUNTS"),
    }
}

fn scale() {
    for count in COUNTS {
        let mut registered = u128::MAX;
        let mut registry = None;
        for _ in 0..5 {
            let started = Instant::now();
            let mut builder = Builder::new();
            attach_kids(&mut builder, count);
            let built = builder.build();
            registered = registered.min(started.elapsed().as_nanos());
            registry = Some(built);
        }
        let registry = registry.expect("five registries were built");
        let cx = registry.cx();
        let (mut created, mut emitted, mut dropped) = (u128::MAX, u128::MAX, u128::MAX);
        let (mut census, mut looked_up) = (u128::MAX, u128::MAX);
        let mut children = 0;
        for _ in 0..5 {
            let started = Instant::now();
            let scope = black_box(cx.create(Crowded { attached: 0 }));
            created = created.min(started.elapsed().as_nanos());
            children = scope.child_count();
            assert_eq!(scope.attached, count, "every constructor ran");
            assert!(scope.child::<Kid<0>>().is_some() && scope.child::<Kid<1249>>().is_some());

            let mut last = usize::MAX;
            let started = Instant::now();
            scope.emit::<WhoIsLast>(cx, &mut last);
            emitted = emitted.min(started.elapsed().as_nanos());
            assert_eq!(last, count - 1, "the hook got the child attached last");

            let mut sum = 0;
            let started = Instant::now();
            scope.emit::<Census>(cx, &mut sum);
            census = census.min(started.elapsed().as_nanos());
            assert_eq!(sum, count * (count - 1) / 2, "every hook ran once, with its own child");

            let started = Instant::now();
            let found = last_by_type(black_box(&scope), count);
            looked_up = looked_up.min(started.elapsed().as_nanos());
            assert_eq!(found, Some(count - 1), "the lookup found the child attached last");

            let before = DROPPED.get();
            let started = Instant::now();
            drop(scope);
            dropped = dropped.min(started.elapsed().as_nanos());
            assert_eq!(DROPPED.get() - before, count, "every child was dropped");
        }
        println!(
            "SCALE count={count} children={children} stack_bytes={STACK} registered_ns={registered} \
             created_ns={created} emitted_ns={emitted} census_ns={census} lookup_ns={looked_up} \
             dropped_ns={dropped}"
        );
    }
}

fn main() -> ExitCode {
    let thread = std::thread::Builder::new().stack_size(STACK).spawn(scale).expect("the probe thread starts");
    if thread.join().is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

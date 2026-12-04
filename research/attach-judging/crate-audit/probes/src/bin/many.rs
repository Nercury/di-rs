//! 10,000 children on one parent of the `di` crate at the repository root, each with a hook.
//! A port of `../final-audit/probes/src/bin/many.rs`.
//!
//! A parent has one child per type, so this takes 10,000 child types, 10,000 instances of
//! `Builder::attach` and 10,000 of `Attached::on`: the binary is slow to compile and sits behind
//! the feature `many` (`cargo +stable run [--release] -p probes --features many --bin many`).
//!
//! For the first 1,250, 2,500, 5,000 and 10,000 types it prints one line with the nanoseconds per
//! child of: registering, one create, one emit that runs a hook of every child, a lookup of the
//! child attached last, and the drop; each the fastest of five. Added to the original: a last
//! mod whose child has the only hook of a second event, and a line `many-walk` with what an emit
//! of that event takes per child it steps past (the crate docs state 1.5 ns under "Many hooks"). Everything runs on a thread with
//! a 64 KiB stack, and every drop checks that it is the newest child still alive.
//!
//! `PROBE crate many ... OK` when every per-child time at 10,000 children is below three times
//! the one at 1,250 (code that is quadratic gives eight times).

#![forbid(unsafe_code)]

use std::cell::Cell;
use std::hint::black_box;
use std::process::ExitCode;
use std::time::Instant;

use di::{Builder, Event, Scope};

const COUNTS: [usize; 4] = [1250, 2500, 5000, 10000];
const STACK: usize = 64 * 1024;

thread_local! {
    /// The number of the child that has to be dropped next: the newest one alive.
    static NEXT_DROP: Cell<usize> = const { Cell::new(usize::MAX) };
    static OUT_OF_ORDER: Cell<usize> = const { Cell::new(0) };
    static DROPS: Cell<usize> = const { Cell::new(0) };
}

struct Big {
    attached: usize,
}

/// Not generic, so that the 10,000 child types share one destructor.
struct Counted(usize);

impl Drop for Counted {
    fn drop(&mut self) {
        DROPS.with(|drops| drops.set(drops.get() + 1));
        if NEXT_DROP.get() != self.0 {
            OUT_OF_ORDER.with(|wrong| wrong.set(wrong.get() + 1));
        }
        NEXT_DROP.set(self.0.wrapping_sub(1));
    }
}

struct Kid<const K: usize>(Counted);

/// Every child hooks it and adds its number.
enum Tally {}

impl Event for Tally {
    type Parent = Big;
    type Args<'a> = usize;
}

/// The child attached after all the others has its only hook: an emit steps past every other
/// child to lend it.
enum Walk {}

impl Event for Walk {
    type Parent = Big;
    type Args<'a> = usize;
}

struct Tail;

#[inline(never)]
fn reg<const K: usize>(b: &mut Builder, n: usize) {
    if K < n {
        b.attach(|_, big: &mut Big| {
            // Constructors run in registration order.
            assert_eq!(big.attached, K);
            big.attached += 1;
            Kid::<K>(Counted(K))
        })
        .on::<Tally>(|_, _, kid, sum| *sum += kid.0.0);
    }
}

fn register_many(b: &mut Builder, n: usize) {
    include!("../../../../audit/common/gen_many.rs");
}

fn many() {
    let mut rows = Vec::new();
    for count in COUNTS {
        let mut registered = u128::MAX;
        let mut registry = None;
        for _ in 0..3 {
            let start = Instant::now();
            let mut b = Builder::new();
            register_many(&mut b, count);
            b.attach(|_, _: &mut Big| Tail).on::<Walk>(|_, _, _, walked| *walked += 1);
            let built = b.build();
            registered = registered.min(start.elapsed().as_nanos());
            registry = Some(built);
        }
        let registry = registry.expect("built");
        let cx = registry.cx();
        let (mut created, mut emitted, mut found, mut dropped) = (u128::MAX, u128::MAX, u128::MAX, u128::MAX);
        let mut walked = u128::MAX;
        for _ in 0..5 {
            let start = Instant::now();
            let scope = black_box(cx.create(Big { attached: 0 }));
            created = created.min(start.elapsed().as_nanos());
            assert_eq!(scope.attached, count);
            assert_eq!(Scope::child_count(&scope), count + 1);

            let mut sum = 0;
            let start = Instant::now();
            cx.emit::<Tally>(&scope, &mut sum);
            emitted = emitted.min(start.elapsed().as_nanos());
            assert_eq!(sum, count * (count - 1) / 2, "every hook got its own child");

            for _ in 0..20 {
                let mut hits = 0;
                let start = Instant::now();
                cx.emit::<Walk>(black_box(&scope), &mut hits);
                walked = walked.min(start.elapsed().as_nanos());
                assert_eq!(hits, 1, "the one hook ran");
            }

            let start = Instant::now();
            let last = match count {
                1250 => Scope::child::<Kid<1249>>(&scope).map(|kid| kid.0.0),
                2500 => Scope::child::<Kid<2499>>(&scope).map(|kid| kid.0.0),
                5000 => Scope::child::<Kid<4999>>(&scope).map(|kid| kid.0.0),
                _ => Scope::child::<Kid<9999>>(&scope).map(|kid| kid.0.0),
            };
            found = found.min(start.elapsed().as_nanos());
            assert_eq!(black_box(last), Some(count - 1));
            assert!(Scope::child::<Kid<0>>(&scope).is_some());

            NEXT_DROP.set(count - 1);
            let before = DROPS.get();
            let start = Instant::now();
            drop(scope);
            dropped = dropped.min(start.elapsed().as_nanos());
            assert_eq!(DROPS.get() - before, count, "every child was dropped");
            assert_eq!(OUT_OF_ORDER.get(), 0, "children were dropped newest first");
        }
        let per = |total: u128| total as f64 / count as f64;
        println!(
            "PROBE crate many n={count} stack={STACK}: ns per child: register {:.1}, create {:.1}, emit to every child's hook {:.2}, lookup of the last child {:.2}, drop {:.1}",
            per(registered),
            per(created),
            per(emitted),
            per(found),
            per(dropped)
        );
        println!(
            "PROBE crate many-walk n={count}: an emit whose only hook belongs to the child attached last steps past {count} children: {:.2} ns per child passed ({:.1} us in all)",
            per(walked),
            walked as f64 / 1000.0
        );
        rows.push([per(registered), per(created), per(emitted), per(found), per(dropped)]);
    }
    let growth: Vec<f64> = (0..5).map(|column| rows[3][column] / rows[0][column]).collect();
    let linear = growth.iter().all(|&growth| growth < 3.0);
    println!(
        "PROBE crate many {}: per child, 10,000 children against 1,250: register x{:.2}, create x{:.2}, emit x{:.2}, lookup x{:.2}, drop x{:.2}; dropped newest first on a {} KiB stack",
        if linear { "OK" } else { "DEFECT" },
        growth[0],
        growth[1],
        growth[2],
        growth[3],
        growth[4],
        STACK / 1024
    );
}

fn main() -> ExitCode {
    let profile = if cfg!(debug_assertions) { "debug" } else { "release" };
    println!("PROBE crate many profile={profile}");
    let thread = std::thread::Builder::new().stack_size(STACK).spawn(many).expect("the probe thread starts");
    if thread.join().is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

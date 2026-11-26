//! Check 2: `Deps::bridge` registered more than once for the same `(P1, P2)` pair.
//!
//! `di/src/deps.rs:93-110` keys inceptors by `(TypeId P1, TypeId P2)`. A second registration
//! finds the existing inceptor and silently drops its own closure, yet still registers a second
//! pair of shared constructors (`deps.rs:115-144`). The inceptor type `Inceptor<P1, P2>` does not
//! mention the child type, so a second registration with a different child type `C2` is accepted
//! and later treats the first closure's `C1` values as `C2`.

use di::{Deps, Scope};

use crate::harness::{self, PanicReport};
use crate::model::{A, B, C, C1, C2, Counter, D, Log};

pub fn run() {
    same_child_type();
    registrations_scale_quadratically();
    different_child_types();
}

fn same_child_type() {
    let log = Log::new();
    let first = Counter::default();
    let second = Counter::default();
    let mut deps = Deps::new();
    {
        let (first, log) = (first.clone(), log.clone());
        deps.bridge(move |_: &mut A, _: &mut B| {
            first.hit();
            Ok(C::new("c-from-first", &log))
        });
    }
    {
        let (second, log) = (second.clone(), log.clone());
        deps.bridge(move |_: &mut A, _: &mut B| {
            second.hit();
            Ok(C::new("c-from-second", &log))
        });
    }
    let a = deps.create(A::new("a", &log)).expect("create A");
    let b = deps.create(B::new("b", &log)).expect("create B");
    println!(
        "RESULT check2.same-type: one A + one B -> first closure ran {} times, second closure ran {} \
         times; live C values: {} from first, {} from second",
        first.get(),
        second.get(),
        log.live("c-from-first"),
        log.live("c-from-second")
    );
    drop((a, b));
}

/// k registrations insert every A and every B k times into the shared inceptor, so one A and one
/// B produce k*k runs of the first closure.
fn registrations_scale_quadratically() {
    let mut runs = Vec::new();
    for k in 1..=4 {
        let first = Counter::default();
        let others = Counter::default();
        let log = Log::new();
        let mut deps = Deps::new();
        for i in 0..k {
            let counter = if i == 0 {
                first.clone()
            } else {
                others.clone()
            };
            deps.bridge(move |_: &mut A, _: &mut B| {
                counter.hit();
                Ok(())
            });
        }
        let a = deps.create(A::new("a", &log)).expect("create A");
        let b = deps.create(B::new("b", &log)).expect("create B");
        runs.push(format!(
            "k={k}: first={} others={}",
            first.get(),
            others.get()
        ));
        drop((a, b));
    }
    println!("RESULT check2.k-registrations: {}", runs.join("; "));
}

/// Which extra registration on the child types to add before creating one A and one B.
#[derive(Clone, Copy, Debug)]
enum Extra {
    Nothing,
    WhenReadyOnC1,
    AttachOnC2,
    WhenReadyOnC2,
    BridgeOnC2,
}

fn different_child_types() {
    for extra in [
        Extra::Nothing,
        Extra::WhenReadyOnC1,
        Extra::AttachOnC2,
        Extra::WhenReadyOnC2,
        Extra::BridgeOnC2,
    ] {
        let log = Log::new();
        let first = Counter::default();
        let second = Counter::default();
        let c1_ready = Counter::default();
        let mut deps = Deps::new();
        {
            let (first, log) = (first.clone(), log.clone());
            deps.bridge(move |_: &mut A, _: &mut B| {
                first.hit();
                Ok(C1::new("c1", &log))
            });
        }
        {
            let (second, log) = (second.clone(), log.clone());
            deps.bridge(move |_: &mut A, _: &mut B| {
                second.hit();
                Ok(C2::new("c2", &log))
            });
        }
        match extra {
            Extra::Nothing => {}
            Extra::WhenReadyOnC1 => {
                let c1_ready = c1_ready.clone();
                deps.when_ready(move |_: &Deps, _: &mut C1| {
                    c1_ready.hit();
                    Ok(())
                });
            }
            Extra::AttachOnC2 => {
                let log = log.clone();
                deps.attach(move |_: &Deps, _: &mut C2| Ok(C::new("child-of-c2", &log)));
            }
            Extra::WhenReadyOnC2 => deps.when_ready(|_: &Deps, _: &mut C2| Ok(())),
            Extra::BridgeOnC2 => deps.bridge(|_: &mut C2, _: &mut D| Ok(())),
        }

        let created: Result<(Scope<A>, Scope<B>), PanicReport> = harness::catch(|| {
            let a = deps.create(A::new("a", &log)).expect("create A");
            let b = deps.create(B::new("b", &log)).expect("create B");
            (a, b)
        });
        let outcome = match &created {
            Ok(_) => "no panic".to_string(),
            Err(report) => report.to_string(),
        };
        let ready = match extra {
            Extra::WhenReadyOnC1 => format!(", when_ready::<C1> ran {} times", c1_ready.get()),
            _ => String::new(),
        };
        let (live_c1, live_c2) = (log.live("c1"), log.live("c2"));
        drop(created);
        println!(
            "RESULT check2.c1-vs-c2[{extra:?}]: {outcome}; first(C1) closure ran {} times, \
             second(C2) closure ran {} times; live C1={live_c1} live C2={live_c2}{ready}; \
             after both scopes are gone: live A={} live B={}",
            first.get(),
            second.get(),
            log.live("a"),
            log.live("b"),
        );
    }
}

//! Check 6: further defects found while reading `di`.
//!
//! - Self-bridge `bridge::<A, A, _>` deadlocks on the first `create(A)`: the new instance is put
//!   in both inceptor lists and `invoke` locks the same mutex twice (`di/src/inceptor.rs:61-62`).
//! - A failed `create` leaves a zombie: `incept_1/2` inserts the parent before running the bridge
//!   closures (`inceptor.rs:67,81`), and on `Err` no `Destructor` is created (`di/src/deps.rs:281,
//!   287`). The zombie stays alive inside `Deps` and keeps being paired with new partners.
//! - Drop order differs between `drop(scope)` and `explode()`, and between bridged and isolated
//!   types: `Scope` has no `Drop` impl, so fields drop in declaration order (`obj`, then `childs`).
//! - Bridges registered after an instance exists never see it (`Scope` does not borrow `Deps`,
//!   so registration and creation can interleave).
//! - Contention: bridge closures run under the pair's single inceptor mutex, so a slow closure
//!   blocks creation and destruction of every instance of both types on all threads.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use di::Deps;

use crate::harness::{Outcome, run_with_timeout};
use crate::model::{A, B, C, Counter, Log};

pub fn run() {
    self_bridge();
    zombie_after_failed_create();
    zombie_after_transient_failure();
    drop_order();
    late_bridge_registration();
    contention();
}

fn self_bridge() {
    let outcome: Outcome<Result<(), String>> =
        run_with_timeout("check6-self-bridge", Duration::from_secs(2), || {
            let log = Log::new();
            let mut deps = Deps::new();
            deps.bridge(|_: &mut A, _: &mut A| Ok(()));
            deps.create(A::new("only-a", &log))
                .map(drop)
                .map_err(|e| e.to_string())
        });
    println!("RESULT check6.self-bridge: bridge::<A, A, ()> then create(A) -> {outcome}");
}

fn zombie_after_failed_create() {
    let log = Log::new();
    let mut deps = Deps::new();
    deps.bridge(|_: &mut A, b: &mut B| -> di::Result<()> {
        if b.name() == "bad-b" {
            return Err("bridge refused bad-b".into());
        }
        Ok(())
    });
    let a1 = deps.create(A::new("a1", &log)).expect("create a1");
    let bad = deps
        .create(B::new("bad-b", &log))
        .map(drop)
        .map_err(|e| e.to_string());
    let bad_alive = log.live("bad-b");
    let a2 = deps
        .create(A::new("a2", &log))
        .map(drop)
        .map_err(|e| e.to_string());
    let a2_alive = log.live("a2");
    drop(a1);
    let alive_after_scopes = (log.live("bad-b"), log.live("a2"));
    drop(deps);
    let alive_after_deps = (log.live("bad-b"), log.live("a2"));
    println!(
        "RESULT check6.zombie-after-error: create(B bad-b) -> {bad:?}, bad-b still alive: \
         {bad_alive}; later create(A a2) -> {a2:?}, a2 still alive: {a2_alive}; alive (bad-b, a2) \
         after all scopes dropped: {alive_after_scopes:?}, after Deps dropped: {alive_after_deps:?}"
    );
}

fn zombie_after_transient_failure() {
    let log = Log::new();
    let mut deps = Deps::new();
    let failed_once = Arc::new(AtomicBool::new(false));
    {
        let (failed_once, log) = (failed_once.clone(), log.clone());
        deps.bridge(move |a: &mut A, b: &mut B| -> di::Result<C> {
            if !failed_once.swap(true, Ordering::SeqCst) {
                return Err("transient failure".into());
            }
            Ok(C::new(format!("c({},{})", a.name(), b.name()), &log))
        });
    }
    let a1 = deps.create(A::new("a1", &log)).expect("create a1");
    let b1 = deps
        .create(B::new("b1", &log))
        .map(drop)
        .map_err(|e| e.to_string());
    let a2 = deps.create(A::new("a2", &log)).expect("create a2");
    println!(
        "RESULT check6.zombie-transient: create(B b1) -> {b1:?}; create(A a2) afterwards -> ok and \
         built C for (a2, b1): {} (live C values: {})",
        log.has("new c(a2,b1)"),
        log.live("c(")
    );
    drop((a1, a2));
}

fn drop_order() {
    for bridged in [false, true] {
        let log = Log::new();
        let mut deps = Deps::new();
        {
            let log = log.clone();
            deps.attach(move |_: &Deps, _: &mut A| Ok(C::new("child", &log)));
        }
        if bridged {
            deps.bridge(|_: &mut A, _: &mut B| Ok(()));
        }
        let scope = deps.create(A::new("parent", &log)).expect("create A");
        log.drain();
        drop(scope);
        let on_drop = log.drain();
        let scope = deps.create(A::new("parent", &log)).expect("create A");
        log.drain();
        let value = scope.explode();
        let on_explode = log.drain();
        drop(value);
        println!(
            "RESULT check6.drop-order[{}]: drop(scope) -> {on_drop:?}; explode() -> {on_explode:?} \
             before the parent is returned",
            if bridged {
                "A in a bridge"
            } else {
                "A not in a bridge"
            }
        );
    }
}

fn late_bridge_registration() {
    let log = Log::new();
    let runs = Counter::default();
    let mut deps = Deps::new();
    let early = deps.create(A::new("early-a", &log)).expect("create A");
    {
        let runs = runs.clone();
        deps.bridge(move |_: &mut A, _: &mut B| {
            runs.hit();
            Ok(())
        });
    }
    let b = deps.create(B::new("b", &log)).expect("create B");
    println!(
        "RESULT check6.late-bridge: bridge registered while a Scope<A> exists; create(B) ran the \
         bridge {} times",
        runs.get()
    );
    drop((early, b));
}

fn contention() {
    const SLOW: Duration = Duration::from_millis(400);
    let log = Log::new();
    let mut deps = Deps::new();
    let slow_once = Arc::new(AtomicBool::new(true));
    {
        let slow_once = slow_once.clone();
        deps.bridge(move |_: &mut A, _: &mut B| {
            if slow_once.swap(false, Ordering::SeqCst) {
                thread::sleep(SLOW);
            }
            Ok(())
        });
    }
    let deps = Arc::new(deps);
    let a0 = deps.create(A::new("a0", &log)).expect("create a0");
    let a1 = deps.create(A::new("a1", &log)).expect("create a1");
    let creator = {
        let (deps, log) = (deps.clone(), log.clone());
        thread::spawn(move || {
            deps.create(B::new("b", &log))
                .map(drop)
                .map_err(|e| e.to_string())
        })
    };
    thread::sleep(Duration::from_millis(50));
    let started = Instant::now();
    drop(a1);
    let blocked = started.elapsed();
    let created = creator.join().expect("join creator");
    println!(
        "RESULT check6.contention: while another thread's bridge closure for (a0, b) slept {} ms, \
         drop(Scope a1) on this thread took {} ms (creator result {created:?})",
        SLOW.as_millis(),
        blocked.as_millis()
    );
    drop(a0);
}

//! Check 5: which `expect` panics in `di` are reachable from safe, realistic use.
//!
//! - `Scope::explode`'s "expected arc to be last remaining" (`di/src/scope.rs:31`) is attacked
//!   single-threaded and under 24-thread contention.
//! - A poisoned instance mutex makes `explode` panic (`scope.rs:33`), but only for types that take
//!   part in a bridge: isolated instances are not behind a mutex.
//! - A poisoned partner instance makes the next partner creation panic inside the inceptor
//!   (`di/src/inceptor.rs:61`) while the inceptor mutex is held, which poisons the inceptor; from
//!   then on every create of either type panics (`di/src/deps.rs:124,139`) and every drop of a
//!   live scope of either type panics in `Destructor::drop` (`inceptor.rs:177`).
//! - A panic in `Destructor::drop` during unwinding aborts the process (child process case).

use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use di::Deps;

use crate::harness::{self, PanicReport};
use crate::model::{A, B, C, Counter, Log};

pub fn run() {
    explode_with_extra_arc();
    explode_after_poisoned_lock();
    poisoned_partner_cascade();
    bridge_closure_panic_cascade();
    abort_on_unwind();
}

fn describe<T>(result: &Result<T, PanicReport>) -> String {
    match result {
        Ok(_) => "ok".to_string(),
        Err(report) => report.to_string(),
    }
}

/// Unlogged parent types for the stress loop.
struct StressA;
struct StressB;

fn explode_with_extra_arc() {
    let mut attempts = 0usize;
    let mut arc_panics: Vec<PanicReport> = Vec::new();

    // Single-threaded: one or two registrations of the pair, either parent exploded first, with
    // the bridge child owned by the second-created scope.
    for registrations in 1..=2 {
        for explode_a_first in [true, false] {
            let log = Log::new();
            let mut deps = Deps::new();
            for _ in 0..registrations {
                let log = log.clone();
                deps.bridge(move |_: &mut A, _: &mut B| Ok(C::new("c", &log)));
            }
            let a = deps.create(A::new("a", &log)).expect("create A");
            let b = deps.create(B::new("b", &log)).expect("create B");
            let results = if explode_a_first {
                [
                    harness::catch(move || drop(a.explode())),
                    harness::catch(move || drop(b.explode())),
                ]
            } else {
                [
                    harness::catch(move || drop(b.explode())),
                    harness::catch(move || drop(a.explode())),
                ]
            };
            attempts += 2;
            arc_panics.extend(results.into_iter().filter_map(Result::err));
        }
    }

    // Concurrent: 23 threads create and explode B while this thread creates and explodes A, so
    // every explode races with partner creation on the same inceptor.
    let mut deps = Deps::new();
    let pairings = Counter::default();
    {
        let pairings = pairings.clone();
        deps.bridge(move |_: &mut StressA, _: &mut StressB| {
            pairings.hit();
            Ok(7u64)
        });
    }
    let deps = Arc::new(deps);
    let stop = Arc::new(AtomicBool::new(false));
    let workers: Vec<_> = (0..23)
        .map(|_| {
            let (deps, stop) = (deps.clone(), stop.clone());
            thread::spawn(move || {
                let (mut n, mut panics) = (0usize, Vec::new());
                while !stop.load(Ordering::Relaxed) {
                    let scope = deps.create(StressB).expect("create StressB");
                    if let Err(report) = harness::catch(move || {
                        scope.explode();
                    }) {
                        panics.push(report);
                    }
                    n += 1;
                }
                (n, panics)
            })
        })
        .collect();
    for _ in 0..20_000 {
        let scope = deps.create(StressA).expect("create StressA");
        if let Err(report) = harness::catch(move || {
            scope.explode();
        }) {
            arc_panics.push(report);
        }
        attempts += 1;
    }
    stop.store(true, Ordering::Relaxed);
    for worker in workers {
        let (n, panics) = worker.join().expect("join worker");
        attempts += n;
        arc_panics.extend(panics);
    }
    println!(
        "RESULT check5.explode-arc-not-last: {attempts} explode() calls (single-threaded variants + \
         24-thread contention during which the bridge built {} children) -> {} panics {:?}",
        pairings.get(),
        arc_panics.len(),
        arc_panics
            .iter()
            .take(3)
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    );
}

fn explode_after_poisoned_lock() {
    for bridged in [false, true] {
        let log = Log::new();
        let mut deps = Deps::new();
        if bridged {
            deps.bridge(|_: &mut A, _: &mut B| Ok(()));
        }
        let mut a = deps.create(A::new("a", &log)).expect("create A");
        let _ = harness::catch(|| {
            let _guard = a.lock().expect("lock");
            panic!("user code panicked while holding the scope lock");
        });
        let lock_is_poisoned = a.lock().is_err();
        let exploded = harness::catch(move || a.explode().name().to_string());
        let outcome = match &exploded {
            Ok(name) => format!("returned the value {name:?}"),
            Err(report) => report.to_string(),
        };
        println!(
            "RESULT check5.explode-after-poison[{}]: lock() reports poison: {lock_is_poisoned}; \
             explode() -> {outcome}",
            if bridged {
                "A in a bridge"
            } else {
                "A not in a bridge"
            }
        );
    }
}

fn poisoned_partner_cascade() {
    let log = Log::new();
    let mut deps = Deps::new();
    deps.bridge(|_: &mut A, _: &mut B| Ok(()));
    let mut a1 = deps.create(A::new("a1", &log)).expect("create a1");
    let a2 = deps.create(A::new("a2", &log)).expect("create a2");

    // A worker borrows a1 and panics while holding its lock; join() contains the panic and a1
    // stays alive with a poisoned mutex.
    let worker = thread::scope(|s| {
        s.spawn(|| {
            let _guard = a1.lock().expect("lock a1");
            panic!("worker panicked while holding a1's lock");
        })
        .join()
    });
    let create_b1 = harness::catch(|| deps.create(B::new("b1", &log)).map(drop));
    let create_a3 = harness::catch(|| deps.create(A::new("a3", &log)).map(drop));
    let create_b2 = harness::catch(|| deps.create(B::new("b2", &log)).map(drop));
    let drop_a2 = harness::catch(move || drop(a2));
    let drop_a1 = harness::catch(move || drop(a1));
    println!(
        "RESULT check5.poisoned-partner-cascade: worker joined with panic: {}; create(B b1) -> {}; \
         then create(A a3) -> {}; create(B b2) -> {}; drop(Scope a2, never poisoned) -> {}; \
         drop(Scope a1) -> {}; still alive and unreachable: a1={} a2={} b1={}",
        worker.is_err(),
        describe(&create_b1),
        describe(&create_a3),
        describe(&create_b2),
        describe(&drop_a2),
        describe(&drop_a1),
        log.live("a1"),
        log.live("a2"),
        log.live("b1"),
    );
}

fn bridge_closure_panic_cascade() {
    let log = Log::new();
    let mut deps = Deps::new();
    deps.bridge(|_: &mut A, b: &mut B| -> di::Result<()> {
        if b.name() == "bad" {
            panic!("bridge closure panicked for b=bad");
        }
        Ok(())
    });
    let a = deps.create(A::new("a", &log)).expect("create A");
    let create_bad = harness::catch(|| deps.create(B::new("bad", &log)).map(drop));
    let create_good = harness::catch(|| deps.create(B::new("good", &log)).map(drop));
    let drop_a = harness::catch(move || drop(a));
    println!(
        "RESULT check5.bridge-closure-panic: create(B bad) -> {}; then create(B good) -> {}; \
         drop(Scope<A>) -> {}",
        describe(&create_bad),
        describe(&create_good),
        describe(&drop_a)
    );
}

/// Child-process body for `abort_on_unwind`: poisons the inceptor, then panics while a bridged
/// scope is alive, so unwinding runs `Destructor::drop`, which panics again.
pub fn abort_child() {
    let log = Log::new();
    let mut deps = Deps::new();
    deps.bridge(|_: &mut A, _: &mut B| -> di::Result<()> { panic!("bridge closure panicked") });
    let a = deps.create(A::new("a", &log)).expect("create A");
    let _ = harness::catch(|| deps.create(B::new("b", &log)).map(drop));
    let _alive = a;
    panic!("unrelated panic while a bridged Scope<A> is alive");
}

fn abort_on_unwind() {
    let exe = std::env::current_exe().expect("current_exe");
    let output = Command::new(exe)
        .arg("abort-child")
        .output()
        .expect("run child process");
    let code = output
        .status
        .code()
        .map(|c| format!("{c} ({:#010x})", c as u32))
        .unwrap_or_else(|| "none".to_string());
    let stderr = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    println!("RESULT check5.abort-on-unwind: child exit code {code}; child stderr {lines:?}");
}

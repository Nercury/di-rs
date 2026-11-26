//! Check 4: re-entrancy. `Inceptor::invoke` (`di/src/inceptor.rs:61-62`) locks the mutex of every
//! existing partner instance while the inceptor mutex is held. Anything that holds a partner's
//! lock while creating (or dropping) a bridged value therefore blocks on a lock that cannot be
//! released. Each case runs on a watchdog thread with a 2 second timeout.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use di::Deps;

use crate::harness::{Outcome, run_with_timeout};
use crate::model::{A, B, Log};

const TIMEOUT: Duration = Duration::from_secs(2);

fn bridged_deps() -> Deps {
    let mut deps = Deps::new();
    deps.bridge(|_: &mut A, _: &mut B| Ok(()));
    deps
}

pub fn run() {
    // The case from the task: hold a.lock() and create the partner on the same thread.
    let outcome: Outcome<Result<(), String>> =
        run_with_timeout("check4-same-thread", TIMEOUT, || {
            let log = Log::new();
            let deps = bridged_deps();
            let mut a = deps.create(A::new("a", &log)).map_err(|e| e.to_string())?;
            let _guard = a.lock().map_err(|e| e.to_string())?;
            deps.create(B::new("b", &log))
                .map(drop)
                .map_err(|e| e.to_string())
        });
    println!("RESULT check4.lock-then-create-partner: {outcome}");

    // Control: the same sequence after the guard is released completes.
    let outcome: Outcome<Result<(), String>> = run_with_timeout("check4-control", TIMEOUT, || {
        let log = Log::new();
        let deps = bridged_deps();
        let mut a = deps.create(A::new("a", &log)).map_err(|e| e.to_string())?;
        drop(a.lock().map_err(|e| e.to_string())?);
        deps.create(B::new("b", &log))
            .map(drop)
            .map_err(|e| e.to_string())
    });
    println!("RESULT check4.control-guard-released: {outcome}");

    // No user-held guard: `when_ready` actions of a bridged type run while di holds that
    // instance's mutex (di/src/deps.rs:257-262), so creating a partner from the hook deadlocks.
    let outcome: Outcome<Result<(), String>> =
        run_with_timeout("check4-when-ready", TIMEOUT, || {
            let log = Log::new();
            let mut deps = bridged_deps();
            let hook_log = log.clone();
            deps.when_ready(move |deps: &Deps, _: &mut A| {
                deps.create(B::new("b-from-hook", &hook_log))?;
                Ok(())
            });
            deps.create(A::new("a", &log))
                .map(drop)
                .map_err(|e| e.to_string())
        });
    println!("RESULT check4.when-ready-creates-partner: {outcome}");

    // Two threads, lock-order inversion: thread 1 holds a1's lock and drops an unrelated a2
    // (the Destructor needs the inceptor mutex); thread 2 creates a B, takes the inceptor mutex
    // and waits for a1's lock. The control releases a1's lock before dropping a2.
    for release_guard_first in [false, true] {
        let outcome: Outcome<Result<(), String>> =
            run_with_timeout("check4-two-threads", TIMEOUT, move || {
                let log = Log::new();
                let deps = Arc::new(bridged_deps());
                let mut a1 = deps.create(A::new("a1", &log)).map_err(|e| e.to_string())?;
                let a2 = deps.create(A::new("a2", &log)).map_err(|e| e.to_string())?;
                let guard = a1.lock().map_err(|e| e.to_string())?;
                let creator = {
                    let deps = deps.clone();
                    let log = log.clone();
                    thread::spawn(move || {
                        deps.create(B::new("b", &log))
                            .map(drop)
                            .map_err(|e| e.to_string())
                    })
                };
                thread::sleep(Duration::from_millis(200));
                if release_guard_first {
                    drop(guard);
                    drop(a2);
                } else {
                    drop(a2);
                    drop(guard);
                }
                creator
                    .join()
                    .map_err(|_| "creator thread panicked".to_string())?
            });
        let case = if release_guard_first {
            "control-two-threads-guard-released-first"
        } else {
            "two-threads-lock-order-inversion"
        };
        println!("RESULT check4.{case}: {outcome}");
    }
}

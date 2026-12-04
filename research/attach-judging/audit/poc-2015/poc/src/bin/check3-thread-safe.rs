//! Check 3: the thread-safe variant (`src/send.rs`: the PoC plus marker bounds, zero `unsafe`).
//! Static side: `src/assertions.rs` asserts `Dependencies: Send + Sync`, `Scope<T>: Send` for every
//! `T: Send`, and `!Send` for `Scope<Rc<i32>>`, `Scope<*const u8>`, `Scope<Box<dyn Any>>`; it compiled
//! into this binary. The compile checks show the error for `Scope<Rc<..>>` and the price of the
//! bounds (children must be `Send`, constructors `Send + Sync`). Runtime side: one
//! `Arc<Dependencies>` serves several threads, and scopes travel back to the spawning thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};
use std::thread;

use poc2015::harness::{CompileCheck, Report};
use poc2015::send::{Dependencies, Scope, WithAll};

static CHILDREN_CONSTRUCTED: AtomicUsize = AtomicUsize::new(0);
static CHILDREN_ALIVE: AtomicIsize = AtomicIsize::new(0);

/// A child that counts its constructions and drops.
struct Tracked;

impl Tracked {
    fn new() -> Tracked {
        CHILDREN_CONSTRUCTED.fetch_add(1, Ordering::Relaxed);
        CHILDREN_ALIVE.fetch_add(1, Ordering::Relaxed);
        Tracked
    }
}

impl Drop for Tracked {
    fn drop(&mut self) {
        CHILDREN_ALIVE.fetch_sub(1, Ordering::Relaxed);
    }
}

const THREADS: u64 = 8;
const CREATES_PER_THREAD: u64 = 10_000;
const KEEP_EVERY: u64 = 1_000;

fn main() {
    let mut report = Report::default();

    // u64 parent -> [Tracked, Scope<u32>], u32 parent -> [Tracked]: two tracked children per create.
    let mut deps = Dependencies::new();
    deps.on_one(|_, _: &u64| Tracked::new());
    deps.on_one(|deps, parent: &u64| (*parent as u32).with_all(deps));
    deps.on_one(|_, _: &u32| Tracked::new());
    let deps = Arc::new(deps);

    let workers: Vec<_> = (0..THREADS)
        .map(|t| {
            let deps = Arc::clone(&deps);
            thread::spawn(move || {
                let mut kept: Vec<Scope<u64>> = Vec::new();
                for i in 0..CREATES_PER_THREAD {
                    let scope = deps.create_dependencies(t * CREATES_PER_THREAD + i);
                    assert_eq!(scope.child_count(), 2);
                    if i % KEEP_EVERY == 0 {
                        kept.push(scope);
                    }
                }
                kept
            })
        })
        .collect();
    let returned: Vec<Scope<u64>> = workers.into_iter().flat_map(|w| w.join().unwrap()).collect();

    let constructed = CHILDREN_CONSTRUCTED.load(Ordering::Relaxed);
    let alive_while_held = CHILDREN_ALIVE.load(Ordering::Relaxed);
    let expected_constructed = (THREADS * CREATES_PER_THREAD * 2) as usize;
    let expected_held = returned.len() as isize * 2;
    report.check(
        "check3/arc-dependencies-from-threads",
        constructed == expected_constructed && Arc::strong_count(&deps) == 1,
        format!("{THREADS} threads x {CREATES_PER_THREAD} creates through one Arc<Dependencies>: {constructed} children constructed (expected {expected_constructed})"),
    );
    report.check(
        "check3/scopes-cross-threads",
        returned.len() == (THREADS * CREATES_PER_THREAD / KEEP_EVERY) as usize && alive_while_held == expected_held,
        format!("{} Scope<u64> moved from workers to main; {alive_while_held} of their children alive there", returned.len()),
    );
    drop(returned);
    let alive_after = CHILDREN_ALIVE.load(Ordering::Relaxed);
    report.check("check3/children-dropped-with-scopes", alive_after == 0, format!("{alive_after} children alive after dropping the returned scopes"));

    // `Dependencies: Sync` also allows plain borrows across scoped threads, without `Arc`.
    let borrowed_deps: &Dependencies = &deps;
    let counts: Vec<usize> = thread::scope(|s| {
        let handles: Vec<_> = (0..4u64).map(|i| s.spawn(move || borrowed_deps.create_dependencies(i).child_count())).collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    report.check("check3/borrowed-dependencies-in-scoped-threads", counts == [2, 2, 2, 2], format!("child counts {counts:?}"));

    report.compile(&CompileCheck::new(
        "check3/scope-rc-not-send",
        "check3_scope_rc_not_send.rs",
        &["error[E0277]: `Rc<i32>` cannot be sent between threads safely", "within the type `send::Scope<Rc<i32>>`"],
    ));
    report.compile(&CompileCheck::new(
        "check3/child-must-be-send",
        "check3_child_must_be_send.rs",
        &["error[E0277]: `Rc<String>` cannot be sent between threads safely"],
    ));
    report.compile(&CompileCheck::new(
        "check3/constructor-must-be-send-sync",
        "check3_ctor_must_be_send_sync.rs",
        &[
            "error[E0277]: `Rc<String>` cannot be sent between threads safely",
            "error[E0277]: `Rc<String>` cannot be shared between threads safely",
        ],
    ));
    report.compile(&CompileCheck::new(
        "check3/not-impl-assertion-is-not-vacuous",
        "check3_not_impl_trick.rs",
        &["error[E0283]: type annotations needed"],
    ));
    report.result(
        "check3/static",
        "src/assertions.rs holds: send::Dependencies (and Arc of it) Send + Sync; Scope<T>: Send for all T: Send; \
         Scope<Rc<i32>>, Scope<*const u8>, Scope<Box<dyn Any>> not Send; Scope<i32> not Sync",
    );
    report.finish();
}

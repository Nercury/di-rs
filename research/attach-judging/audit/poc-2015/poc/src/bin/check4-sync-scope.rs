//! Check 4: `Scope<T>: Sync` without requiring every child to be `Sync`, with zero `unsafe` here.
//! Options compared: children behind `std::sync::Mutex` (`src/sync_via_mutex.rs`), behind
//! `sync_wrapper::SyncWrapper` (`src/sync_via_wrapper.rs`), behind `std::sync::SyncView` (compile
//! check only: unstable on stable 1.100, stable from 1.101), and not wrapping at all but sharing only
//! `&scope.obj`. The `Sync`/`Send` claims for the wrappers are static assertions in
//! `src/assertions.rs`; here they are exercised with a child that is `Send` but not `Sync`.

use std::any::Any;
use std::cell::Cell;
use std::mem::size_of;
use std::sync::{Arc, Mutex};
use std::thread;

use poc2015::harness::{Build, CompileCheck, Report};
use poc2015::send::{self, Dependencies};
use poc2015::sync_via_mutex::MutexScope;
use poc2015::sync_via_wrapper::WrapperScope;

/// `Send` but not `Sync`, like most single-owner state.
struct Counter(#[allow(dead_code)] Cell<u32>);

type Children = Vec<Box<dyn Any + Send>>;

/// Reads `obj` from several threads through one `Arc`, which needs `S: Send + Sync`.
fn read_from_threads<S: Send + Sync + 'static>(scope: Arc<S>, read: fn(&S) -> u64) -> Vec<u64> {
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let scope = Arc::clone(&scope);
            thread::spawn(move || read(&scope))
        })
        .collect();
    handles.into_iter().map(|h| h.join().unwrap()).collect()
}

fn main() {
    let mut report = Report::default();

    let mut deps = Dependencies::new();
    deps.on_one(|_, _: &u64| Counter(Cell::new(0)));
    deps.on_one(|_, _: &u64| Counter(Cell::new(1)));

    report.result(
        "check4/sizes",
        format!(
            "size_of: send::Scope<u64> = {}, MutexScope<u64> = {}, WrapperScope<u64> = {}; Vec<Box<dyn Any + Send>> = {}, Mutex<that Vec> = {}",
            size_of::<send::Scope<u64>>(),
            size_of::<MutexScope<u64>>(),
            size_of::<WrapperScope<u64>>(),
            size_of::<Children>(),
            size_of::<Mutex<Children>>(),
        ),
    );

    let mutex_scope: MutexScope<u64> = deps.create_dependencies(7u64).into();
    let locked_count = mutex_scope.child_count();
    let reads = read_from_threads(Arc::new(mutex_scope), |s| s.obj);
    report.check(
        "check4/mutex-scope-shared",
        reads == [7; 8] && locked_count == 2,
        format!("Arc<MutexScope<u64>> with 2 Send-only children read by 8 threads: {reads:?}; counting children through &self takes the lock"),
    );

    let mut wrapper_scope: WrapperScope<u64> = deps.create_dependencies(7u64).into();
    let exclusive_count = wrapper_scope.child_count_mut();
    let reads = read_from_threads(Arc::new(wrapper_scope), |s| s.obj);
    report.check(
        "check4/sync-wrapper-scope-shared",
        reads == [7; 8] && exclusive_count == 2,
        format!("Arc<WrapperScope<u64>> with 2 Send-only children read by 8 threads: {reads:?}; children reachable only through &mut"),
    );

    // No wrapper: `send::Scope<u64>` is not `Sync`, but borrowing just its object into scoped
    // threads needs only `u64: Sync`. This covers sharing that is bounded by a borrow, not `Arc`.
    let plain = deps.create_dependencies(7u64);
    let obj = &plain.obj;
    let reads: Vec<u64> = thread::scope(|s| {
        let handles: Vec<_> = (0..8).map(|_| s.spawn(move || *obj)).collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    report.check("check4/borrow-obj-without-wrapper", reads == [7; 8], format!("&send::Scope<u64>.obj read by 8 scoped threads: {reads:?}"));

    report.compile(&CompileCheck::new(
        "check4/send-scope-not-sync",
        "check4_send_scope_not_sync.rs",
        &["error[E0277]: `(dyn Any + Send + 'static)` cannot be shared between threads safely"],
    ));
    report.compile(&CompileCheck {
        id: "check4/sync-view-stable-vs-nightly",
        fixture: "check4_sync_view.rs",
        crate_type: "lib",
        rejected: Build { toolchain: Some("stable"), args: &["--edition", "2024"] },
        control: Build { toolchain: Some("nightly"), args: &["--edition", "2024"] },
        expect: &["error[E0658]: use of unstable library feature `exclusive_wrapper`"],
        run_control: false,
    });
    report.finish();
}

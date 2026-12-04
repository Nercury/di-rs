// Check 4, option `std::sync::SyncView` (the unstable `std::sync::Exclusive`, renamed): a scope whose
// children sit in a `SyncView` is `Sync` exactly when its object is, children stay `Send`-only, and
// the wrapper adds no size. Rejected build: stable 1.100, where `SyncView` is still unstable
// (feature `exclusive_wrapper`). Control: the nightly toolchain, where it is stable since 1.101.0.
#![allow(dead_code)]

use std::any::Any;
use std::cell::Cell;
use std::mem::size_of;
use std::sync::{Arc, SyncView};
use std::thread;

#[path = "../src/send.rs"]
mod send;

pub struct SyncViewScope<T> {
    pub obj: T,
    childs: SyncView<Vec<Box<dyn Any + Send>>>,
}

impl<T> From<send::Scope<T>> for SyncViewScope<T> {
    fn from(scope: send::Scope<T>) -> Self {
        let (obj, childs) = scope.into_parts();
        SyncViewScope { obj, childs: SyncView::new(childs) }
    }
}

impl<T> SyncViewScope<T> {
    /// Only exclusive access reaches the children.
    pub fn child_count_mut(&mut self) -> usize {
        self.childs.as_mut().len()
    }
}

const fn assert_send<T: Send>() {}
const fn assert_sync<T: Sync>() {}

const fn sync_when_t_is_sync<T: Sync>() {
    assert_sync::<SyncViewScope<T>>();
}
const fn send_when_t_is_send<T: Send>() {
    assert_send::<SyncViewScope<T>>();
}

// No size overhead over the plain `Vec` of the thread-safe variant.
const _: () = assert!(size_of::<SyncViewScope<u64>>() == size_of::<send::Scope<u64>>());

/// `Send` but not `Sync`.
struct Counter(Cell<u32>);

pub fn share() -> u64 {
    let mut deps = send::Dependencies::new();
    deps.on_one(|_, _: &u64| Counter(Cell::new(0)));
    let scope: Arc<SyncViewScope<u64>> = Arc::new(deps.create_dependencies(7u64).into());
    let reader = {
        let scope = Arc::clone(&scope);
        thread::spawn(move || scope.obj)
    };
    reader.join().unwrap() + scope.obj
}

// Check 2: the PoC's `Dependencies` and `Scope<T>` are not `Sync`.
// Rejected build: the probes are the PoC types. Control (`--cfg control`): the marker-bounded `send`
// registry and the mutex-wrapped scope of check 4, which must compile.
#![allow(dead_code)]

#[path = "../src/original.rs"]
mod original;
#[path = "../src/send.rs"]
mod send;
#[path = "../src/sync_via_mutex.rs"]
mod sync_via_mutex;

#[cfg(not(control))]
type DepsProbe = original::Dependencies;
#[cfg(not(control))]
type ScopeProbe = original::Scope<i32>;

#[cfg(control)]
type DepsProbe = send::Dependencies;
#[cfg(control)]
type ScopeProbe = sync_via_mutex::MutexScope<i32>;

fn assert_sync<T: Sync>() {}

pub fn probes() {
    assert_sync::<DepsProbe>();
    assert_sync::<ScopeProbe>();
}

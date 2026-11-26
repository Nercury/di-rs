//! Control for h_two_failing_bounds, differing only in the shared pointer: the closure captures
//! an `Arc<u32>` and returns an `Arc<u32>`, so `F: Send` and `T: Send` both hold and the same
//! `register` call compiles on stable 1.100 and nightly 1.102, with either trait solver.
//@ type: lib
//@ stable: ok
//@ nightly: ok
//@ nightly[-Znext-solver=coherence]: ok

use std::sync::Arc;

pub fn register<F, T>(ctor: F) -> T
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    ctor()
}

pub fn wire() {
    let shared: Arc<u32> = Arc::new(5);
    let _value = register(move || Arc::clone(&shared));
}

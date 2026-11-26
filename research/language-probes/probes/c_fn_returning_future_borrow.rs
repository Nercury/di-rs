//! Before async closures, constructor parameters were typed `F: Fn(&Registry) -> Fut,
//! Fut: Future<Output = T>`. That signature rejects a constructor whose future borrows the
//! registry argument, because `Fut` is one type that cannot depend on the argument's lifetime.
//! `AsyncFn(&Registry) -> T` (c_async_closure_registry) accepts the same constructor.
//@ type: lib
//@ stable: error "lifetime may not live long enough"
//@ nightly: error "lifetime may not live long enough"

use std::future::Future;

pub struct Registry {
    pub base: u64,
}

pub fn register<F, Fut>(_ctor: F)
where
    F: Fn(&Registry) -> Fut,
    Fut: Future<Output = u64>,
{
}

pub fn demo() {
    register(|registry: &Registry| async move { registry.base + 1 });
}

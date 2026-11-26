//! `Box<dyn AsyncFn() -> u32>` is rejected: the async closure traits are not dyn compatible, so
//! async constructors cannot be stored as `dyn AsyncFn` trait objects.
//@ type: lib
//@ stable: error[E0038] "the trait is not dyn compatible because it contains generic associated type `CallRefFuture`"
//@ nightly: error[E0038] "the trait is not dyn compatible because it contains generic associated type `CallRefFuture`"

pub fn erase(ctor: impl AsyncFn() -> u32 + 'static) -> Box<dyn AsyncFn() -> u32> {
    Box::new(ctor)
}

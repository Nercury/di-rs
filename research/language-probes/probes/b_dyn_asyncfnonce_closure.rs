//! `Box<dyn AsyncFnOnce() -> u32>` is checked separately from `dyn AsyncFn`: `AsyncFnOnce` has no
//! lifetime-generic associated type, but its future type is an associated type the trait object
//! would have to name.
//@ type: lib
//@ stable: error[E0191] "the value of the associated type `CallOnceFuture` in `AsyncFnOnce()` must be specified"
//@ nightly: error[E0191] "the value of the associated type `CallOnceFuture` in `AsyncFnOnce()` must be specified"

pub fn erase_once(ctor: impl AsyncFnOnce() -> u32 + 'static) -> Box<dyn AsyncFnOnce() -> u32> {
    Box::new(ctor)
}

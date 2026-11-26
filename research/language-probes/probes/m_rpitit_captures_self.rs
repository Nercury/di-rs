//! Contrast for m_precise_capturing_rpitit: without `use<..>`, an edition-2024 RPITIT future
//! captures the `&self` lifetime, so generic code cannot treat it as `'static`, even when the
//! implementation copies everything it needs out of `self`.
//@ type: lib
//@ stable: error[E0521] "argument requires that `'1` must outlive `'static`"
//@ nightly: error[E0521] "argument requires that `'1` must outlive `'static`"

use std::future::Future;

pub trait Factory: Send + Sync + 'static {
    fn make(&self) -> impl Future<Output = u32> + Send;
}

fn require_static<T: 'static>(value: T) -> T {
    value
}

pub fn detach<F: Factory>(factory: &F) -> impl Future<Output = u32> + Send + 'static + use<F> {
    require_static(factory.make())
}

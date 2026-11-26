//! Stable workaround for constructors whose futures both borrow `&Registry` and are `Send`: a
//! helper trait `CtorFn<'r, T>` implemented for every `F: Fn(&'r Registry) -> Fut` with
//! `Fut: Future<Output = T> + Send + 'r`, bounded as `for<'r> CtorFn<'r, T>`. An `async fn`
//! item satisfies it (its signature is higher-ranked over the borrow), so erasure into
//! `Pin<Box<dyn Future + Send>>` works without nightly. Closures: see c_send_ctor_closure.
//@ type: lib
//@ stable: ok
//@ nightly: ok

use std::future::Future;
use std::pin::Pin;

pub struct Registry {
    pub base: u64,
}

pub trait CtorFn<'r, T>: Fn(&'r Registry) -> <Self as CtorFn<'r, T>>::Fut {
    type Fut: Future<Output = T> + Send + 'r;
}

impl<'r, T, F, Fut> CtorFn<'r, T> for F
where
    F: Fn(&'r Registry) -> Fut,
    Fut: Future<Output = T> + Send + 'r,
{
    type Fut = Fut;
}

pub type SendBoxFuture<'r, T> = Pin<Box<dyn Future<Output = T> + Send + 'r>>;
pub type ErasedCtor<T> = Box<dyn for<'r> Fn(&'r Registry) -> SendBoxFuture<'r, T> + Send + Sync>;

pub fn erase<T: 'static, F>(ctor: F) -> ErasedCtor<T>
where
    F: for<'r> CtorFn<'r, T> + Send + Sync + 'static,
{
    Box::new(move |registry| Box::pin(ctor(registry)))
}

async fn plus_one(registry: &Registry) -> u64 {
    registry.base + 1
}

pub fn demo() -> ErasedCtor<u64> {
    erase(plus_one)
}

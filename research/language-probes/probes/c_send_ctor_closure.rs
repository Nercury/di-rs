//! The `CtorFn<'r, T>` workaround from c_send_ctor_fn_item does not accept a closure returning
//! `async move { .. }` that borrows the argument: the closure's return type is inferred as one
//! type, so it cannot depend on the higher-ranked borrow. Users would have to write `async fn`
//! items, or the registry must accept `AsyncFn` and give up `Send` (c_asyncfn_send_erasure).
//@ type: lib
//@ stable: error "lifetime may not live long enough"
//@ nightly: error "lifetime may not live long enough"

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

pub fn demo() -> ErasedCtor<u64> {
    erase(|registry: &Registry| async move { registry.base + 1 })
}

//! The nightly fix for c_asyncfn_send_erasure: with `async_fn_traits` the closure's future type
//! `<F as AsyncFnMut<(&Registry,)>>::CallRefFuture<'a>` can be named and bounded `Send` in a
//! higher-ranked where-clause, and a concrete async closure satisfies that bound. The
//! angle-bracket form needs `unboxed_closures` too: the parenthesized `AsyncFnMut(&Registry)`
//! sugar implies an `Output = ()` constraint, which is rejected in a qualified path (E0229).
//@ type: lib
//@ stable: error[E0658] "use of unstable library feature `async_fn_traits`"
//@ nightly: error[E0658] "use of unstable library feature `async_fn_traits`"
//@ nightly+gate: ok

#![cfg_attr(nightly_probe, feature(async_fn_traits, unboxed_closures))]

use std::any::Any;
use std::future::Future;
use std::marker::PhantomData;
use std::ops::AsyncFnMut;
use std::pin::Pin;

pub struct Registry;

type SendBoxFuture<'r, T> = Pin<Box<dyn Future<Output = T> + Send + 'r>>;

pub trait ErasedCtor: Send + Sync {
    fn construct<'r>(&'r self, registry: &'r Registry) -> SendBoxFuture<'r, Box<dyn Any + Send>>;
}

pub struct AsyncCtor<F, T> {
    f: F,
    output: PhantomData<fn() -> T>,
}

impl<F, T> ErasedCtor for AsyncCtor<F, T>
where
    F: AsyncFn(&Registry) -> T + Send + Sync,
    for<'a, 'r> <F as AsyncFnMut<(&'r Registry,)>>::CallRefFuture<'a>: Send,
    T: Send + 'static,
{
    fn construct<'r>(&'r self, registry: &'r Registry) -> SendBoxFuture<'r, Box<dyn Any + Send>> {
        Box::pin(async move { Box::new((self.f)(registry).await) as Box<dyn Any + Send> })
    }
}

/// A concrete async closure satisfies the higher-ranked `Send` bound.
pub fn erase_concrete() -> Box<dyn ErasedCtor> {
    Box::new(AsyncCtor { f: async |_: &Registry| 42u64, output: PhantomData })
}

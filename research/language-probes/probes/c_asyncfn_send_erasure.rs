//! A multi-threaded registry needs erased constructors that return
//! `Pin<Box<dyn Future + Send>>`. With an `AsyncFn(&Registry) -> T` parameter, generic code
//! cannot prove that the closure's future is `Send` on stable (the future type,
//! `AsyncFnMut::CallRefFuture`, cannot be named or bounded), so the erasure is rejected, even
//! though concrete closures would produce `Send` futures.
//@ type: lib
//@ stable: error "future cannot be sent between threads safely" "the trait `Send` is not implemented for `<F as AsyncFnMut<(&Registry,)>>::CallRefFuture<'_>`"
//@ nightly: error "future cannot be sent between threads safely" "the trait `Send` is not implemented for `<F as AsyncFnMut<(&Registry,)>>::CallRefFuture<'_>`"

use std::any::Any;
use std::future::Future;
use std::marker::PhantomData;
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
    T: Send + 'static,
{
    fn construct<'r>(&'r self, registry: &'r Registry) -> SendBoxFuture<'r, Box<dyn Any + Send>> {
        Box::pin(async move { Box::new((self.f)(registry).await) as Box<dyn Any + Send> })
    }
}

//! Async constructors: the trait form of one async mod, and the erased form in which the
//! registry keeps every async mod.

use std::error::Error as StdError;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;

use crate::error::{Error, Place};
use crate::{Cx, Link, link};

/// An async constructor written as an impl: the value holds what the constructor needs, and
/// `construct` is written as an `async fn`. Registered with
/// [`Builder::attach_async_mod`](crate::Builder::attach_async_mod).
///
/// A plugin can be its own async mod: its fields are the configuration, read by `construct`
/// without captures.
///
/// ```
/// use std::convert::Infallible;
///
/// use di::{AsyncMod, Builder, Cx, Plugin};
///
/// struct Window;
/// struct Dictionary { lang: String }
///
/// pub struct FetchPlugin { pub lang: String }
///
/// impl AsyncMod<Window> for FetchPlugin {
///     type Child = Dictionary;
///     type Error = Infallible;
///
///     async fn construct(&self, _: Cx<'_>, _: &mut Window) -> Result<Dictionary, Infallible> {
///         Ok(Dictionary { lang: self.lang.clone() })
///     }
/// }
///
/// impl Plugin for FetchPlugin {
///     fn register(self, builder: &mut Builder) {
///         builder.attach_async_mod(self);
///     }
/// }
///
/// let mut builder = Builder::new();
/// builder.add(FetchPlugin { lang: "en".to_string() });
/// let registry = builder.build();
/// // A window is created with `registry.cx().create_async(Window).await`.
/// ```
pub trait AsyncMod<P>: Send + Sync + 'static {
    /// What the mod attaches.
    type Child: 'static;
    /// What it may fail with; `std::convert::Infallible` if it cannot fail.
    type Error: StdError + Send + Sync + 'static;

    /// Runs for every `P` created through [`Cx::create_async`].
    fn construct(
        &self,
        cx: Cx<'_>,
        parent: &mut P,
    ) -> impl Future<Output = Result<Self::Child, Self::Error>>;
}

/// One registered async mod of `P` in erased form. Not a `dyn Fn`: the future borrows the
/// constructor, which the return type of an `Fn` cannot name.
pub(crate) trait AsyncRun<P>: Send + Sync {
    fn run<'a>(&'a self, cx: Cx<'a>, parent: &'a mut P) -> BoxFuture<'a>;
}

/// The future of one run of an async mod: one allocation per run.
pub(crate) type BoxFuture<'a> = Pin<Box<dyn Future<Output = Result<Link, Error>> + 'a>>;

/// An async closure registered with [`Builder::attach_async`](crate::Builder::attach_async).
pub(crate) struct AsyncClosure<F, C> {
    pub(crate) constructor: F,
    pub(crate) types: PhantomData<fn() -> C>,
}

impl<P, C: 'static, F> AsyncRun<P> for AsyncClosure<F, C>
where
    F: AsyncFn(Cx<'_>, &mut P) -> C + Send + Sync,
{
    fn run<'a>(&'a self, cx: Cx<'a>, parent: &'a mut P) -> BoxFuture<'a> {
        Box::pin(async move { Ok(link((self.constructor)(cx, parent).await)) })
    }
}

/// An async closure registered with
/// [`Builder::try_attach_async`](crate::Builder::try_attach_async), and the place of that call.
pub(crate) struct TryAsyncClosure<F, C, E> {
    pub(crate) constructor: F,
    pub(crate) site: Place,
    pub(crate) types: PhantomData<fn() -> (C, E)>,
}

impl<P: 'static, C: 'static, E, F> AsyncRun<P> for TryAsyncClosure<F, C, E>
where
    E: StdError + Send + Sync + 'static,
    F: AsyncFn(Cx<'_>, &mut P) -> Result<C, E> + Send + Sync,
{
    fn run<'a>(&'a self, cx: Cx<'a>, parent: &'a mut P) -> BoxFuture<'a> {
        Box::pin(async move {
            match (self.constructor)(cx, parent).await {
                Ok(child) => Ok(link(child)),
                Err(error) => Err(Error::new::<P, C, E>(error, self.site)),
            }
        })
    }
}

/// A constructor registered with
/// [`Builder::attach_async_mod`](crate::Builder::attach_async_mod), and the place of that call.
pub(crate) struct ByImpl<M>(pub(crate) M, pub(crate) Place);

impl<P: 'static, M: AsyncMod<P>> AsyncRun<P> for ByImpl<M> {
    fn run<'a>(&'a self, cx: Cx<'a>, parent: &'a mut P) -> BoxFuture<'a> {
        Box::pin(async move {
            match self.0.construct(cx, parent).await {
                Ok(child) => Ok(link(child)),
                Err(error) => Err(Error::new::<P, M::Child, M::Error>(error, self.1)),
            }
        })
    }
}

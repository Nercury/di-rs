//! A registration trait for the new di: can a mod crate and a base crate be written so that the
//! parameters a registry gains later (an error type here, a thread mode later) do NOT appear in
//! their signatures?
//!
//! The earlier probe (../../evolution/single/registrar.rs) showed it on a toy registry without
//! hooks. This is the real thing: the traits are implemented for `di-fallible`'s `Builder<X>`,
//! `Attached<'_, P, C, X>` and `Cx<'_, X>` for every error type `X`, through their public API.
//!
//! - [`Registrar`]: what a mod crate registers into, `fn register(r: &mut impl Registrar)`.
//! - [`Attach`]: the handle `attach` returns, on which the mod registers its hooks.
//! - [`Context`]: what constructors, hooks and the base crate's behaviour take instead of
//!   `di::Cx<'_>`: it creates and it emits.

#![forbid(unsafe_code)]

use di::{Event, EventMut, Scope};

/// What creates and emits. A `di::Cx<'_, X>` for any `X`.
pub trait Context: Copy {
    /// What a create through this context may fail with; `!` if nothing can.
    type Error: 'static;

    fn try_create<P: 'static>(self, parent: P) -> Result<Scope<P>, Self::Error>;

    fn emit<E: Event>(self, scope: &Scope<E::Parent>, args: &mut E::Args<'_>);

    fn emit_mut<E: EventMut>(self, scope: &mut Scope<E::Parent>, args: &mut E::Args<'_>);
}

impl<X: 'static> Context for di::Cx<'_, X> {
    type Error = X;

    fn try_create<P: 'static>(self, parent: P) -> Result<Scope<P>, X> {
        di::Cx::try_create(self, parent)
    }

    #[inline]
    fn emit<E: Event>(self, scope: &Scope<E::Parent>, args: &mut E::Args<'_>) {
        scope.emit::<E>(self, args);
    }

    #[inline]
    fn emit_mut<E: EventMut>(self, scope: &mut Scope<E::Parent>, args: &mut E::Args<'_>) {
        scope.emit_mut::<E>(self, args);
    }
}

/// A context whose creates cannot fail: the infallible create of step 1, for callers that hold
/// such a context. Anything generic over [`Context`] has `try_create` only.
pub trait Infallible: Context<Error = !> {
    fn create<P: 'static>(self, parent: P) -> Scope<P> {
        let Ok(scope) = self.try_create(parent);
        scope
    }
}

impl<T: Context<Error = !>> Infallible for T {}

/// What a mod crate registers into. Written once, implemented by every flavour of builder.
pub trait Registrar {
    /// What a create through the registry being built may fail with.
    type Error: 'static;

    /// What constructors and hooks receive.
    type Cx<'a>: Context<Error = Self::Error>;

    /// The handle of a registered mod.
    type Attached<'b, P: 'static, C: 'static>: Attach<P, C, Registrar = Self>
    where
        Self: 'b;

    /// A mod of `P` whose constructor cannot fail.
    #[track_caller]
    fn attach<P: 'static, C: 'static>(
        &mut self,
        constructor: impl for<'a> Fn(Self::Cx<'a>, &mut P) -> C + 'static,
    ) -> Self::Attached<'_, P, C>;

    /// A mod of `P` whose constructor may fail with an error of its own.
    #[track_caller]
    fn try_attach<P: 'static, C: 'static, Y>(
        &mut self,
        constructor: impl for<'a> Fn(Self::Cx<'a>, &mut P) -> Result<C, Y> + 'static,
    ) -> Self::Attached<'_, P, C>
    where
        Self::Error: From<Y>;

    /// A hook of the shared event `E` without a child.
    fn on<E: Event>(&mut self, hook: impl for<'a> Fn(Self::Cx<'a>, &E::Parent, &mut E::Args<'_>) + 'static);

    /// A hook of the exclusive event `E` without a child.
    fn on_mut<E: EventMut>(&mut self, hook: impl for<'a> Fn(Self::Cx<'a>, &mut E::Parent, &mut E::Args<'_>) + 'static);
}

/// The mod that [`Registrar::attach`] registered: registers the hooks that get its child.
pub trait Attach<P, C>: Sized {
    type Registrar: Registrar + ?Sized;

    fn on<E: Event<Parent = P>>(
        self,
        hook: impl for<'a> Fn(<Self::Registrar as Registrar>::Cx<'a>, &P, &C, &mut E::Args<'_>) + 'static,
    ) -> Self;

    fn on_mut<E: EventMut<Parent = P>>(
        self,
        hook: impl for<'a> Fn(<Self::Registrar as Registrar>::Cx<'a>, &mut P, &mut C, &mut E::Args<'_>) + 'static,
    ) -> Self;
}

impl<X: 'static> Registrar for di::Builder<X> {
    type Error = X;
    type Cx<'a> = di::Cx<'a, X>;
    type Attached<'b, P: 'static, C: 'static> = di::Attached<'b, P, C, X>;

    fn attach<P: 'static, C: 'static>(
        &mut self,
        constructor: impl for<'a> Fn(di::Cx<'a, X>, &mut P) -> C + 'static,
    ) -> di::Attached<'_, P, C, X> {
        di::Builder::attach(self, constructor)
    }

    fn try_attach<P: 'static, C: 'static, Y>(
        &mut self,
        constructor: impl for<'a> Fn(di::Cx<'a, X>, &mut P) -> Result<C, Y> + 'static,
    ) -> di::Attached<'_, P, C, X>
    where
        X: From<Y>,
    {
        di::Builder::try_attach(self, constructor)
    }

    fn on<E: Event>(&mut self, hook: impl for<'a> Fn(di::Cx<'a, X>, &E::Parent, &mut E::Args<'_>) + 'static) {
        di::Builder::on::<E>(self, hook);
    }

    fn on_mut<E: EventMut>(
        &mut self,
        hook: impl for<'a> Fn(di::Cx<'a, X>, &mut E::Parent, &mut E::Args<'_>) + 'static,
    ) {
        di::Builder::on_mut::<E>(self, hook);
    }
}

impl<P: 'static, C: 'static, X: 'static> Attach<P, C> for di::Attached<'_, P, C, X> {
    type Registrar = di::Builder<X>;

    fn on<E: Event<Parent = P>>(
        self,
        hook: impl for<'a> Fn(di::Cx<'a, X>, &P, &C, &mut E::Args<'_>) + 'static,
    ) -> Self {
        di::Attached::on::<E>(self, hook)
    }

    fn on_mut<E: EventMut<Parent = P>>(
        self,
        hook: impl for<'a> Fn(di::Cx<'a, X>, &mut P, &mut C, &mut E::Args<'_>) + 'static,
    ) -> Self {
        di::Attached::on_mut::<E>(self, hook)
    }
}

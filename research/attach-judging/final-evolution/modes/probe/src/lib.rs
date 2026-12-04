//! A registration trait over `di-modes`: can ONE mod crate serve every thread mode?
//!
//! Not through `Builder<M>::attach` with a generic `M`: whether a closure fits depends on the
//! mode, and that bound cannot be written for a closure (fixture `modes_generic_mod`). It can
//! through a trait whose methods state the strictest bound a registry may ask of a closure,
//! `Send + Sync`, once and for every mode. That is the price of a portable mod: its registered
//! closures capture nothing that is thread-bound, also in an app that has one thread. What the
//! mod's child may be still depends on the mode, and a child type has a name, so the mod states
//! it as a bound of its own: `where Logger: Rides<R::Child>`.
//!
//! The trait is implemented per mode. A blanket `impl<M: Mode> Registrar for Builder<M>` does
//! not compile, for the reason a generic mod does not.

#![forbid(unsafe_code)]

use di::{Event, EventMut, Rides};

/// What a portable mod crate registers into.
pub trait Registrar {
    /// How the scopes of this registry keep their children.
    type Child: ?Sized;

    /// What constructors and hooks receive.
    type Cx<'a>: Copy;

    /// The handle of a registered mod.
    type Attached<'b, P: 'static, C: 'static>: Attach<P, C, Registrar = Self>
    where
        Self: 'b;

    #[track_caller]
    fn attach<P: 'static, C: Rides<Self::Child>>(
        &mut self,
        constructor: impl for<'a> Fn(Self::Cx<'a>, &mut P) -> C + Send + Sync + 'static,
    ) -> Self::Attached<'_, P, C>;
}

/// The mod that [`Registrar::attach`] registered: registers the hooks that get its child.
pub trait Attach<P, C>: Sized {
    type Registrar: Registrar + ?Sized;

    fn on<E: Event<Parent = P>>(
        self,
        hook: impl for<'a> Fn(<Self::Registrar as Registrar>::Cx<'a>, &P, &C, &mut E::Args<'_>) + Send + Sync + 'static,
    ) -> Self;

    fn on_mut<E: EventMut<Parent = P>>(
        self,
        hook: impl for<'a> Fn(<Self::Registrar as Registrar>::Cx<'a>, &mut P, &mut C, &mut E::Args<'_>)
        + Send
        + Sync
        + 'static,
    ) -> Self;
}

macro_rules! registrar {
    ($mode:ty) => {
        impl Registrar for di::Builder<$mode> {
            type Child = <$mode as di::Mode>::Child;
            type Cx<'a> = di::Cx<'a, $mode>;
            type Attached<'b, P: 'static, C: 'static> = di::Attached<'b, P, C, $mode>;

            fn attach<P: 'static, C: Rides<Self::Child>>(
                &mut self,
                constructor: impl for<'a> Fn(di::Cx<'a, $mode>, &mut P) -> C + Send + Sync + 'static,
            ) -> di::Attached<'_, P, C, $mode> {
                di::Builder::attach(self, constructor)
            }
        }

        impl<P: 'static, C: 'static> Attach<P, C> for di::Attached<'_, P, C, $mode> {
            type Registrar = di::Builder<$mode>;

            fn on<E: Event<Parent = P>>(
                self,
                hook: impl for<'a> Fn(di::Cx<'a, $mode>, &P, &C, &mut E::Args<'_>) + Send + Sync + 'static,
            ) -> Self {
                di::Attached::on::<E>(self, hook)
            }

            fn on_mut<E: EventMut<Parent = P>>(
                self,
                hook: impl for<'a> Fn(di::Cx<'a, $mode>, &mut P, &mut C, &mut E::Args<'_>) + Send + Sync + 'static,
            ) -> Self {
                di::Attached::on_mut::<E>(self, hook)
            }
        }
    };
}

registrar!(di::Local);
registrar!(di::Islands);
registrar!(di::Sendable);

//! Variant of the static `di`: the app declares the parent types, and no index parameter exists.
//!
//! In `di` a crate's registration declares its parent types, and the registry finds a parent's
//! slot through an inferred index type. Here the app lists the parent types once:
//!
//! ```
//! # use di_declared as di;
//! # pub struct Window; pub struct StatusBar;
//! di::registry! {
//!     pub struct App {
//!         window: Window,
//!         status_bar: StatusBar,
//!     }
//! }
//! # let _ = App::new();
//! ```
//!
//! The macro defines `App<W = (), S = ()>` with one field per parent, holding that parent's mods,
//! and implements [`Create`] and [`Push`] for each parent directly on it. The trait system is then
//! the lookup, so:
//!
//! - `Create<P>` and `Mod<P, C>` have no index parameter:
//!   `fn open_window<C: Create<Window>>(cx: &C, ..)`, `impl<C: Create<StatusBar>> Mod<Window, C> for ..`.
//! - A missing parent is one unsatisfied bound with a custom message, a parent listed twice is
//!   E0119 (conflicting impls) at the macro call, and nothing is ever ambiguous.
//! - The price: the app names every parent type of every crate it composes. A library that adds a
//!   parent type breaks its apps until they list it, where in `di` the library's own registration
//!   declares it. Mods still register themselves: registrations are the same [`Attach`] values.
//!
//! Everything else ([`Mods`], [`Scope`], drop order, hook traits in the parent's crate) is as in
//! `di`. `tests/editor.rs` is the editor scenario on this variant; `cargo +stable run --release
//! -p scale` compares compile time and code size of both.

#![no_std]
#![forbid(unsafe_code)]

use core::marker::PhantomData;
use core::ops::{Deref, DerefMut};

/// A mod of the parent type `P`, usable in a registry of type `C`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is registered as a mod of `{P}` but is not one in this registry",
    label = "`{Self}` does not implement `Mod<{P}, _>` here"
)]
pub trait Mod<P, C> {
    type Child;
    fn attach(&self, parent: &mut P, cx: &C) -> Self::Child;
}

/// The mods of one parent type, last registered first: `()` or `(mod, earlier mods)`.
pub trait Mods<P, C> {
    type Children;
    fn attach(&self, parent: &mut P, cx: &C) -> Self::Children;
}

impl<P, C> Mods<P, C> for () {
    type Children = ();

    fn attach(&self, _parent: &mut P, _cx: &C) {}
}

impl<P, C, M, Earlier> Mods<P, C> for (M, Earlier)
where
    Earlier: Mods<P, C>,
    M: Mod<P, C>,
{
    type Children = (M::Child, Earlier::Children);

    fn attach(&self, parent: &mut P, cx: &C) -> Self::Children {
        let earlier = self.1.attach(parent, cx);
        let child = self.0.attach(parent, cx);
        (child, earlier)
    }
}

/// A registry that can create `P` with its mods. Implemented by [`registry!`] for each parent.
#[diagnostic::on_unimplemented(
    message = "`{P}` is not a parent type of this registry",
    label = "this registry cannot create `{P}`",
    note = "add a field for `{P}` to the `di::registry!` declaration of the app"
)]
pub trait Create<P> {
    type Children;
    fn create(&self, parent: P) -> Scope<P, Self::Children>;
}

/// A registry with a slot for `P`: adds the mod `M` to it. Implemented by [`registry!`].
#[diagnostic::on_unimplemented(
    message = "`{M}` is registered as a mod of `{P}`, which is not a parent type of this registry",
    label = "no field for `{P}` in the app's registry",
    note = "add a field for `{P}` to the `di::registry!` declaration of the app"
)]
pub trait Push<P, M> {
    type Out;
    fn push(self, the_mod: M) -> Self::Out;
}

/// Something a crate asks to have registered: [`Attach`], `()`, or a pair of registrations.
pub trait Register<R> {
    type Out;
    fn register(self, registry: R) -> Self::Out;
}

/// Registration of `M` as a mod of the parent type `P`.
pub struct Attach<P, M> {
    the_mod: M,
    parent: PhantomData<fn(P)>,
}

pub fn attach<P, M>(the_mod: M) -> Attach<P, M> {
    Attach { the_mod, parent: PhantomData }
}

impl<P, M, R> Register<R> for Attach<P, M>
where
    R: Push<P, M>,
{
    type Out = R::Out;

    fn register(self, registry: R) -> Self::Out {
        registry.push(self.the_mod)
    }
}

impl<R> Register<R> for () {
    type Out = R;

    fn register(self, registry: R) -> R {
        registry
    }
}

impl<A, B, R, Mid> Register<R> for (A, B)
where
    A: Register<R, Out = Mid>,
    B: Register<Mid>,
{
    type Out = B::Out;

    fn register(self, registry: R) -> Self::Out {
        self.1.register(self.0.register(registry))
    }
}

/// A parent together with the children its mods attached. Children drop first, last attached
/// first; then the parent.
pub struct Scope<P, K> {
    children: K,
    parent: P,
}

impl<P, K> Scope<P, K> {
    /// For the code [`registry!`] generates.
    #[doc(hidden)]
    pub fn from_parts(parent: P, children: K) -> Self {
        Scope { children, parent }
    }

    pub fn parts(&self) -> (&P, &K) {
        (&self.parent, &self.children)
    }

    pub fn parts_mut(&mut self) -> (&mut P, &mut K) {
        (&mut self.parent, &mut self.children)
    }

    pub fn into_parent(self) -> P {
        let Scope { children, parent } = self;
        drop(children);
        parent
    }
}

impl<P, K> Deref for Scope<P, K> {
    type Target = P;

    fn deref(&self) -> &P {
        &self.parent
    }
}

impl<P, K> DerefMut for Scope<P, K> {
    fn deref_mut(&mut self) -> &mut P {
        &mut self.parent
    }
}

/// Declares the app's registry type: one field per parent type.
///
/// `struct App { window: Window, bar: StatusBar }` becomes `App<window = (), bar = ()>` whose
/// fields hold the mods of each parent; the field names double as the names of the type
/// parameters. `App::new()` is the empty registry and `.with(registration)` returns the registry
/// with the registration added, which is `App` with one type argument grown.
#[macro_export]
macro_rules! registry {
    ($(#[$meta:meta])* $vis:vis struct $name:ident { $($field:ident : $parent:ty),* $(,)? }) => {
        $(#[$meta])*
        #[allow(non_camel_case_types)]
        $vis struct $name<$($field = ()),*> {
            $($field: $field),*
        }

        impl $name {
            $vis const fn new() -> Self {
                $name { $($field: ()),* }
            }
        }

        #[allow(non_camel_case_types)]
        impl<$($field),*> $name<$($field),*> {
            $vis fn with<R: $crate::Register<Self>>(self, registration: R) -> R::Out {
                registration.register(self)
            }
        }

        $crate::registry!(@slots $name [] [$($field : $parent,)*]);
    };

    // One `Push` and one `Create` impl per field: `$before` and `$after` are the other fields.
    (@slots $name:ident [$($before:ident,)*] []) => {};
    (@slots $name:ident [$($before:ident,)*] [$field:ident : $parent:ty, $($after:ident : $after_parent:ty,)*]) => {
        #[allow(non_camel_case_types)]
        impl<$($before,)* $field, $($after,)* M> $crate::Push<$parent, M> for $name<$($before,)* $field, $($after),*> {
            type Out = $name<$($before,)* (M, $field), $($after),*>;

            fn push(self, the_mod: M) -> Self::Out {
                $name { $($before: self.$before,)* $field: (the_mod, self.$field), $($after: self.$after),* }
            }
        }

        #[allow(non_camel_case_types)]
        impl<$($before,)* $field, $($after),*> $crate::Create<$parent> for $name<$($before,)* $field, $($after),*>
        where
            $field: $crate::Mods<$parent, Self>,
        {
            type Children = <$field as $crate::Mods<$parent, Self>>::Children;

            fn create(&self, mut parent: $parent) -> $crate::Scope<$parent, Self::Children> {
                let children = $crate::Mods::attach(&self.$field, &mut parent, self);
                $crate::Scope::from_parts(parent, children)
            }
        }

        $crate::registry!(@slots $name [$($before,)* $field,] [$($after : $after_parent,)*]);
    };
}

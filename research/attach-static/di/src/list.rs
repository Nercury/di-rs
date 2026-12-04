//! The type-level lists behind [`Registry`](crate::Registry) and [`Scope`](crate::Scope).
//!
//! A list is nested pairs ending in `()`: `(c, (b, (a, ())))`, newest element first. Three lists
//! exist: the slots of a registry (one [`Slot`] per parent type), the mods inside a slot, and the
//! children inside a scope.
//!
//! Stable Rust has no way to say "this element is not the one I look for", so an element is found
//! by an extra type parameter, the index ([`Here`] or [`There`]), which the compiler infers: the
//! `Here` impl applies when the head matches, the `There` impl continues in the tail, and the
//! lookup resolves when exactly one path exists. Two matching elements make it ambiguous (E0283).
//! The same limit rules out "collect every element that matches": skipping an element would always
//! be allowed. That is why mods are grouped into their parent's slot when they are registered.

use core::marker::PhantomData;

use crate::Mod;

/// Index of the head of a list.
pub enum Here {}

/// Index of an element in the tail of a list.
pub struct There<I>(PhantomData<I>);

/// The mods registered for the parent type `P`, last registered first.
pub struct Slot<P, L> {
    mods: L,
    // `fn(P)`: a slot stores mods, never a `P`, so `P` must not decide its auto traits.
    parent: PhantomData<fn(P)>,
}

impl<P, L> Slot<P, L> {
    pub(crate) fn new(mods: L) -> Self {
        Slot { mods, parent: PhantomData }
    }
}

/// A slot list that has a slot for `P`: adds the mod `M` to it.
#[diagnostic::on_unimplemented(
    message = "`{M}` is registered as a mod of `{P}`, which is not a parent type of this registry",
    label = "no earlier registration declared `{P}` as a parent type",
    note = "the crate that defines `{P}` declares it with `di::parent::<{P}>()`; its registration has to run before the registrations of its mods"
)]
pub trait Push<P, M, I> {
    type Out;
    fn push(self, the_mod: M) -> Self::Out;
}

impl<P, M, L, Rest> Push<P, M, Here> for (Slot<P, L>, Rest) {
    type Out = (Slot<P, (M, L)>, Rest);

    fn push(self, the_mod: M) -> Self::Out {
        (Slot::new((the_mod, self.0.mods)), self.1)
    }
}

#[diagnostic::do_not_recommend]
impl<P, M, Head, Rest, I> Push<P, M, There<I>> for (Head, Rest)
where
    Rest: Push<P, M, I>,
{
    type Out = (Head, Rest::Out);

    fn push(self, the_mod: M) -> Self::Out {
        (self.0, self.1.push(the_mod))
    }
}

/// A slot list that has a slot for `P`: gives its mods.
#[diagnostic::on_unimplemented(
    message = "`{P}` is not a parent type of this registry",
    label = "this registry cannot create `{P}`",
    note = "the crate that defines `{P}` declares it with `di::parent::<{P}>()`; add that crate's registration to the registry"
)]
pub trait SlotOf<P, I> {
    type Mods;
    fn mods(&self) -> &Self::Mods;
}

impl<P, L, Rest> SlotOf<P, Here> for (Slot<P, L>, Rest) {
    type Mods = L;

    fn mods(&self) -> &L {
        &self.0.mods
    }
}

#[diagnostic::do_not_recommend]
impl<P, Head, Rest, I> SlotOf<P, There<I>> for (Head, Rest)
where
    Rest: SlotOf<P, I>,
{
    type Mods = Rest::Mods;

    fn mods(&self) -> &Self::Mods {
        self.1.mods()
    }
}

/// The mods of the parent type `P`, usable in a registry of type `C`: attaches them all.
///
/// `I` collects the index parameters of the mods (see [`Mod`]).
pub trait Mods<P, C, I> {
    /// One child per mod, last attached first.
    type Children;
    fn attach(&self, parent: &mut P, cx: &C) -> Self::Children;
}

impl<P, C> Mods<P, C, ()> for () {
    type Children = ();

    fn attach(&self, _parent: &mut P, _cx: &C) {}
}

impl<P, C, M, Earlier, IM, IE> Mods<P, C, (IM, IE)> for (M, Earlier)
where
    Earlier: Mods<P, C, IE>,
    M: Mod<P, C, IM>,
{
    type Children = (M::Child, Earlier::Children);

    fn attach(&self, parent: &mut P, cx: &C) -> Self::Children {
        // Registration order. If `M` panics, unwinding drops `earlier` (its newest child first)
        // and then the caller's parent.
        let earlier = self.1.attach(parent, cx);
        let child = self.0.attach(parent, cx);
        (child, earlier)
    }
}

/// A list of children that contains a `T`.
#[diagnostic::on_unimplemented(
    message = "no mod attached a `{T}` to this parent",
    label = "no child of type `{T}` in `{Self}`"
)]
pub trait Find<T, I> {
    fn find(&self) -> &T;
    fn find_mut(&mut self) -> &mut T;
}

impl<T, Rest> Find<T, Here> for (T, Rest) {
    fn find(&self) -> &T {
        &self.0
    }

    fn find_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

#[diagnostic::do_not_recommend]
impl<T, Head, Rest, I> Find<T, There<I>> for (Head, Rest)
where
    Rest: Find<T, I>,
{
    fn find(&self) -> &T {
        self.1.find()
    }

    fn find_mut(&mut self) -> &mut T {
        self.1.find_mut()
    }
}

//! The slot a parent embeds, and the chain of seats it owns.

use std::any::Any;
use std::mem::DropGuard;

use crate::Host;

/// The field a parent type embeds to carry its mods.
///
/// `M` is the parent's contract. With `dyn Trait`, for a trait declared next to the parent, the
/// parent's own methods call that trait on every mod: a typed slot. With `dyn Any`, the default,
/// values only ride along and are found by type: an erased slot.
///
/// A slot is one wide pointer, null while empty. Each mod is one allocation that holds the value
/// and the link to the next mod, so a parent with `k` mods that have a value costs `k`
/// allocations and a parent with none costs none.
///
/// A slot cannot be made outside this crate. [`Registry::build`](crate::Registry::build) hands
/// one to the function that makes the parent, so a parent type that keeps its slot private has
/// no value that was not built through a registry, with its mods applied once.
///
/// Mods are dropped when the slot is, last seated first. A parent declares the slot before the
/// fields its mods may have patched, so that the mods are dropped before those fields. A parent
/// with its own `Drop` impl runs that first, while the mods are still alive, unless it calls
/// [`clear`](Slot::clear) there.
pub struct Slot<M: ?Sized = dyn Any> {
    first: Link<M>,
}

pub(crate) type Link<M> = Option<Box<Seat<M>>>;

/// One mod in a slot: the value and the link to the mod seated after it, in one allocation.
///
/// `Seat<M, C>` holds a concrete `C`; `Seat<M>` is the same allocation seen through the contract.
/// The type is public only because [`Admits::erase`] names it.
pub struct Seat<M: ?Sized, C: ?Sized = M> {
    // Fields drop in declaration order, so every mod seated later is dropped before `value`.
    // Dropping a slot therefore recurses once per mod. The registry refuses to register one
    // constructor twice, which bounds the depth by the number of constructors in the program.
    next: Link<M>,
    value: C,
}

impl<M: ?Sized, C> Seat<M, C> {
    pub(crate) fn boxed(value: C) -> Box<Self> {
        Box::new(Seat { next: None, value })
    }
}

impl<M: ?Sized> Slot<M> {
    pub(crate) fn new() -> Self {
        Slot { first: None }
    }

    /// Seats a mod after the ones already there.
    pub(crate) fn push(&mut self, seat: Box<Seat<M>>) {
        let mut link = &mut self.first;
        while let Some(seated) = link {
            link = &mut seated.next;
        }
        *link = Some(seat);
    }

    pub fn is_empty(&self) -> bool {
        self.first.is_none()
    }

    /// The number of mods that have a value. Walks the chain.
    pub fn len(&self) -> usize {
        self.iter().count()
    }

    /// The mods in the order they were seated, which is the order they were registered in.
    pub fn iter(&self) -> impl Iterator<Item = &M> {
        std::iter::successors(self.first.as_deref(), |seat| seat.next.as_deref()).map(|seat| &seat.value)
    }

    /// Like [`iter`](Slot::iter), mutably. A parent's method borrows the slot this way and its
    /// other fields beside it, which is how a mod with state needs no `Rc`:
    /// `for m in self.mods.iter_mut() { m.on_event(&mut self.rest) }`.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut M> {
        let mut link = self.first.as_deref_mut();
        std::iter::from_fn(move || {
            let seat = link.take()?;
            link = seat.next.as_deref_mut();
            Some(&mut seat.value)
        })
    }

    /// Drops every mod, last seated first, and leaves the parent without mods.
    pub fn clear(&mut self) {
        self.first = None;
    }

    /// Calls `each` with every mod of `parent` and the whole parent, one mod at a time.
    ///
    /// A split borrow can only lend the fields beside the slot. This lends the parent itself: the
    /// mods are moved out of it for the duration and put back afterwards, also when `each`
    /// panics. Until then the parent's slot is empty, so a nested call finds no mods.
    pub fn lend<P: Host<Mod = M>>(parent: &mut P, mut each: impl FnMut(&mut M, &mut P)) {
        let mods = std::mem::replace(parent.slot(), Slot::new());
        let mut lent = DropGuard::new((mods, parent), |(mods, parent)| *parent.slot() = mods);
        let (mods, parent) = &mut *lent;
        for m in mods.iter_mut() {
            each(m, parent);
        }
    }
}

impl<M: ?Sized + AsAny> Slot<M> {
    /// The first mod of type `T`, if one rides here.
    pub fn get<T: Any>(&self) -> Option<&T> {
        self.iter().find_map(|m| m.as_any().downcast_ref())
    }

    /// Like [`get`](Slot::get), mutably.
    pub fn get_mut<T: Any>(&mut self) -> Option<&mut T> {
        self.iter_mut().find_map(|m| m.as_any_mut().downcast_mut())
    }
}

/// Implemented by a contract object type for every value type that can ride under it.
///
/// `dyn Any` admits every `'static` type. `dyn Trait` admits the types that implement `Trait`,
/// through an impl next to the trait, which [`contract!`](crate::contract) writes.
///
/// The body of `erase` is always `seat`: it is the unsizing coercion from `C` to the contract.
/// It has to be written where the contract is a concrete trait, because a generic bound cannot
/// say "any type that coerces to `M`" on stable Rust (`Unsize` is unstable).
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a contract that admits a `{C}`",
    label = "this constructor returns a `{C}`",
    note = "`di::contract!(Trait)`, next to the trait, makes `dyn Trait` admit every type that implements `Trait`",
    note = "a mod without a value of its own is registered with `Registry::patch`"
)]
pub trait Admits<C> {
    /// Forgets the concrete type of a seated value.
    fn erase(seat: Box<Seat<Self, C>>) -> Box<Seat<Self>>;
}

impl<C: Any> Admits<C> for dyn Any {
    fn erase(seat: Box<Seat<Self, C>>) -> Box<Seat<Self>> {
        seat
    }
}

/// A contract object type whose values can be seen as [`Any`], which finding a mod by its type
/// needs ([`Slot::get`]).
///
/// For `dyn Trait` with `Trait: Any` each body is the upcast `self`, which also has to be written
/// next to the trait; [`contract!`](crate::contract) does.
pub trait AsAny {
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl AsAny for dyn Any {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Makes `dyn $contract` usable as the contract of a slot.
///
/// `$contract` is a trait with [`Any`] as a supertrait. The macro writes the two impls that have
/// to sit next to the trait: [`Admits`] for every type that implements it, and [`AsAny`].
#[macro_export]
macro_rules! contract {
    ($contract:path) => {
        impl<C: $contract> $crate::Admits<C> for dyn $contract {
            fn erase(seat: ::std::boxed::Box<$crate::Seat<Self, C>>) -> ::std::boxed::Box<$crate::Seat<Self>> {
                seat
            }
        }

        impl $crate::AsAny for dyn $contract {
            fn as_any(&self) -> &dyn ::std::any::Any {
                self
            }

            fn as_any_mut(&mut self) -> &mut dyn ::std::any::Any {
                self
            }
        }

        // JUDGE: any value may ride in a typed slot as a `Rider`. Compiles only when every
        // method of the contract has a default body.
        impl<T: 'static> $contract for $crate::Rider<T> {}
    };
}

/// JUDGE: a value that only rides along in a typed slot: it implements every contract declared
/// with `contract!` by doing nothing.
pub struct Rider<T>(pub T);

impl<M: ?Sized + AsAny> Slot<M> {
    /// JUDGE: the first rider of type `T`.
    pub fn rider<T: Any>(&self) -> Option<&T> {
        self.get::<Rider<T>>().map(|rider| &rider.0)
    }
}

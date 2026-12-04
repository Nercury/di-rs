//! The fallback for parent types that were not designed for mods.

use std::ops::{Deref, DerefMut};

use crate::{Host, Slot};

/// A value together with a slot, for a type that has none of its own: a foreign type, or one
/// that should stay free of `di`.
///
/// It is an ordinary [`Host`] with an erased slot, made by [`Registry::host`](crate::Registry::host).
/// Mods are registered for `Hosted<T>`, and their values are found with `mods().get::<C>()`. It
/// has no contract, so mods change behaviour only through what `T` lets them patch.
pub struct Hosted<T> {
    // Before `value`, so that the mods are dropped first.
    mods: Slot,
    value: T,
}

impl<T> Hosted<T> {
    pub(crate) fn new(mods: Slot, value: T) -> Self {
        Hosted { mods, value }
    }

    pub fn mods(&self) -> &Slot {
        &self.mods
    }

    pub fn mods_mut(&mut self) -> &mut Slot {
        &mut self.mods
    }

    /// Drops the mods, last seated first, and returns the value.
    pub fn into_inner(self) -> T {
        let Hosted { mods, value } = self;
        drop(mods);
        value
    }
}

impl<T: 'static> Host for Hosted<T> {
    type Mod = dyn std::any::Any;

    fn slot(&mut self) -> &mut Slot {
        &mut self.mods
    }
}

impl<T> Deref for Hosted<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> DerefMut for Hosted<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.value
    }
}

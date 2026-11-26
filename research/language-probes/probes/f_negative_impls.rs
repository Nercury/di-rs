//! Negative impls (`impl !Send for UiHandle {}`) opt a type out of an auto trait explicitly.
//! Nightly only (`negative_impls`); on stable the same effect needs a PhantomData marker field
//! (f_phantom_markers).
//@ type: lib
//@ stable: error[E0658] "negative impls are experimental"
//@ nightly: error[E0658] "negative impls are experimental"
//@ nightly+gate: ok

#![cfg_attr(nightly_probe, feature(negative_impls))]

pub struct UiHandle {
    pub id: u32,
}

impl !Send for UiHandle {}

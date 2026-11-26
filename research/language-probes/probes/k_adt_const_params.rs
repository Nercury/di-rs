//! Enum- and struct-valued const generics as type-level keys
//! (`Binding<T, { Lifetime::Singleton }>`, `Keyed<{ Key { id: 1, scoped: false } }>`) are rejected
//! on stable, where const generics accept only integers, `char` and `bool`. On nightly the
//! minimal subset gate `min_adt_const_params` (tracking issue #154042) is enough, including the
//! `ConstParamTy` derive; the full `adt_const_params` is not needed.
//@ type: lib
//@ stable: error[E0658] "use of unstable library feature `min_adt_const_params`" "`Lifetime` is forbidden as the type of a const generic parameter"
//@ nightly: error[E0658] "use of unstable library feature `min_adt_const_params`" "`Lifetime` is forbidden as the type of a const generic parameter"
//@ nightly+gate: ok

#![cfg_attr(nightly_probe, feature(min_adt_const_params))]

use std::marker::ConstParamTy;

#[derive(PartialEq, Eq, ConstParamTy)]
pub enum Lifetime {
    Singleton,
    Scoped,
    Transient,
}

pub struct Binding<T, const L: Lifetime>(pub T);

pub type DatabaseBinding = Binding<u32, { Lifetime::Singleton }>;
pub type RequestBinding = Binding<u32, { Lifetime::Scoped }>;

#[derive(PartialEq, Eq, ConstParamTy)]
pub struct Key {
    pub id: u32,
    pub scoped: bool,
}

pub struct Keyed<const K: Key>;

pub type FirstKey = Keyed<{ Key { id: 1, scoped: false } }>;

//! Type alias `impl Trait` (TAIT): `type CtorFuture = impl Future<...>` names the type of an
//! `async` block so it can be stored in a struct field without boxing. Checks stable status and
//! gate; current nightly also requires `#[define_opaque(CtorFuture)]` on the defining function.
//@ type: lib
//@ stable: error[E0658] "`impl Trait` in type aliases is unstable"
//@ nightly: error[E0658] "`impl Trait` in type aliases is unstable"
//@ nightly+gate: ok

#![cfg_attr(nightly_probe, feature(type_alias_impl_trait))]

use std::future::Future;

pub type CtorFuture = impl Future<Output = u32> + Send;

#[define_opaque(CtorFuture)]
pub fn make_ctor(value: u32) -> CtorFuture {
    async move { value }
}

/// A struct can hold the unboxed future.
pub struct Slot {
    pub pending: Option<CtorFuture>,
}

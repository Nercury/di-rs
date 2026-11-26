//! `impl Trait` in associated types (ATPIT): an implementation can set `type Fut = impl Future`
//! so generic code can name and bound the constructor's future type (`C::Fut: Send` here) while
//! the implementation uses an unnameable `async` block. Checks stable status and gate.
//@ type: lib
//@ stable: error[E0658] "`impl Trait` in associated types is unstable"
//@ nightly: error[E0658] "`impl Trait` in associated types is unstable"
//@ nightly+gate: ok

#![cfg_attr(nightly_probe, feature(impl_trait_in_assoc_type))]

use std::future::Future;

pub trait Construct {
    type Fut: Future<Output = u32> + Send;
    fn construct(&self) -> Self::Fut;
}

pub struct Fixed(pub u32);

impl Construct for Fixed {
    type Fut = impl Future<Output = u32> + Send;

    fn construct(&self) -> Self::Fut {
        let value = self.0;
        async move { value }
    }
}

/// The future type is nameable, e.g. to store it in a struct field.
pub struct Pending<C: Construct> {
    pub future: C::Fut,
}

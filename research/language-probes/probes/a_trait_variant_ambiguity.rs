//! Ergonomic cost of the trait_variant pattern (a_trait_variant_manual, crate-probes): with
//! both the local trait and its `Send` variant in scope, `Doubler.handle(1)` on a concrete type
//! is ambiguous (E0034), because `Doubler` implements `SendHandler` directly and `Handler`
//! through the blanket impl. Callers must write `SendHandler::handle(&doubler, 1)` or import
//! only one trait.
//@ type: lib
//@ stable: error[E0034] "multiple applicable items in scope"
//@ nightly: error[E0034] "multiple applicable items in scope"

use std::future::Future;

#[allow(async_fn_in_trait)]
pub trait Handler {
    async fn handle(&self, input: u32) -> u32;
}

pub trait SendHandler: Send {
    fn handle(&self, input: u32) -> impl Future<Output = u32> + Send;
}

impl<T: SendHandler> Handler for T {
    async fn handle(&self, input: u32) -> u32 {
        <T as SendHandler>::handle(self, input).await
    }
}

pub struct Doubler;

impl SendHandler for Doubler {
    async fn handle(&self, input: u32) -> u32 {
        input * 2
    }
}

pub async fn concrete_call() -> u32 {
    Doubler.handle(1).await
}

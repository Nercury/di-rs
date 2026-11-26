//! The trait_variant pattern needs no proc macro: a local trait with `async fn`, a `Send`
//! variant whose methods return `impl Future + Send`, and a blanket impl from the `Send` variant
//! to the local trait (what `#[trait_variant::make]` 0.1.3 expands to). Generic code bounded by
//! the `Send` variant can require `Send` futures on stable; inside generic code the bound's
//! method wins, so calls are not ambiguous there (contrast a_trait_variant_ambiguity).
//@ type: lib
//@ stable: ok
//@ nightly: ok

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

fn require_send<T: Send>(value: T) -> T {
    value
}

pub async fn call_spawnable<H: SendHandler + Sync>(handler: &H, input: u32) -> u32 {
    require_send(handler.handle(input)).await
}

pub async fn call_local<H: Handler>(handler: &H, input: u32) -> u32 {
    handler.handle(input).await
}

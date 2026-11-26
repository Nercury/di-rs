//! A trait with `async fn` is not dyn compatible, so a registry cannot store `Box<dyn Service>`
//! for it on stable. The experimental nightly gate `async_fn_in_dyn_trait` still exists but does
//! not change this, even when the impl boxes its future the way the experiment intended (rustc's
//! own tests/ui/async-await/dyn/works.rs is marked `known-bug: #133119` and expects this same
//! E0038; its original design returned `dyn* Future`, see b_dyn_star_removed).
//@ type: lib
//@ stable: error[E0038] "because method `call` is `async`"
//@ nightly: error[E0038] "because method `call` is `async`"
//@ nightly+gate: error[E0038] "because method `call` is `async`" "the feature `async_fn_in_dyn_trait` is incomplete"

#![cfg_attr(nightly_probe, feature(async_fn_in_dyn_trait))]
#![allow(refining_impl_trait)]

use std::future::Future;
use std::pin::Pin;

pub trait Service {
    async fn call(&self) -> u32;
}

pub struct Fixed(pub u32);

impl Service for Fixed {
    // The experiment required implementations used through `dyn` to return a pointer-sized
    // future, i.e. to box it themselves.
    fn call(&self) -> Pin<Box<impl Future<Output = u32>>> {
        Box::pin(async move { self.0 })
    }
}

pub async fn call_erased(service: &dyn Service) -> u32 {
    service.call().await
}

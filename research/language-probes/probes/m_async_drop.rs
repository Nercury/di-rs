//! Async drop (awaiting cleanup when a scope that owns async resources ends) is nightly-only
//! (`async_drop`, incomplete); on stable, scopes need an explicit `async fn shutdown(self)`.
//@ type: lib
//@ stable: error[E0658] "use of unstable library feature `async_drop`"
//@ nightly: error[E0658] "use of unstable library feature `async_drop`"
//@ nightly+gate: ok "the feature `async_drop` is incomplete"

#![cfg_attr(nightly_probe, feature(async_drop))]

use std::future::AsyncDrop;
use std::pin::Pin;

pub struct Connection {
    pub id: u32,
}

impl Drop for Connection {
    fn drop(&mut self) {}
}

impl AsyncDrop for Connection {
    async fn drop(self: Pin<&mut Self>) {}
}

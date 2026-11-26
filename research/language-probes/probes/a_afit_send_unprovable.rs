//! With plain `async fn` in a trait, generic code cannot require the returned future to be
//! `Send` on stable: the future type is unnameable and `S: Send + Sync` says nothing about it.
//! This is the gap that return type notation (a_rtn_send_bound) or trait_variant (crate-probes)
//! fill.
//@ type: lib
//@ stable: error "cannot be sent between threads safely"
//@ nightly: error "cannot be sent between threads safely"

pub trait Service {
    async fn call(&self) -> u32;
}

fn require_send<T: Send>(value: T) -> T {
    value
}

pub fn spawnable<S: Service + Send + Sync>(service: &S) {
    let _future = require_send(service.call());
}

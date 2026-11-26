//! Return type notation (`S::call(..): Send`) lets generic code require that the future returned
//! by an `async fn` trait method is `Send`. Checks whether it is stable, and which gate it needs.
//! Both the where-clause form and the associated-item-bound form are used.
//@ type: lib
//@ stable: error[E0658] "return type notation is experimental"
//@ nightly: error[E0658] "return type notation is experimental"
//@ nightly+gate: ok

#![cfg_attr(nightly_probe, feature(return_type_notation))]

pub trait Service {
    async fn call(&self) -> u32;
}

fn require_send<T: Send>(value: T) -> T {
    value
}

pub fn spawnable<S>(service: &S)
where
    S: Service + Send + Sync,
    S::call(..): Send,
{
    let _future = require_send(service.call());
}

pub fn spawnable_bound<S: Service<call(..): Send> + Send + Sync>(service: &S) {
    let _future = require_send(service.call());
}

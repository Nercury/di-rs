//! Return-position `impl Trait` in traits (RPITIT) is stable. Declaring
//! `fn make(&self) -> impl Future<Output = u32> + Send` in the trait lets generic code rely on
//! `Send` futures (needed to spawn them on a multi-threaded executor) without unstable features,
//! while implementations still write plain `async fn`.
//@ type: lib
//@ stable: ok
//@ nightly: ok

use std::future::Future;

pub trait Factory: Sync {
    fn make(&self) -> impl Future<Output = u32> + Send;
}

pub struct Fixed(pub u32);

impl Factory for Fixed {
    // The `Send` bound declared by the trait is checked against this `async fn`'s future.
    async fn make(&self) -> u32 {
        self.0
    }
}

fn require_send<T: Send>(value: T) -> T {
    value
}

/// Generic code can hand the future to anything that requires `Send`.
pub fn spawnable<F: Factory>(factory: &F) -> impl Future<Output = u32> + Send + '_ {
    require_send(factory.make())
}

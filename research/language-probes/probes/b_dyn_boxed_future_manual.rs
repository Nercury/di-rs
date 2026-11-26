//! The stable workaround for dyn dispatch of async methods: declare the method as returning
//! `Pin<Box<dyn Future<Output = T> + Send + 'a>>`. The trait is dyn compatible, trait objects can
//! be stored in a registry, and the futures are `Send`. Cost: one heap allocation per call, paid
//! by every implementation, even when it is called through a concrete type.
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use std::future::Future;
use std::pin::{Pin, pin};
use std::task::{Context, Poll, Waker};

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

trait Service: Send + Sync {
    fn call(&self) -> BoxFuture<'_, u32>;
}

struct Fixed(u32);

impl Service for Fixed {
    fn call(&self) -> BoxFuture<'_, u32> {
        Box::pin(async move { self.0 })
    }
}

fn require_send<T: Send>(value: T) -> T {
    value
}

/// Minimal executor for futures that never wait on I/O.
fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
    }
}

fn main() {
    let services: Vec<Box<dyn Service>> = vec![Box::new(Fixed(1)), Box::new(Fixed(41))];
    let total: u32 = services.iter().map(|service| block_on(require_send(service.call()))).sum();
    assert_eq!(total, 42);
    println!("RESULT Vec<Box<dyn Service>> with Pin<Box<dyn Future + Send>> methods: sum = {total}");
}

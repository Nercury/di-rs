//! Control for o_froodi_sync_on_async (froodi 1.0.0-beta.20 with the `async` feature): an async
//! `u32` factory and an async `bool` factory that depends on it compile in one `registry!` and
//! resolve through `async_impl::Container`. The future is driven by a no-op-waker loop because
//! nothing in it waits.
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use froodi::{DefaultScope::App, Inject, InstantiateErrorKind, async_impl::Container, registry};
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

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
    let container = Container::new(registry! {
        provide(App, async || Ok::<_, InstantiateErrorKind>(7u32)),
        provide(App, async |Inject(limit): Inject<u32>| Ok::<_, InstantiateErrorKind>(*limit > 5)),
    });
    let over_limit = block_on(container.get::<bool>()).unwrap();
    assert!(*over_limit);
    println!("RESULT async_impl::Container::get::<bool>() built through async Inject<u32> = {}", *over_limit);
}

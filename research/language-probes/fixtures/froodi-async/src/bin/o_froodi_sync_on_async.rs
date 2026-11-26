//! o_froodi_async_control with the dependent `bool` factory made synchronous (one `async`
//! keyword removed): a sync factory that depends on an async provider fails to compile. Stable
//! 1.100 reports E0277 with froodi's text "cannot resolve `Inject<u32>` in a synchronous
//! instantiator: its selected registration is async" and the note "make the dependent
//! instantiator async". Nightly 1.102 reports only the root bound on `IntoRegistry`, the
//! outermost impl that bounds a projection (as in h_missing_dep_projection_bound); the old trait
//! solver on the same nightly prints froodi's text again.
//@ type: bin
//@ stable: error[E0277] "cannot resolve `Inject<u32>` in a synchronous instantiator: its selected registration is async" "`Inject<u32>` requires async construction" "make the dependent instantiator async" "due to 1 previous error"
//@ nightly: error[E0277] "IntoRegistry<_>` is not satisfied" "due to 1 previous error" !"its selected registration is async"
//@ nightly[-Znext-solver=coherence]: error[E0277] "its selected registration is async" "due to 1 previous error"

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
        provide(App, |Inject(limit): Inject<u32>| Ok::<_, InstantiateErrorKind>(*limit > 5)),
    });
    let over_limit = block_on(container.get::<bool>()).unwrap();
    assert!(*over_limit);
    println!("RESULT async_impl::Container::get::<bool>() built through async Inject<u32> = {}", *over_limit);
}

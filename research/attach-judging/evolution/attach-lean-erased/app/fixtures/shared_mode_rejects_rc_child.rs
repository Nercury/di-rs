// The thread-mode sketch (`sketch-threads`, not part of step 1): in the cross-thread mode a child
// that is not `Send` is rejected where its mod is registered, so no scope can carry one to another
// thread.
// Rejected build: the child is an `Rc`. Control (`--cfg control`): an `Arc`.
#![allow(dead_code)]

#[path = "../../sketch-threads/src/lib.rs"]
mod sketch;

use sketch::{Builder, Shared};

#[cfg(not(control))]
pub fn register(builder: &mut Builder<Shared>) {
    builder.attach(|_, number: &mut u32| std::rc::Rc::new(*number));
}

#[cfg(control)]
pub fn register(builder: &mut Builder<Shared>) {
    builder.attach(|_, number: &mut u32| std::sync::Arc::new(*number));
}

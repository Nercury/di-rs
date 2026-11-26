// Check 3, cost of the marker bounds: in the thread-safe variant every child must be `Send`, so a
// feature cannot attach an `Rc`-based child even in a single-threaded program. Rejected build: the
// constructor returns `Rc<String>`. Control (`--cfg control`): it returns `Arc<String>`.
#![allow(dead_code)]

#[path = "../src/send.rs"]
mod send;

#[cfg(not(control))]
use std::rc::Rc as Shared;
#[cfg(control)]
use std::sync::Arc as Shared;

pub fn register(deps: &mut send::Dependencies) {
    deps.on_one(|_, parent: &String| Shared::new(parent.clone()));
}

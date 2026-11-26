// Check 3, cost of the marker bounds: in the thread-safe variant a constructor closure must be
// `Send + Sync`, so it cannot capture state such as `Rc` or `Cell`. Rejected build: it captures an
// `Rc<String>`. Control (`--cfg control`): it captures an `Arc<String>`.
#![allow(dead_code)]

#[path = "../src/send.rs"]
mod send;

#[cfg(not(control))]
use std::rc::Rc as Shared;
#[cfg(control)]
use std::sync::Arc as Shared;

pub fn register(deps: &mut send::Dependencies) {
    let prefix = Shared::new(String::from("child of "));
    deps.on_one(move |_, parent: &u32| format!("{prefix}{parent}"));
}

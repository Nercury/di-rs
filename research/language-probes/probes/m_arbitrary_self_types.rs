//! Arbitrary self types: a method taking `self: Ref<Self>` on a library-defined handle type, as
//! `self: Arc<Self>` already works for std pointers. Lets services receive their own DI handle.
//@ type: bin
//@ run
//@ stable: error[E0658] "`Ref<Service>` cannot be used as the type of `self` without the `arbitrary_self_types` feature"
//@ nightly: error[E0658] "`Ref<Service>` cannot be used as the type of `self` without the `arbitrary_self_types` feature"
//@ nightly+gate: ok "called through Ref<Self>"

#![cfg_attr(nightly_probe, feature(arbitrary_self_types))]

use std::ops::Deref;
use std::sync::Arc;

struct Ref<T>(Arc<T>);

impl<T> Deref for Ref<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

struct Service {
    name: &'static str,
}

impl Service {
    fn describe(self: Ref<Self>) -> String {
        format!("{} called through Ref<Self>", self.name)
    }
}

fn main() {
    let handle = Ref(Arc::new(Service { name: "mailer" }));
    let text = handle.describe();
    assert_eq!(text, "mailer called through Ref<Self>");
    println!("RESULT {text}");
}

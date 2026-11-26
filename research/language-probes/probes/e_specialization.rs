//! Full `specialization` (nightly only, marked incomplete) can choose "clone the value if
//! `T: Clone`, otherwise hand out an `Arc`" inside generic code, which is what a container wants
//! when it gives one resolved value to several dependents.
//@ type: bin
//@ run
//@ stable: error[E0658] error[E0119] "specialization is experimental"
//@ nightly: error[E0658] error[E0119] "specialization is experimental"
//@ nightly+gate: ok "the feature `specialization` is incomplete" "hand_out::<Connection> -> Arc handle"

#![cfg_attr(nightly_probe, feature(specialization))]

use std::sync::Arc;

enum Shared<T> {
    Cloned(T),
    Handle(Arc<T>),
}

impl<T> Shared<T> {
    fn kind(&self) -> &'static str {
        match self {
            Shared::Cloned(_) => "cloned value",
            Shared::Handle(_) => "Arc handle",
        }
    }
}

trait Share: Sized {
    fn share(stored: &Arc<Self>) -> Shared<Self>;
}

impl<T> Share for T {
    default fn share(stored: &Arc<T>) -> Shared<T> {
        Shared::Handle(Arc::clone(stored))
    }
}

impl<T: Clone> Share for T {
    fn share(stored: &Arc<T>) -> Shared<T> {
        Shared::Cloned(T::clone(stored))
    }
}

/// Generic code, as inside a container: the choice still follows the concrete `T`.
fn hand_out<T>(stored: &Arc<T>) -> Shared<T> {
    T::share(stored)
}

struct Connection;

fn main() {
    let config = hand_out(&Arc::new(String::from("config")));
    let connection = hand_out(&Arc::new(Connection));
    assert_eq!((config.kind(), connection.kind()), ("cloned value", "Arc handle"));
    println!("RESULT generic hand_out::<String> -> {}", config.kind());
    println!("RESULT generic hand_out::<Connection> -> {}", connection.kind());
}

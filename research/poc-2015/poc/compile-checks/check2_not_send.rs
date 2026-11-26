// Check 2: the PoC's `Dependencies` and `Scope<T>` are not `Send`.
// Rejected build: the probes are the PoC types. Control (`--cfg control`): the same lines with the
// marker-bounded `send` variant, which must compile.
#![allow(dead_code)]

#[path = "../src/original.rs"]
mod original;
#[path = "../src/send.rs"]
mod send;

#[cfg(not(control))]
use original as variant;
#[cfg(control)]
use send as variant;

fn assert_send<T: Send>() {}

pub fn probes() {
    assert_send::<variant::Dependencies>();
    assert_send::<variant::Scope<i32>>();
}

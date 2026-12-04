// A scope cannot move to another thread, whatever its parent type is: its children are `dyn Any`
// without a `Send` bound, and `di` has no `unsafe impl`. The registry cannot either: its mods are
// boxed closures without bounds.
// Rejected build: asserts `Send` for both. Control (`--cfg control`): asserts it for the parent
// type alone.
#![allow(dead_code)]

#[path = "../../di/src/lib.rs"]
mod di;

fn assert_send<T: Send>() {}

#[cfg(not(control))]
pub fn probes() {
    assert_send::<di::Scope<String>>();
    assert_send::<di::Registry>();
}

#[cfg(control)]
pub fn probes() {
    assert_send::<String>();
}

// Check 2 in real use: share the PoC registry with a worker thread through `Arc`, and move a scope to
// another thread. Rejected build: the PoC types. Control (`--cfg control`): the same code with the
// marker-bounded `send` variant, which must compile. The two uses are in separate functions because
// when both bounds of one `thread::spawn` call fail (closure `F: Send` and result `T: Send`), rustc
// reports only the result's error.
#![allow(dead_code)]

use std::sync::Arc;
use std::thread;

#[path = "../src/original.rs"]
mod original;
#[path = "../src/send.rs"]
mod send;

#[cfg(not(control))]
use original as variant;
#[cfg(control)]
use send as variant;

pub fn share_registry(deps: variant::Dependencies) {
    let deps = Arc::new(deps);
    let worker = {
        let deps = Arc::clone(&deps);
        thread::spawn(move || deps.create_dependencies(5u32).obj)
    };
    assert_eq!(worker.join().unwrap(), 5);
}

pub fn move_scope(deps: &variant::Dependencies) {
    let scope = deps.create_dependencies(5u32);
    thread::spawn(move || drop(scope)).join().unwrap();
}

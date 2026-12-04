//! di-sendable: children are `Send` for everybody.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicU32;

use di_sendable::{Builder, Event, Registry, Scope};

struct Window {
    title: String,
}

enum Render {}
impl Event for Render {
    type Parent = Window;
    type Args<'a> = &'a mut String;
}

/// What a single-threaded user loses on top of the islands bounds: a child that holds an `Rc`.
fn sendable_rc_child(builder: &mut Builder) {
    #[cfg(not(feature = "sendable_rc_child"))]
    builder.attach(|_, _: &mut Window| Arc::new(AtomicU32::new(0)));
    #[cfg(feature = "sendable_rc_child")]
    builder.attach(|_, _: &mut Window| Rc::new(Cell::new(0u32)));
}

/// A `Send` scope is not `Sync`: two threads cannot emit shared events on it without a lock.
fn sendable_scope_shared_without_lock(registry: &'static Registry) {
    let scope: Scope<Window> = registry.cx().create(Window { title: String::new() });
    #[cfg(not(feature = "sendable_scope_shared_without_lock"))]
    let scope = std::sync::Mutex::new(scope);
    let shared = &scope;
    std::thread::scope(|threads| {
        threads.spawn(move || drop(format!("{:p}", shared)));
    });
}

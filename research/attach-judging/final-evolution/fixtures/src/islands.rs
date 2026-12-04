//! di-islands: what the `Send + Sync` bounds on registered closures reject, and what stays
//! impossible although the registry is shared.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use di_islands::{Builder, Cx, Event, EventMut, Registry, Scope};

struct Window {
    title: String,
}

enum Render {}
impl Event for Render {
    type Parent = Window;
    type Args<'a> = &'a mut String;
}

/// A child that is not `Send`.
struct Counter(Rc<Cell<u32>>);

/// What a single-threaded user loses: a constructor that captures an `Rc`.
fn islands_rc_capture_ctor(builder: &mut Builder) {
    #[cfg(not(feature = "islands_rc_capture_ctor"))]
    let created = Arc::new(AtomicU32::new(0));
    #[cfg(feature = "islands_rc_capture_ctor")]
    let created = Rc::new(Cell::new(0u32));
    builder.attach(move |_, _: &mut Window| {
        let _ = &created;
    });
}

/// The same for a hook.
fn islands_rc_capture_hook(builder: &mut Builder) {
    #[cfg(not(feature = "islands_rc_capture_hook"))]
    let rendered = Arc::new(AtomicU32::new(0));
    #[cfg(feature = "islands_rc_capture_hook")]
    let rendered = Rc::new(Cell::new(0u32));
    builder.attach(|_, _: &mut Window| Counter(Rc::new(Cell::new(0)))).on::<Render>(move |_, _, _, _| {
        let _ = &rendered;
    });
}

/// A scope with a `!Send` child stays on its thread.
fn islands_scope_leaves(registry: &'static Registry) {
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| Counter(Rc::new(Cell::new(0))));
    let scope: Scope<Window> = registry.cx().create(Window { title: String::new() });
    #[cfg(not(feature = "islands_scope_leaves"))]
    let moved = move || drop(scope);
    #[cfg(feature = "islands_scope_leaves")]
    let moved = std::thread::spawn(move || drop(scope));
}

/// Nested islands: a constructor cannot give the `Cx` it received to a thread it spawns. The
/// control takes the registry from a static instead.
fn islands_worker_from_cx(builder: &mut Builder) {
    static REGISTRY: std::sync::OnceLock<Registry> = std::sync::OnceLock::new();
    builder.attach(|cx, _: &mut Window| {
        #[cfg(not(feature = "islands_worker_from_cx"))]
        let cx = REGISTRY.get().expect("built").cx();
        std::thread::spawn(move || drop(cx.create(0u8)))
    });
}

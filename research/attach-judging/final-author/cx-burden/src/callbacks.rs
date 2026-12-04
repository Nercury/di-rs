//! Callbacks that must be `'static`: what an app with an event loop or a timer hands out. A `Cx`
//! borrows the registry, so a `'static` callback cannot capture one unless the registry is
//! `'static` itself.

use std::cell::RefCell;
use std::rc::Rc;

use di::{Registry, Scope};
use editor_core::{Window, WindowOps};

/// What an event loop keeps: callbacks that own everything they use.
pub type Callback = Box<dyn FnMut() -> String>;

/// The registry leaked: the context is `'static` and `Copy`, a callback captures it like a number.
pub fn with_leaked_registry(registry: &'static Registry) -> Vec<Callback> {
    let cx = registry.cx();
    let window = Rc::new(RefCell::new(editor_core::open_window(cx, "leaked")));
    let resized = window.clone();
    vec![
        Box::new(move || {
            resized.borrow_mut().resize(cx, 640, 480);
            String::new()
        }),
        Box::new(move || window.borrow().render(cx)),
    ]
}

/// The registry shared in an `Rc`: every callback keeps a handle and takes a context from it each
/// time it runs. A context taken that way starts at depth 0, which is right at the top level.
pub fn with_shared_registry(registry: Rc<Registry>) -> Vec<Callback> {
    let window: Rc<RefCell<Scope<Window>>> = Rc::new(RefCell::new(editor_core::open_window(registry.cx(), "shared")));
    let resized = window.clone();
    let for_resize = registry.clone();
    vec![
        Box::new(move || {
            resized.borrow_mut().resize(for_resize.cx(), 640, 480);
            String::new()
        }),
        Box::new(move || window.borrow().render(registry.cx())),
    ]
}

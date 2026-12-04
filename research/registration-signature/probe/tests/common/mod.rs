//! Captures the message and the reported location of a panic.

#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::panic::{self, AssertUnwindSafe};
use std::sync::Once;

thread_local! {
    static CAPTURING: Cell<bool> = const { Cell::new(false) };
    static LAST: RefCell<Option<Panic>> = const { RefCell::new(None) };
}

#[derive(Debug)]
pub struct Panic {
    pub message: String,
    /// `file:line` of the panic as the hook reports it.
    pub location: String,
}

/// Runs `f`, which has to panic, and returns what it panicked with. Prints both, so that a run
/// with `--nocapture` lists every message.
pub fn panic_of(name: &str, f: impl FnOnce()) -> Panic {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let default = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if !CAPTURING.get() {
                return default(info);
            }
            let message = info.payload_as_str().unwrap_or("").to_string();
            let location = info
                .location()
                .map(|place| format!("{}:{}", place.file().replace('\\', "/"), place.line()))
                .unwrap_or_default();
            LAST.with(|last| *last.borrow_mut() = Some(Panic { message, location }));
        }));
    });
    CAPTURING.set(true);
    let outcome = panic::catch_unwind(AssertUnwindSafe(f));
    CAPTURING.set(false);
    assert!(outcome.is_err(), "{name}: expected a panic");
    let caught = LAST.with(|last| last.borrow_mut().take()).expect("the hook ran");
    println!("--- {name}\n    at {}\n    {}", caught.location, caught.message.replace('\n', "\n    "));
    caught
}

/// Prints a message that is not a panic, for the same list.
pub fn show(name: &str, message: impl std::fmt::Display) {
    println!("--- {name}\n    {}", message.to_string().replace('\n', "\n    "));
}

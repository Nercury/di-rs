//! Shared by the test files of this directory: a panic caught with its message and its place.

use std::cell::RefCell;
use std::panic::{self, AssertUnwindSafe, catch_unwind};

thread_local! {
    /// Where the last panic of this thread was raised, while `panic_of` is listening on it.
    static RAISED_AT: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Runs `f` with its panic output silenced; returns the panic's message and where it was raised.
///
/// The panic hook is one per process and the tests run on several threads, so a hook is installed
/// once that stays silent only for threads that are inside this function.
pub fn panic_of<R>(f: impl FnOnce() -> R) -> Option<(String, String)> {
    static HOOK: std::sync::Once = std::sync::Once::new();
    HOOK.call_once(|| {
        let default = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let listening = RAISED_AT.with(|raised_at| match &mut *raised_at.borrow_mut() {
                Some(at) => {
                    *at = info.location().map(|location| location.to_string()).unwrap_or_default();
                    true
                }
                None => false,
            });
            if !listening {
                default(info);
            }
        }));
    });
    RAISED_AT.with(|raised_at| *raised_at.borrow_mut() = Some(String::new()));
    let result = catch_unwind(AssertUnwindSafe(f));
    let raised_at = RAISED_AT.with(|raised_at| raised_at.borrow_mut().take()).unwrap_or_default();
    let payload = result.err()?;
    let message = match payload.downcast::<String>() {
        Ok(message) => *message,
        Err(payload) => payload.downcast::<&str>().map(|message| message.to_string()).unwrap_or_default(),
    };
    Some((message, raised_at))
}

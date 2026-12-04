//! Shared by the test files: a panic caught with its message and the place it was raised at,
//! and values that record their drops.

#![allow(dead_code)]

use std::cell::RefCell;
use std::panic::{self, AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, Once, PoisonError};

thread_local! {
    static LISTENING: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Runs `f`; if it panics, returns the message and `file:line:column` of the panic.
pub fn panic_of<R>(f: impl FnOnce() -> R) -> Option<(String, String)> {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let default = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let heard = LISTENING.with(|listening| match &mut *listening.borrow_mut() {
                Some(place) => {
                    *place = info.location().map(|l| l.to_string()).unwrap_or_default();
                    true
                }
                None => false,
            });
            if !heard {
                default(info);
            }
        }));
    });
    LISTENING.with(|listening| *listening.borrow_mut() = Some(String::new()));
    let result = catch_unwind(AssertUnwindSafe(f));
    let place = LISTENING
        .with(|listening| listening.borrow_mut().take())
        .unwrap_or_default();
    let payload = result.err()?;
    let message = match payload.downcast::<String>() {
        Ok(message) => *message,
        Err(payload) => payload
            .downcast::<&str>()
            .map(|message| message.to_string())
            .unwrap_or_default(),
    };
    Some((message, place))
}

/// The line of `file:line:column`.
pub fn line_of(place: &str) -> u32 {
    let mut parts = place.rsplit(':');
    let _column = parts.next();
    parts.next().and_then(|line| line.parse().ok()).unwrap_or(0)
}

/// A list of lines, `Send + Sync` so that registered closures can capture it.
#[derive(Clone, Default)]
pub struct Trace(Arc<Mutex<Vec<String>>>);

impl Trace {
    pub fn push(&self, line: impl Into<String>) {
        self.lines().push(line.into());
    }

    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.lines())
    }

    fn lines(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Records its drop as `drop <name>`.
pub struct Noisy(pub &'static str, pub Trace);

impl Drop for Noisy {
    fn drop(&mut self) {
        self.1.push(format!("drop {}", self.0));
    }
}

/// Records its drop as `drop <name>` and then panics.
pub struct Bomb(pub &'static str, pub Trace);

impl Drop for Bomb {
    fn drop(&mut self) {
        self.1.push(format!("drop {}", self.0));
        panic!("{} panicked while it was dropped", self.0);
    }
}

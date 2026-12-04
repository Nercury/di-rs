//! A registry is shared by every thread that creates through it, so what a registered
//! constructor captures has to be `Send + Sync`. Here a constructor numbers the windows it sees
//! with a counter it captured. Control: the counter is an atomic in an `Arc`. Rejected: it is a
//! `Cell` in an `Rc`.
//!
//! The child is not bounded: the rejected form fails for what the closure captures, not for
//! what it returns.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use di::{Builder, Plugin};

pub struct Window {
    pub title: String,
}

/// The number of a window, kept as a child of it.
pub struct Nth(pub u32);

/// The mod crate of this fixture, registered as a plugin.
pub struct ModPlugin;

#[cfg(not(feature = "constructor_captures_rc"))]
impl Plugin for ModPlugin {
    fn register(self, builder: &mut Builder) {
        let seen = Arc::new(AtomicU32::new(0));
        builder.attach(move |_, _: &mut Window| Nth(seen.fetch_add(1, Ordering::Relaxed)));
    }
}

#[cfg(feature = "constructor_captures_rc")]
impl Plugin for ModPlugin {
    fn register(self, builder: &mut Builder) {
        let seen = Rc::new(Cell::new(0u32));
        builder.attach(move |_, _: &mut Window| Nth(seen.replace(seen.get() + 1)));
    }
}

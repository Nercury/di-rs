//! A constructor that captures a `Cell` by value: `Send`, but not `Sync`, and a registry lends
//! its constructors to every thread at once. Control: an atomic.

use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};

use di::Builder;

pub struct Doc;
pub struct Nth(pub u32);

#[cfg(not(feature = "captures_cell"))]
pub fn register(builder: &mut Builder) {
    let seen = AtomicU32::new(0);
    builder.attach(move |_, _: &mut Doc| Nth(seen.fetch_add(1, Ordering::Relaxed)));
}

#[cfg(feature = "captures_cell")]
pub fn register(builder: &mut Builder) {
    let seen = Cell::new(0u32);
    builder.attach(move |_, _: &mut Doc| Nth(seen.replace(seen.get() + 1)));
}

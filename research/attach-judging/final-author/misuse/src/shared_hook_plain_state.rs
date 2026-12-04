//! Mod author: a plain counter changed in a hook of the shared event `Render`. Control: the same
//! counter in a `Cell`.

use std::cell::Cell;

use editor_core::{Render, Window};

#[cfg(not(feature = "shared_hook_plain_state"))]
pub struct Renders(Cell<u32>);

#[cfg(not(feature = "shared_hook_plain_state"))]
pub fn register(builder: &mut di::Builder) {
    builder
        .attach(|_, _: &mut Window| Renders(Cell::new(0)))
        .on::<Render>(|_, _, renders, _| renders.0.set(renders.0.get() + 1));
}

#[cfg(feature = "shared_hook_plain_state")]
pub struct Renders(u32);

#[cfg(feature = "shared_hook_plain_state")]
pub fn register(builder: &mut di::Builder) {
    builder.attach(|_, _: &mut Window| Renders(0)).on::<Render>(|_, _, renders, _| renders.0 += 1);
}

//! Where "a stateful mod is a plain struct" ends: a hook of a shared event gets `&` to its child,
//! so state that the mod changes while that event runs needs interior mutability. Control: a mod
//! that counts renderings in a `Cell`. Rejected: the same count as a plain field, which only a
//! hook of an exclusive event could change.

use std::cell::Cell;

use di::Builder;
use editor_core::{Render, Window};

#[cfg(not(feature = "shared_hook_state"))]
pub struct Renders(Cell<u32>);

#[cfg(not(feature = "shared_hook_state"))]
pub fn register(builder: &mut Builder) {
    builder.attach(|_, _: &mut Window| Renders(Cell::new(0))).on::<Render>(|_, _, renders, render| {
        renders.0.set(renders.0.get() + 1);
        render.out.push_str(&format!(" renders={}", renders.0.get()));
    });
}

#[cfg(feature = "shared_hook_state")]
pub struct Renders(u32);

#[cfg(feature = "shared_hook_state")]
pub fn register(builder: &mut Builder) {
    builder.attach(|_, _: &mut Window| Renders(0)).on::<Render>(|_, _, renders, render| {
        renders.0 += 1;
        render.out.push_str(&format!(" renders={}", renders.0));
    });
}

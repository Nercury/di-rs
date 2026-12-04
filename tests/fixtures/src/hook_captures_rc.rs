//! A hook is kept by the registry like a constructor, so what it captures has to be
//! `Send + Sync` too. Here a hook counts the renderings of all windows in a counter it captured.
//! Control: the counter is an atomic in an `Arc`. Rejected: it is a `Cell` in an `Rc`.
//!
//! State of one window belongs in the child, which the hook is lent and which is not bounded:
//! the child of this mod holds an `Rc` in both forms.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use di::{Attached, Builder, Plugin};
use editor_core::{Render, Window};

/// A child that is neither `Send` nor `Sync`.
pub struct Renders(pub Rc<Cell<u32>>);

fn attach(builder: &mut Builder) -> Attached<'_, Window, Renders> {
    builder.attach(|_, _: &mut Window| Renders(Rc::new(Cell::new(0))))
}

/// The mod crate of this fixture, registered as a plugin.
pub struct ModPlugin;

#[cfg(not(feature = "hook_captures_rc"))]
impl Plugin for ModPlugin {
    fn register(self, builder: &mut Builder) {
        let all = Arc::new(AtomicU32::new(0));
        attach(builder).on::<Render>(move |_, _, renders, _| {
            renders.0.set(renders.0.get() + 1);
            all.fetch_add(1, Ordering::Relaxed);
        });
    }
}

#[cfg(feature = "hook_captures_rc")]
impl Plugin for ModPlugin {
    fn register(self, builder: &mut Builder) {
        let all = Rc::new(Cell::new(0u32));
        attach(builder).on::<Render>(move |_, _, renders, _| {
            renders.0.set(renders.0.get() + 1);
            all.set(all.get() + 1);
        });
    }
}

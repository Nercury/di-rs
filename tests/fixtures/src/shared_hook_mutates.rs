//! A hook of a shared event gets `&` to the parent and to its child, so it cannot change either.
//! Control: the same two statements in a hook of the exclusive event `Resized`. Rejected: in a
//! hook of the shared event `Render`.

use di::{Builder, Plugin};
use editor_core::{Render, Resized, Window};

pub struct Counter(u32);

/// The mod crate of this fixture, registered as a plugin.
pub struct ModPlugin;

impl Plugin for ModPlugin {
    fn register(self, builder: &mut Builder) {
        let attached = builder.attach(|_, _: &mut Window| Counter(0));
        #[cfg(not(feature = "shared_hook_mutates"))]
        attached.on_mut::<Resized>(|_, window, counter, _| {
            counter.0 += 1;
            window.title.clear();
        });
        #[cfg(feature = "shared_hook_mutates")]
        attached.on::<Render>(|_, window, counter, _| {
            counter.0 += 1;
            window.title.clear();
        });
    }
}

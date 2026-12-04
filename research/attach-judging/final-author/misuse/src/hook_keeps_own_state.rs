//! Mod author: a hook that keeps its state in a captured variable instead of in a child. Control:
//! the captured counter is a `Cell`.

use std::cell::Cell;

use editor_core::{Render, Window};

pub fn register(builder: &mut di::Builder) {
    #[cfg(not(feature = "hook_keeps_own_state"))]
    {
        let renders = Cell::new(0u32);
        builder.on::<Render>(move |_, _, render| {
            renders.set(renders.get() + 1);
            render.out.push_str(&format!(" renders={}", renders.get()));
        });
    }
    #[cfg(feature = "hook_keeps_own_state")]
    {
        let mut renders = 0u32;
        builder.on::<Render>(move |_, _, render| {
            renders += 1;
            render.out.push_str(&format!(" renders={renders}"));
        });
    }
}

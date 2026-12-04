//! What a mod author has to annotate: the parent type, once, on the constructor passed to
//! `attach`. Control: a mod written with that one annotation; its constructor, its two hooks and
//! two hooks without a child take every other type from `di`. Rejected: the same constructor
//! without the annotation.

use di::{Builder, Plugin};
use editor_core::{Render, Resized, Window};

pub struct Widest(u32);

/// The mod crate of this fixture, registered as a plugin.
pub struct ModPlugin;

impl Plugin for ModPlugin {
    fn register(self, builder: &mut Builder) {
        #[cfg(not(feature = "missing_parent_annotation"))]
        let attached = builder.attach(|_, window: &mut Window| Widest(window.size.0));
        #[cfg(feature = "missing_parent_annotation")]
        let attached = builder.attach(|_, window| Widest(window.size.0));
        attached
            .on_mut::<Resized>(|_, window, widest, resized| {
                widest.0 = widest.0.max(resized.to.0);
                window.title.truncate(32);
            })
            .on::<Render>(|_, window, widest, render| {
                let line = format!(" widest={} of {}", widest.0, window.size.0);
                render.out.push_str(&line);
            });
        builder.on::<Render>(|_, window, render| {
            render.out.push_str(&format!(" [{}]", window.title.len()));
        });
        builder.on_mut::<Resized>(|cx, window, resized| {
            if resized.to == (0, 0) && cx.depth() > 0 {
                window.size = resized.from;
            }
        });
    }
}

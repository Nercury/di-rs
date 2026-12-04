//! Core makes the arguments of its events `non_exhaustive`, so that only core can construct them
//! and, by that, only core emits its events. A hook does not have to construct them: it is lent
//! the arguments of the emit it runs in and can pass them on to another scope of the same parent
//! type. Here a mod attaches a preview window to every top-level window and, in its `Render`
//! hook, emits core's `Render` on the preview: the preview's mods run without core's own part of
//! the rendering.

use di::{Builder, Scope};
use editor_core::{Render, Window, WindowOps, open_window};

struct Preview(Option<Scope<Window>>);

fn main() {
    let mut builder = Builder::new();
    mod_logger::register(&mut builder, None);
    builder
        .attach(|cx, window: &mut Window| {
            // Top-level windows get a preview; a preview gets none.
            Preview((cx.depth() == 1).then(|| open_window(cx, &format!("preview of {}", window.title))))
        })
        .on::<Render>(|cx, _, preview, render| {
            if let Some(preview) = &preview.0 {
                render.out.push_str(" | emitted by a mod:");
                preview.emit::<Render>(cx, render);
                render.out.push_str(" | rendered by core:");
                preview.render_into(cx, render.out);
            }
        });
    let registry = builder.build();
    let cx = registry.cx();
    let window = open_window(cx, "main");
    println!("render: {}", window.render(cx));
    println!(
        "OUTCOME compiles and runs: a hook re-emitted core's event on another scope with the arguments it was lent"
    );
}

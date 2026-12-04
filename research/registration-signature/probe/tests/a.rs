//! A, the crate as it is: what a registration that two crates build on does without identity.

mod common;

use a_core::{WindowOps, open_window};
use common::panic_of;
use di_a::Builder;

#[test]
fn both_dependents_registering_it_panics() {
    // What `mod-logger` and `mod-statusbar` would do if each ran the registration of the crate it
    // builds on: the second run attaches `Palette` again.
    let mut builder = Builder::new();
    a_palette::register(&mut builder);
    let caught = panic_of("A: a shared registration run by two dependents", || {
        a_palette::register(&mut builder);
    });
    assert!(caught.message.contains("already attached"));
    assert!(caught.message.contains("both with the same constructor"));
}

#[test]
fn nobody_registering_it_is_silent() {
    // The convention that the app registers it: forgetting is accepted and the accent is missing.
    let mut builder = Builder::new();
    a_theme::register(&mut builder);
    a_logger::register(&mut builder, None);
    a_statusbar::register(&mut builder, None);
    let registry = builder.build();
    let cx = registry.cx();
    let window = open_window(cx, "main");
    assert_eq!(window.render(cx), "main 800x600 dark resizes=0 status[]");
}

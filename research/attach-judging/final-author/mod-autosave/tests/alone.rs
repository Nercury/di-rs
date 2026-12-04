//! judge probe: what a mod author writes to test the mod without any other mod: a builder with
//! this crate's registration alone, and core's window.

use di::{Builder, Scope};
use editor_core::{Log, WindowOps, open_window};
use mod_autosave::Autosave;

#[test]
fn the_autosave_mod_alone() {
    let log = Log::new();
    let mut builder = Builder::new();
    mod_autosave::register(&mut builder, Some(log.clone()));
    let registry = builder.build();
    let cx = registry.cx();

    let mut window = open_window(cx, "main");
    assert_eq!(window.render(cx), "main 800x600 light autosave:clean");
    window.resize(cx, 1, 1);
    assert!(window.child::<Scope<Autosave>>().is_some_and(|autosave| autosave.is_dirty()));
    assert_eq!(window.render(cx), "main 1x1 light autosave:dirty");
    assert_eq!(window.render(cx), "main 1x1 light autosave:clean");
    // Two shared references render at once; each render still counts.
    let (first, second) = (&window, &window);
    assert_eq!(first.render(cx), second.render(cx));
    assert_eq!(window.child::<Scope<Autosave>>().map(|autosave| autosave.renders()), Some(5));
    drop(window);
    assert_eq!(log.take(), ["autosave: closed after 5 renders"]);
}

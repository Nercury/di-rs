//! judge probe: prints what the context argument costs as `CX` lines. See the crate docs.
#![forbid(unsafe_code)]

use std::rc::Rc;

use cx_burden::callbacks::{with_leaked_registry, with_shared_registry};
use cx_burden::{Bound, BoundWindowOps, Shown};
use di::{Builder, Cx, Registry, Scope};
use editor_core::{Window, WindowOps, open_window};
use mod_autosave::Autosave;
use mod_statusbar::StatusBar;

fn registry() -> Registry {
    let mut builder = Builder::new();
    mod_theme::register(&mut builder);
    mod_logger::register(&mut builder, None);
    mod_statusbar::register(&mut builder, None);
    mod_clock::register(&mut builder, None);
    mod_autosave::register(&mut builder, None);
    mod_backup::register(&mut builder, None);
    cx_burden::register_gutter(&mut builder);
    builder.build()
}

fn main() {
    let registry = registry();
    let cx = registry.cx();

    // The design as it is: the context at every call.
    let mut window = open_window(cx, "main");
    window.resize(cx, 1024, 768);
    let with_cx = window.render(cx);

    // A handle that carries the context: the same calls without it.
    let mut bound = Bound::create(cx, Window::new("main"));
    bound.resize(1024, 768);
    let without_cx = bound.render();
    println!("CX same rendering with and without the argument: {}", with_cx == without_cx);
    println!("CX rendering: {without_cx}");
    println!("CX through Display: {}", Shown(&window, cx));

    println!(
        "CX sizes: Cx {} B, Window {} B, Scope<Window> {} B, Bound<Window> {} B",
        size_of::<Cx<'_>>(),
        size_of::<Window>(),
        size_of::<Scope<Window>>(),
        size_of::<Bound<'_, Window>>()
    );
    // What a pointer to the registry in every scope would add to this window: one per scope.
    let scopes = 1
        + usize::from(window.child::<Scope<StatusBar>>().is_some())
        + usize::from(window.child::<Scope<Autosave>>().is_some())
        + usize::from(window.child::<Scope<cx_burden::Gutter>>().is_some());
    println!(
        "CX scopes in this window: {scopes}; a `&Registry` in each would add {} B, an `Rc<Registry>` the same plus {scopes} count updates per create and per drop",
        scopes * size_of::<&Registry>()
    );

    // An app type that owns registry and windows together; it moves as one value.
    let mut app = cx_burden::owning::App::new(self::registry());
    let first = app.open("owned");
    app.resize(first, 320, 200);
    let app = Box::new(app);
    println!("CX app that owns registry and windows ({} B, no lifetime): {}", size_of_val(&*app), app.render(first));

    // Callbacks that must be 'static.
    let leaked: &'static Registry = Box::leak(Box::new(self::registry()));
    let mut callbacks = with_leaked_registry(leaked);
    callbacks[0]();
    println!("CX 'static callbacks, registry leaked: {}", callbacks[1]());
    let mut callbacks = with_shared_registry(Rc::new(self::registry()));
    callbacks[0]();
    println!("CX 'static callbacks, registry in an Rc: {}", callbacks[1]());
}

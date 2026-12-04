//! API review: what infers with the dispatch on the context. Has to compile and run.
use std::rc::Rc;

use di::{Builder, Cx, Scope};
use wrong_turns::{Logger, Render, Resized, Window};

// Functions instead of closures, with the signatures written out.
fn make_logger(_: Cx<'_>, _: &mut Window) -> Logger {
    Logger { resizes: 0 }
}

fn count_resize(_: Cx<'_>, _: &mut Window, logger: &mut Logger, _: &mut (u32, u32)) {
    logger.resizes += 1;
}

fn show_resizes(_: Cx<'_>, _: &Window, logger: &Logger, out: &mut &mut String) {
    out.push_str(&format!(" resizes={}", logger.resizes));
}

// `&mut Scope` passed on to `emit_mut` twice: the first call has to reborrow, not move.
fn resize_twice(window: &mut Scope<Window>, cx: Cx<'_>) {
    cx.emit_mut::<Resized>(window, &mut (1, 1));
    cx.emit_mut::<Resized>(window, &mut (2, 2));
    window.size = (2, 2);
    // `&mut Scope` where `&Scope` is taken.
    let mut out = String::new();
    cx.emit::<Render>(window, &mut &mut out);
}

fn main() {
    let mut builder = Builder::new();
    builder
        .attach(make_logger)
        .on_mut::<Resized>(count_resize)
        .on::<Render>(show_resizes);
    // Hooks without a child: parameter types follow from the event named on the call.
    builder.on::<Render>(|_, window, out| out.push_str(&format!(" dark={}", window.dark)));
    builder.on_mut::<Resized>(|_, window, size| window.size = *size);
    // A hook of a patch gets `&()` as its child.
    builder
        .attach(|_, window: &mut Window| window.dark = true)
        .on::<Render>(|_, _, (), out| out.push_str(" patched"));
    let registry = builder.build();
    let cx = registry.cx();

    let mut window = cx.create(Window::new("main"));
    resize_twice(&mut window, cx);
    assert_eq!(window.size, (2, 2));
    assert_eq!(Scope::child::<Logger>(&window).unwrap().resizes, 2);

    let mut out = String::new();
    cx.emit::<Render>(&window, &mut &mut out);
    assert_eq!(out, " resizes=2 dark=true patched");

    // A scope behind other pointers: deref coercion at the call.
    let mut boxed = Box::new(cx.create(Window::new("boxed")));
    cx.emit_mut::<Resized>(&mut boxed, &mut (3, 3));
    assert_eq!(boxed.size, (3, 3));
    assert_eq!(Scope::child::<Logger>(&boxed).unwrap().resizes, 1);
    assert_eq!(Scope::child_count(&boxed), 1);
    let counted = Rc::new(cx.create(Window::new("counted")));
    let mut out = String::new();
    cx.emit::<Render>(&counted, &mut &mut out);
    assert_eq!(out, " resizes=0 dark=true patched");
    assert!(Scope::child::<Logger>(&counted).is_some());

    // The child type inferred from where the result goes.
    let logger: Option<&Logger> = Scope::child(&window);
    assert!(logger.is_some());
    println!("ok");
}

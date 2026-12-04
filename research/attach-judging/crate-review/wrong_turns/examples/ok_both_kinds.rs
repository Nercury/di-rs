//! API review: `Event` and `EventMut` are two traits of one shape, and nothing keeps one marker
//! type from implementing both. It is then two events under one name: `on` and `emit` use one
//! table of hooks, `on_mut` and `emit_mut` another. Has to compile and run.
use di::{Builder, Event, EventMut};
use wrong_turns::Window;

struct Changed;

impl Event for Changed {
    type Parent = Window;
    type Args<'a> = Vec<&'static str>;
}

impl EventMut for Changed {
    type Parent = Window;
    type Args<'a> = Vec<&'static str>;
}

fn main() {
    let mut builder = Builder::new();
    builder.on::<Changed>(|_, _, seen| seen.push("shared hook"));
    builder.on_mut::<Changed>(|_, _, seen| seen.push("exclusive hook"));
    let registry = builder.build();
    let cx = registry.cx();
    let mut window = cx.create(Window::new("main"));

    let mut seen = Vec::new();
    cx.emit::<Changed>(&window, &mut seen);
    assert_eq!(seen, ["shared hook"]);
    let mut seen = Vec::new();
    cx.emit_mut::<Changed>(&mut window, &mut seen);
    assert_eq!(seen, ["exclusive hook"]);
    println!("one marker type, two events: each emit reaches only the hooks of its own kind");
}

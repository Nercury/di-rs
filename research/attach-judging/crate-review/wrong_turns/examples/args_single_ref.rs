//! Wrong turn: `Args<'a> = &'a mut String`, and the emitter passes `&mut out` once.
use di::Builder;
use wrong_turns::{Render, Window};

fn main() {
    let registry = Builder::new().build();
    let cx = registry.cx();
    let window = cx.create(Window::new("main"));
    let mut out = String::new();
    cx.emit::<Render>(&window, &mut out);
}

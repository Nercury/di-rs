//! Wrong turn: the emit called on the scope, which is where the event happens.
use di::Builder;
use wrong_turns::{Render, Resized, Window};

fn main() {
    let registry = Builder::new().build();
    let cx = registry.cx();
    let mut window = cx.create(Window::new("main"));
    let mut out = String::new();
    window.emit::<Render>(cx, &mut &mut out);
    window.emit_mut::<Resized>(cx, &mut (1, 2));
}

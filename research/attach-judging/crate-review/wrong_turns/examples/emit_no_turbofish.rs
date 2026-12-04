//! Wrong turn: the event is not named on the emit.
use di::Builder;
use wrong_turns::Window;

fn main() {
    let registry = Builder::new().build();
    let cx = registry.cx();
    let window = cx.create(Window::new("main"));
    let mut out = String::new();
    cx.emit(&window, &mut &mut out);
}

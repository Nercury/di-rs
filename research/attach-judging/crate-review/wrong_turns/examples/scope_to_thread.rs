//! Wrong turn: a window is created on one thread and handed to another.
use di::Builder;
use wrong_turns::Window;

fn main() {
    let registry = Builder::new().build();
    let window = registry.cx().create(Window::new("main"));
    std::thread::spawn(move || drop(window)).join().unwrap();
}

//! Wrong turn: a window is read by a scoped thread.
use di::Builder;
use wrong_turns::Window;

fn main() {
    let registry = Builder::new().build();
    let window = registry.cx().create(Window::new("main"));
    std::thread::scope(|threads| {
        threads.spawn(|| window.title.len());
    });
}

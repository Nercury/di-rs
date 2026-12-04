//! Wrong turn: a worker thread creates the window and returns it.
use std::sync::Arc;

use di::Builder;
use wrong_turns::Window;

fn main() {
    let registry = Arc::new(Builder::new().build());
    let worker = Arc::clone(&registry);
    let window = std::thread::spawn(move || worker.cx().create(Window::new("main")))
        .join()
        .unwrap();
    drop(window);
}

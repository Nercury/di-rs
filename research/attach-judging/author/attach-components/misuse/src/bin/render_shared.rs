// Mistake: rendering through a shared reference.
use di::{Registry, Scope};
use editor_core::{Window, WindowOps, open_window};

fn show(window: &Scope<Window>) -> String {
    window.render()
}

fn main() {
    let registry = Registry::new();
    let window = open_window(&registry, "main");
    println!("render: {}", show(&window));
}

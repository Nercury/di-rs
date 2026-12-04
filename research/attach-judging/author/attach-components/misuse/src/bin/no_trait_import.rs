// Mistake: the app forgets to import the extension trait that carries the behaviour.
use di::Registry;
use editor_core::open_window;

fn main() {
    let registry = Registry::new();
    let mut window = open_window(&registry, "main");
    window.resize(1, 1);
    println!("render: {}", window.render());
}

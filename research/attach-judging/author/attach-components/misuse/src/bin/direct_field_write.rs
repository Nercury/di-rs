// Mistake: the holder changes the size through DerefMut instead of calling `resize`.
use di::Registry;
use editor_core::{Log, WindowOps, open_window};

fn main() {
    let log = Log::default();
    let mut registry = Registry::new();
    mod_logger::register(&mut registry, Some(log.clone()));
    mod_autosave::register(&mut registry, Some(log.clone()));
    let mut window = open_window(&registry, "main");
    window.size = (1, 1);
    println!("render: {}", window.render());
}

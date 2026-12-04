// Mistake: the app runs one crate's registration twice.
use di::Registry;
use editor_core::{Log, WindowOps, open_window};

fn main() {
    let log = Log::default();
    let mut registry = Registry::new();
    mod_theme::register(&mut registry);
    mod_theme::register(&mut registry);
    println!("theme twice: accepted");
    mod_autosave::register(&mut registry, Some(log.clone()));
    mod_autosave::register(&mut registry, Some(log.clone()));
    let mut window = open_window(&registry, "main");
    println!("render: {}", window.render());
}

// Mistake: registering while a window is alive.
use di::Registry;
use editor_core::{Log, WindowOps, open_window};

fn main() {
    let log = Log::default();
    let mut registry = Registry::new();
    let mut early = open_window(&registry, "early");
    mod_theme::register(&mut registry);
    mod_autosave::register(&mut registry, Some(log.clone()));
    println!("early: {}", early.render());
    let mut late = open_window(&registry, "late");
    println!("late: {}", late.render());
    mod_logger::register(&mut registry, None);
}

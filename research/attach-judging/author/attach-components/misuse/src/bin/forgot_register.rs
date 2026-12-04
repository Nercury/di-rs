// Mistake: the app registers the mod of a mod but forgets the mod it belongs to.
use di::{Registry, Scope};
use editor_core::{Log, WindowOps, open_window};

fn main() {
    let log = Log::default();
    let mut registry = Registry::new();
    mod_theme::register(&mut registry);
    // mod_autosave::register(&mut registry, Some(log.clone()));   <- forgotten
    mod_backup::register(&mut registry, Some(log.clone()));
    let mut window = open_window(&registry, "main");
    println!("render: {}", window.render());
    println!("autosave by type: {}", window.get::<Scope<mod_autosave::Autosave>>().is_some());
    drop(window);
    println!("log: {:?}", log.take());
}

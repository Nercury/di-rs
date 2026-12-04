// Mistake: the app registers the mod of a mod but forgets the mod it belongs to.
use di::Registry;
use editor_core::probe::Sink;

fn main() {
    let sink = Sink::default();
    let mut registry = Registry::new();
    mod_theme::register(&mut registry);
    // mod_autosave::register(&mut registry, Some(sink.clone()));   <- forgotten
    mod_backup::register(&mut registry, Some(sink.clone()));
    let window = editor_core::open_window(&registry, "main");
    println!("render: {}", window.render());
    println!("autosave by type: {}", window.get_mod::<mod_autosave::Autosave>().is_some());
    drop(window);
    println!("sink: {:?}", sink.borrow());
}

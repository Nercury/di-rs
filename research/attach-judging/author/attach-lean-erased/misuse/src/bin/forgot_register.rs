// Mistake: the app registers the mod of a mod but forgets the mod it belongs to.
use core::Log;
use di::Builder;

fn main() {
    let log = Log::new();
    let mut builder = Builder::new();
    mod_theme::register(&mut builder);
    // mod_autosave::register(&mut builder, Some(log.clone()));   <- forgotten
    mod_backup::register(&mut builder, Some(log.clone()));
    let registry = builder.build();
    let window = core::open_window(registry.cx(), "main");
    println!("render: {}", window.render());
    println!("autosave by type: {}", mod_autosave::of(&window).is_some());
    drop(window);
    println!("log: {:?}", log.take());
}

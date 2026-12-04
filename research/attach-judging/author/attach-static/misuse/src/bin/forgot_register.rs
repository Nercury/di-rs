// Mistake: the app registers the mod of a mod but forgets the mod it belongs to.
use core::{OpenWindow, Sink};
use di::Registry;

fn main() {
    let sink = Sink::default();
    let registry = Registry::new()
        .with(core::register())
        .with(mod_theme::register())
        // .with(mod_autosave::register(Some(sink.clone())))   <- forgotten
        .with(mod_backup::register(Some(sink.clone())));
    let window = core::open_window(&registry, "main");
    println!("{}", window.render());
}

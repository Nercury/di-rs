// Mistake: the app runs one crate's registration twice.
use core::{OpenWindow, Sink};
use di::Registry;

fn main() {
    let sink = Sink::default();
    let registry = Registry::new()
        .with(core::register())
        .with(mod_autosave::register(Some(sink.clone())))
        .with(mod_autosave::register(Some(sink.clone())));
    let window = core::open_window(&registry, "main");
    println!("{}", window.render());
}

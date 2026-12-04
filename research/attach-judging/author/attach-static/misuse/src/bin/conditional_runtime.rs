// The app decides at run time (a config flag) whether a mod is registered.
use core::{OpenWindow, Sink};
use di::Registry;

fn main() {
    let sink = Sink::default();
    let with_autosave = std::env::args().count() > 1;
    let registry = Registry::new().with(core::register());
    let registry = if with_autosave { registry.with(mod_autosave::register(Some(sink.clone()))) } else { registry };
    let window = core::open_window(&registry, "main");
    println!("{}", window.render());
}

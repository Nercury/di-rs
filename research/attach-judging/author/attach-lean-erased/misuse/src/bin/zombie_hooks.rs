// After the children are gone (`into_parent`), what the mods installed in the window stays.
use core::{Log, Window};
use di::Builder;

fn main() {
    let log = Log::new();
    let mut builder = Builder::new();
    mod_logger::register(&mut builder, Some(log.clone()));
    mod_autosave::register(&mut builder, Some(log.clone()));
    let registry = builder.build();
    let mut window = core::open_window(registry.cx(), "main");
    window.resize(1, 1);
    println!("with mods:      {}", window.render());
    let mut window: Window = window.into_parent();
    println!("children gone:  {:?}", log.take());
    window.resize(2, 2);
    window.resize(3, 3);
    println!("bare window:    {}", window.render());
}

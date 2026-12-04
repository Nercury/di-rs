// Mistake: the app runs the registration of a leaf mod twice. Accepted: attached twice.
use core::{OpenWindow, Sink};
use di::Registry;

fn main() {
    let sink = Sink::default();
    let registry = Registry::new()
        .with(core::register())
        .with(mod_autosave::register(Some(sink.clone())))
        .with(mod_backup::register(Some(sink.clone())))
        .with(mod_backup::register(Some(sink.clone())));
    let mut window = core::open_window(&registry, "main");
    window.resize(1, 1);
    println!("{}", window.render());
    drop(window);
    println!("{:?}", sink.borrow());
}

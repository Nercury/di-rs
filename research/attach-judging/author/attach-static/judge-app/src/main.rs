#![forbid(unsafe_code)]

use core::{OpenWindow, Sink, Window};
use di::Registry;
use mod_backup::Backup;

fn main() {
    let sink = Sink::default();
    let registry = Registry::new()
        .with(core::register())
        .with(mod_theme::register())
        .with(mod_logger::register(Some(sink.clone())))
        .with(mod_statusbar::register(Some(sink.clone())))
        .with(mod_clock::register(Some(sink.clone())))
        .with(mod_autosave::register(Some(sink.clone())))
        .with(mod_backup::register(Some(sink.clone())));

    let mut window = core::open(&registry, Window::new("main").record_drop(&sink));
    println!("render 1: {}", window.render());
    window.resize(1024, 768);
    println!("render 2: {}", window.render());
    println!("render 3: {}", window.render());
    {
        let autosave: &mod_autosave::Attached<_> = window.child();
        let backup: &Backup = autosave.0.child();
        println!(
            "by type: renders={} dirty={} backup flushes={}",
            autosave.0.renders(),
            autosave.0.is_dirty(),
            backup.flushes()
        );
    }
    println!("window type: {}", std::any::type_name_of_val(&window));
    drop(window);
    for line in sink.borrow().iter() {
        println!("drop: {line}");
    }
}

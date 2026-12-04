#![forbid(unsafe_code)]

use di::Registry;
use editor_core::probe::Sink;
use mod_autosave::Autosave;
use mod_backup::Backup;

fn main() {
    let sink = Sink::default();
    let mut registry = Registry::new();
    mod_theme::register(&mut registry);
    mod_logger::register(&mut registry, Some(sink.clone()));
    mod_statusbar::register(&mut registry, Some(sink.clone()));
    mod_clock::register(&mut registry, Some(sink.clone()));
    mod_autosave::register(&mut registry, Some(sink.clone()));
    mod_backup::register(&mut registry, Some(sink.clone()));

    let mut window = editor_core::open_window(&registry, "main");
    window.observe_drop(&sink);
    println!("render 1: {}", window.render());
    window.resize(1024, 768);
    println!("render 2: {}", window.render());
    println!("render 3: {}", window.render());
    let autosave = window.get_mod::<Autosave>().expect("autosave attached");
    println!(
        "by type: renders={} dirty={} backup flushes={:?}",
        autosave.renders(),
        autosave.is_dirty(),
        autosave.get_mod::<Backup>().map(|backup| backup.flushes())
    );
    drop(window);
    for line in sink.borrow().iter() {
        println!("drop: {line}");
    }
}

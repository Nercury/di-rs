#![forbid(unsafe_code)]

use di::{Registry, Scope};
use editor_core::{Log, WindowOps, open_window};
use mod_autosave::Autosave;
use mod_backup::Backup;

fn main() {
    let log = Log::default();
    let mut registry = Registry::new();
    mod_theme::register(&mut registry);
    mod_logger::register(&mut registry, Some(log.clone()));
    mod_statusbar::register(&mut registry, Some(log.clone()));
    mod_clock::register(&mut registry, Some(log.clone()));
    mod_autosave::register(&mut registry, Some(log.clone()));
    mod_backup::register(&mut registry, Some(log.clone()));

    let mut window = open_window(&registry, "main");
    window.record_drop(log.clone());
    println!("render 1: {}", window.render());
    window.resize(1024, 768);
    println!("render 2: {}", window.render());
    println!("render 3: {}", window.render());
    let autosave = window.get::<Scope<Autosave>>().expect("autosave attached");
    println!(
        "by type: renders={} dirty={} backup flushes={:?}",
        autosave.renders(),
        autosave.is_dirty(),
        autosave.get::<Backup>().map(|backup| backup.flushes())
    );
    drop(window);
    for line in log.take() {
        println!("drop: {line}");
    }
}

#![forbid(unsafe_code)]

use core::Log;
use di::Builder;

fn main() {
    let log = Log::new();
    let mut builder = Builder::new();
    mod_theme::register(&mut builder);
    mod_logger::register(&mut builder, Some(log.clone()));
    mod_statusbar::register(&mut builder, Some(log.clone()));
    mod_clock::register(&mut builder, Some(log.clone()));
    mod_autosave::register(&mut builder, Some(log.clone()));
    mod_backup::register(&mut builder, Some(log.clone()));
    let registry = builder.build();

    let mut window = core::open_window(registry.cx(), "main");
    window.log_drop(log.clone());
    println!("render 1: {}", window.render());
    window.resize(1024, 768);
    println!("render 2: {}", window.render());
    println!("render 3: {}", window.render());
    let autosave = mod_autosave::of(&window).expect("autosave attached");
    println!(
        "by type: renders={} dirty={} backup flushes={:?}",
        autosave.renders(),
        autosave.is_dirty(),
        autosave.child::<mod_backup::Backup>().map(|backup| backup.flushes())
    );
    drop(window);
    for line in log.take() {
        println!("drop: {line}");
    }
}

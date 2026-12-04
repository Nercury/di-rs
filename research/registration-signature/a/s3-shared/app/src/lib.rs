//! The main crate: the only one that names every mod.

#![forbid(unsafe_code)]

use di::{Builder, Scope};

use editor_core::{Log, WindowOps, open_window};
use mod_logger::Logger;

pub fn register_all(builder: &mut Builder, log: &Log) {
    mod_theme::register(builder);
    // Before the two crates that build on it; they do not register it themselves.
    mod_palette::register(builder);
    mod_logger::register(builder, Some(log.clone()));
    mod_statusbar::register(builder, Some(log.clone()));
    mod_clock::register(builder, Some(log.clone()));
    mod_db::register(builder, "db://local".to_string());
    mod_fetch::register(builder, "en".to_string());
}

/// Registers, locks, opens a window, renders it, resizes it twice, renders it again and drops
/// it. Returns the two renderings followed by what was dropped, in order.
pub fn run() -> Vec<String> {
    let log = Log::default();
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    let registry = builder.build();
    let cx = registry.cx();

    let mut window = open_window(cx, "main");
    window.record_drop(log.clone());
    let mut lines = vec![window.render(cx)];
    window.resize(cx, 1024, 768);
    window.resize(cx, 640, 480);
    lines.push(window.render(cx));
    assert_eq!(Scope::child::<Logger>(&window).map(|logger| logger.resizes), Some(2));

    drop(window);
    lines.extend(log.take());
    lines
}

//! The main crate: the only one that names every mod.

#![forbid(unsafe_code)]

use di::{Builder, Scope};

use editor_core::{Log, WindowOps, open_window_async};
use mod_clock::ClockPlugin;
use mod_db::DbPlugin;
use mod_fetch::FetchPlugin;
use mod_logger::{Logger, LoggerPlugin};
use mod_statusbar::StatusBarPlugin;
use mod_theme::ThemePlugin;

pub fn register_all(builder: &mut Builder, log: &Log) {
    builder.disable::<mod_palette::PalettePlugin>();
    builder.add(ThemePlugin);
    builder.add(LoggerPlugin { sink: Some(log.clone()) });
    builder.add(StatusBarPlugin { dropped: Some(log.clone()) });
    builder.add(ClockPlugin { dropped: Some(log.clone()) });
    builder.add(DbPlugin { url: "db://local".to_string() });
    builder.add(FetchPlugin { lang: "en".to_string() });
}

/// Registers, locks, opens a window, renders it, resizes it twice, renders it again and drops
/// it. Returns the two renderings followed by what was dropped, in order.
pub fn run() -> Vec<String> {
    let log = Log::default();
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    let registry = builder.build();
    let cx = registry.cx();

    let opened = support::block_on(open_window_async(cx, "main"));
    let mut window = opened.expect("the database is reachable");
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

//! judge probe: the same run as `judge-app` with the plain-struct variants of the two extra mods,
//! which hook the exclusive event a third crate (`ext-repaint`) added to `Window`. The app has
//! to call `repaint`, which needs `&mut`, instead of core's `render`.
#![forbid(unsafe_code)]

use std::process::ExitCode;

use di::{Builder, Scope};
use editor_core::{Log, WindowOps, open_window};
use ext_repaint::RepaintOps;
use mod_autosave_plain::Autosave;
use mod_backup_plain::Backup;

fn main() -> ExitCode {
    let log = Log::new();
    let mut builder = Builder::new();
    mod_theme::register(&mut builder);
    mod_logger::register(&mut builder, Some(log.clone()));
    mod_statusbar::register(&mut builder, Some(log.clone()));
    mod_clock::register(&mut builder, Some(log.clone()));
    mod_autosave_plain::register(&mut builder, Some(log.clone()));
    mod_backup_plain::register(&mut builder, Some(log.clone()));
    let registry = builder.build();
    let cx = registry.cx();

    let mut window = open_window(cx, "main");
    window.record_drop(log.clone());
    let first = window.repaint(cx);
    window.resize(cx, 1024, 768);
    let renders = [first, window.repaint(cx), window.repaint(cx)];
    let autosave = window.child::<Scope<Autosave>>().expect("autosave attached");
    let by_type = format!(
        "renders={} dirty={} backup flushes={:?}",
        autosave.renders(),
        autosave.is_dirty(),
        autosave.child::<Backup>().map(|backup| backup.flushes())
    );
    // What the app loses when it forgets: core's `render` runs without the autosave's part.
    println!("INFO core's render on the same window: {}", window.render(cx));
    drop(window);
    let drops = log.take();

    let mut window = open_window(cx, "plain");
    window.record_drop(log.clone());
    let _plain = window.into_parent();
    judge_app::report(&renders, &by_type, &drops, &log.take())
}

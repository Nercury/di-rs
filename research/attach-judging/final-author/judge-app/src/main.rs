//! judge probe: the main crate with all six registrations (theme, logger, statusbar, clock,
//! autosave, backup). Same run as the earlier judge apps of the four candidates: three renders
//! around one resize, the mods' values by type, the drop order. Exits with status 1 if an
//! expectation failed.
#![forbid(unsafe_code)]

use std::process::ExitCode;

use di::{Builder, Scope};
use editor_core::{Log, WindowOps, open_window};
use measure::alloc::{Counting, count};
use mod_autosave::Autosave;
use mod_backup::Backup;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn main() -> ExitCode {
    let log = Log::new();
    let mut builder = Builder::new();
    mod_theme::register(&mut builder);
    mod_logger::register(&mut builder, Some(log.clone()));
    mod_statusbar::register(&mut builder, Some(log.clone()));
    mod_clock::register(&mut builder, Some(log.clone()));
    mod_autosave::register(&mut builder, Some(log.clone()));
    mod_backup::register(&mut builder, Some(log.clone()));
    let registry = builder.build();
    let cx = registry.cx();

    let mut window = open_window(cx, "main");
    window.record_drop(log.clone());
    let first = window.render(cx);
    window.resize(cx, 1024, 768);
    let renders = [first, window.render(cx), window.render(cx)];
    let autosave = window.child::<Scope<Autosave>>().expect("autosave attached");
    let by_type = format!(
        "renders={} dirty={} backup flushes={:?}",
        autosave.renders(),
        autosave.is_dirty(),
        autosave.child::<Backup>().map(|backup| backup.flushes())
    );
    println!(
        "INFO children of the window: {}, of the autosave: {}; Scope<Autosave> is {} bytes, Autosave {}",
        window.child_count(),
        autosave.child_count(),
        size_of::<Scope<Autosave>>(),
        size_of::<Autosave>()
    );
    drop(window);
    let drops = log.take();

    // What a window with all six mods allocates. The title is the first allocation.
    let (window, six) = count(|| open_window(cx, "main"));
    drop(window);
    log.take();
    println!(
        "INFO create with six mods: {} allocations, {} reallocations, sizes {:?}",
        six.allocs, six.reallocs, six.sizes
    );

    // The plain window back: the mods' values die first, newest first; the window stays.
    let mut window = open_window(cx, "plain");
    window.record_drop(log.clone());
    let plain: editor_core::Window = window.into_parent();
    let into_parent = log.take();
    println!("INFO into_parent returned `{}` at {:?}, {:?}", plain.title, plain.size, plain.theme);

    judge_app::report(&renders, &by_type, &drops, &into_parent)
}

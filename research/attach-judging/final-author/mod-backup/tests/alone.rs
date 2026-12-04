//! judge probe: testing the mod of a mod needs the mod it belongs to and core's window, because
//! only `mod-autosave` can build an `Autosave`.

use di::{Builder, Scope};
use editor_core::{WindowOps, open_window};
use mod_autosave::{Autosave, Log};
use mod_backup::Backup;

#[test]
fn the_backup_mod_with_its_parent() {
    let log = Log::new();
    let mut builder = Builder::new();
    mod_autosave::register(&mut builder, None);
    mod_backup::register(&mut builder, Some(log.clone()));
    let registry = builder.build();
    let cx = registry.cx();

    let mut window = open_window(cx, "main");
    for size in 1..=3 {
        window.resize(cx, size, size);
        window.render(cx);
    }
    window.render(cx);
    let autosave = window.child::<Scope<Autosave>>().expect("autosave attached");
    assert_eq!(autosave.child::<Backup>().map(|backup| backup.flushes()), Some(3));
    // The window's own plain value comes back without the mods; they die first, newest first.
    let plain = window.into_parent();
    assert_eq!(log.take(), ["backup: closed after 3 flushes"]);
    assert_eq!(plain.size, (3, 3));
}

//! App author: registers the mod of a mod (backup) but forgets the mod it belongs to (autosave).
//! Second part, not a mistake: the two are registered in the reverse order.

use di::{Builder, Scope};
use editor_core::{Log, WindowOps, open_window};
use mod_autosave::Autosave;
use mod_backup::Backup;

fn main() {
    let log = Log::new();
    let mut builder = Builder::new();
    mod_theme::register(&mut builder);
    // mod_autosave::register(&mut builder, Some(log.clone()));   <- forgotten
    mod_backup::register(&mut builder, Some(log.clone()));
    let registry = builder.build();
    let cx = registry.cx();
    let window = open_window(cx, "main");
    println!("render: {}", window.render(cx));
    println!("autosave by type: {}", window.child::<Scope<Autosave>>().is_some());
    drop(window);
    println!("log: {:?}", log.take());
    println!("OUTCOME silent: the backup mod was accepted and never ran");

    let mut builder = Builder::new();
    mod_backup::register(&mut builder, Some(log.clone()));
    mod_autosave::register(&mut builder, Some(log.clone()));
    let registry = builder.build();
    let cx = registry.cx();
    let window = open_window(cx, "main");
    println!("backup registered before autosave: {}", window.render(cx));
    let backup = window.child::<Scope<Autosave>>().and_then(|autosave| autosave.child::<Backup>());
    println!("backup attached: {}", backup.is_some());
}

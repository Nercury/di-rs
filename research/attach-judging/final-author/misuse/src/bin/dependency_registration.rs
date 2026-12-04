//! Mod author: the backup mod is useless without the autosave mod, so its registration runs the
//! autosave's registration itself, to spare the app the forgotten middle mod. An app that lists
//! both, as the scenario's app lists every crate, then runs the autosave's registration twice.
//!
//! `dependency_registration`       the app lists only the backup mod: works
//! `dependency_registration both`  the app lists both: the second registration is rejected

use di::Builder;
use editor_core::{Log, WindowOps, open_window};

/// What `mod_backup::register` would be if it pulled in the mod it depends on.
fn register_backup_with_its_dependency(builder: &mut Builder, sink: Option<Log>) {
    mod_autosave::register(builder, sink.clone());
    mod_backup::register(builder, sink);
}

fn main() {
    let both = std::env::args().nth(1).is_some_and(|arg| arg == "both");
    let mut builder = Builder::new();
    if both {
        mod_autosave::register(&mut builder, None);
    }
    register_backup_with_its_dependency(&mut builder, None);
    let registry = builder.build();
    let cx = registry.cx();
    println!("render: {}", open_window(cx, "main").render(cx));
    println!("OUTCOME works only while no other registration runs the autosave's as well");
}

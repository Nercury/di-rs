// After the leaf mod was registered twice, reaching its child by type.
use core::Sink;
use di::Registry;
use mod_backup::Backup;

fn main() {
    let sink = Sink::default();
    let registry = Registry::new()
        .with(core::register())
        .with(mod_autosave::register(Some(sink.clone())))
        .with(mod_backup::register(Some(sink.clone())))
        .with(mod_backup::register(Some(sink.clone())));
    let window = core::open_window(&registry, "main");
    let autosave: &mod_autosave::Attached<_> = window.child();
    let backup: &Backup = autosave.0.child();
    println!("{}", backup.flushes());
}

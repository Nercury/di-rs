// Mistake: the holder asks the window for a child that belongs to the autosave.
use core::Sink;
use di::Registry;
use mod_backup::Backup;

fn main() {
    let sink = Sink::default();
    let registry = Registry::new()
        .with(core::register())
        .with(mod_autosave::register(Some(sink.clone())))
        .with(mod_backup::register(Some(sink.clone())));
    let window = core::open_window(&registry, "main");
    let backup = window.child::<Backup, _>();
    println!("{}", backup.flushes());
}

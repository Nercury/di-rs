// Mistake: a mod of `Autosave` hooks an event that only window scopes emit.
use di::Registry;
use editor_core::{Log, Resized, WindowOps, open_window};
use mod_autosave::Autosave;

struct Seen(u32);

fn main() {
    let log = Log::default();
    let mut registry = Registry::new();
    mod_autosave::register(&mut registry, Some(log.clone()));
    registry.attach(|_, _: &mut Autosave| Seen(0)).on(|_, seen, _: &mut Resized| seen.0 += 1);
    let mut window = open_window(&registry, "main");
    window.resize(1, 1);
    window.resize(2, 2);
    let seen = window.get::<di::Scope<Autosave>>().and_then(|autosave| autosave.get::<Seen>()).map(|seen| seen.0);
    println!("resizes seen by the mod of autosave: {seen:?}");
}

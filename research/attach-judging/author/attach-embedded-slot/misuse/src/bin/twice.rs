// Mistake: the app runs one crate's registration twice.
use di::Registry;
use editor_core::probe::Sink;

fn main() {
    let sink = Sink::default();
    let mut registry = Registry::new();
    mod_autosave::register(&mut registry, Some(sink.clone()));
    mod_autosave::register(&mut registry, Some(sink.clone()));
}

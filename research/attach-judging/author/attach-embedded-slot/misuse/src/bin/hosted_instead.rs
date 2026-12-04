// Mistake: the mod of a mod registers for `Hosted<Autosave>` (the wrapper for types without a
// slot) although `Autosave` has a slot of its own.
use di::{Hosted, Registry};
use editor_core::probe::Sink;
use mod_autosave::Autosave;

struct Tag;

fn main() {
    let sink = Sink::default();
    let mut registry = Registry::new();
    mod_autosave::register(&mut registry, Some(sink.clone()));
    registry.attach(|_, autosave: &mut Hosted<Autosave>| {
        autosave.label.push_str("+tag");
        Tag
    });
    let window = editor_core::open_window(&registry, "main");
    println!("render: {}", window.render());
}

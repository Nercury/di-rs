// Mistake: the mod of a mod names the type it sees in the window's scope (`Scope<Autosave>`)
// instead of the type that was passed to `create` (`Autosave`).
use core::Log;
use di::{Builder, Scope};
use mod_autosave::Autosave;

struct Tag;

fn main() {
    let log = Log::new();
    let mut builder = Builder::new();
    mod_autosave::register(&mut builder, Some(log.clone()));
    builder.attach(|_, autosave: &mut Scope<Autosave>| {
        autosave.label.push_str("+tag");
        Tag
    });
    let registry = builder.build();
    let window = core::open_window(registry.cx(), "main");
    println!("render: {}", window.render());
    let autosave = mod_autosave::of(&window).unwrap();
    println!("children of autosave: {}", autosave.child_count());
}

// Mistake: the mod of a mod names the component type it sees in the window's scope
// (`Scope<Autosave>`) instead of the type that was passed to `create` (`Autosave`).
use di::{Registry, Scope};
use editor_core::{Log, WindowOps, open_window};
use mod_autosave::Autosave;

struct Tag;

fn main() {
    let log = Log::default();
    let mut registry = Registry::new();
    mod_autosave::register(&mut registry, Some(log.clone()));
    registry.attach(|_, autosave: &mut Scope<Autosave>| {
        autosave.label.push_str("+tag");
        Tag
    });
    let mut window = open_window(&registry, "main");
    println!("render: {}", window.render());
    let autosave = window.get::<Scope<Autosave>>().unwrap();
    println!("components of autosave: {}", autosave.component_count());
}

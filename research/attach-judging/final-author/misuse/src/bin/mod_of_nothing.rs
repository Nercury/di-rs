//! Mod author: a mod for a type that nothing creates through the registry.
//!
//! 1. The mod of a mod names the type it sees as a child in the window's scope
//!    (`Scope<Autosave>`) instead of the type that was handed to `create` (`Autosave`). The
//!    constructor even compiles unchanged, because the scope dereferences to the autosave.
//! 2. A mod of a type that the app only ever builds by hand.

use di::{Builder, Scope};
use editor_core::{WindowOps, open_window};
use mod_autosave::Autosave;

struct Tag;

struct Document {
    title: String,
}

fn main() {
    let mut builder = Builder::new();
    mod_autosave::register(&mut builder, None);
    builder.attach(|_, autosave: &mut Scope<Autosave>| {
        autosave.label.push_str("+tag");
        Tag
    });
    builder.attach(|_, document: &mut Document| document.title.push('*'));
    let registry = builder.build();
    let cx = registry.cx();

    let window = open_window(cx, "main");
    println!("render: {}", window.render(cx));
    let autosave = window.child::<Scope<Autosave>>().expect("autosave attached");
    println!("children of the autosave: {} (wanted 1: the Tag)", autosave.child_count());
    let document = Document { title: "notes".to_string() };
    println!("document built by hand: {} (wanted notes*)", document.title);
    println!("OUTCOME silent: both mods were accepted and never ran");
}

//! App author: changes the size through `DerefMut` instead of calling `resize`, so the hooks of
//! `Resized` never run. Then the same through `parts()`, and a `swap` of two windows' parents.

use di::{Builder, Scope};
use editor_core::{WindowOps, open_window};
use mod_autosave::Autosave;
use mod_logger::Logger;

fn main() {
    let mut builder = Builder::new();
    mod_logger::register(&mut builder, None);
    mod_autosave::register(&mut builder, None);
    let registry = builder.build();
    let cx = registry.cx();

    let mut window = open_window(cx, "main");
    window.size = (1, 1);
    println!("after `window.size = (1, 1)`: {}", window.render(cx));
    let (parent, _children) = window.parts();
    parent.size = (2, 2);
    println!("after `parts().0.size = (2, 2)`: {}", window.render(cx));
    println!(
        "logger saw {} resizes, autosave dirty: {}",
        window.child::<Logger>().map_or(0, |logger| logger.resizes),
        window.child::<Scope<Autosave>>().is_some_and(|autosave| autosave.is_dirty())
    );
    window.resize(cx, 3, 3);
    println!("after `window.resize(cx, 3, 3)`: {}", window.render(cx));

    let mut other = open_window(cx, "other");
    other.resize(cx, 9, 9);
    std::mem::swap(&mut *window, &mut *other);
    println!("after swapping the parents: {} / {}", window.render(cx), other.render(cx));
    println!(
        "OUTCOME silent: writes through DerefMut and parts() skip the hooks; a swap moves the parent away from its children"
    );
}

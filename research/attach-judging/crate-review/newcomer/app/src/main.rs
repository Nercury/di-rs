//! Newcomer test, the app: registers the three mods, locks, and shares the registry between
//! two threads, three ways: by reference in `std::thread::scope`, through an `Arc`, and as a
//! `Cx<'static>` of a registry in a `static`.

use std::sync::{Arc, LazyLock};
use std::thread;

use di::{Builder, Cx, Registry, Scope};
use mod_history::History;
use mod_outline_count::Rebuilds;
use notes_core::NoteOps;

fn registry() -> Registry {
    let mut builder = Builder::new();
    mod_history::register(&mut builder);
    mod_outline::register(&mut builder);
    mod_outline_count::register(&mut builder, "count");
    builder.build()
}

/// What one thread does with its own note. Returns plain data: a scope cannot leave its thread.
fn session(cx: Cx<'_>, title: &str) -> Vec<String> {
    let mut note = notes_core::open(cx, title, "# one\ntext");
    note.edit(cx, "# one\n# two\ntext");
    note.edit(cx, "# one\n# two\n# three");
    assert!(mod_history::undo(&mut note, cx));
    mod_history::rename_with_edit_count(&mut note);

    let history = Scope::child::<History>(&note).expect("mod_history is registered");
    assert_eq!(history.edits, 3);
    assert_eq!(history.undo_depth(), 1);
    let outline = mod_outline::of(&note).expect("mod_outline is registered");
    assert_eq!(outline.headings, ["one", "two"]);
    let rebuilds = Scope::child::<Rebuilds>(outline).expect("mod_outline_count is registered");
    assert_eq!(rebuilds.count, 3);
    assert_eq!(Scope::child_count(&note), 2);
    assert_eq!(Scope::child_count(outline), 1);

    let lines = note.summary(cx);
    assert_eq!(history.summaries(), 1);
    lines
}

static SHARED: LazyLock<Registry> = LazyLock::new(registry);

fn main() {
    // 1. By reference, inside `std::thread::scope`.
    let local = registry();
    let by_reference: Vec<Vec<String>> = thread::scope(|threads| {
        let handles: Vec<_> = ["a", "b"]
            .map(|title| {
                let cx = local.cx();
                threads.spawn(move || session(cx, title))
            })
            .into_iter()
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("the thread ran"))
            .collect()
    });

    // 2. Through an `Arc`, with threads that are `'static`.
    let shared = Arc::new(registry());
    let handles: Vec<_> = ["c", "d"]
        .map(|title| {
            let registry = Arc::clone(&shared);
            thread::spawn(move || session(registry.cx(), title))
        })
        .into_iter()
        .collect();
    let through_arc: Vec<Vec<String>> = handles
        .into_iter()
        .map(|handle| handle.join().expect("the thread ran"))
        .collect();

    // 3. As a `Cx<'static>` of a registry in a `static`.
    let cx: Cx<'static> = SHARED.cx();
    let handles: Vec<_> = ["e", "f"]
        .map(|title| thread::spawn(move || session(cx, title)))
        .into_iter()
        .collect();
    let through_static: Vec<Vec<String>> = handles
        .into_iter()
        .map(|handle| handle.join().expect("the thread ran"))
        .collect();

    for lines in by_reference
        .iter()
        .chain(&through_arc)
        .chain(&through_static)
    {
        println!("{}", lines.join(" | "));
    }
}

//! Dependencies other than the parent, on `di-deps` (a patched copy of the build under test).
//!
//! P1, P2: a value the registry owns, lent through the `Cx` that every constructor and hook
//! already receives. P3: the children attached earlier, lent to a constructor.

use std::cell::Cell;

use di::{Builder, Event, EventMut};

/// A dependency that is nobody's parent: the app's settings.
struct Settings {
    font: &'static str,
    /// Shared through `&`, so what changes after the lock is a `Cell`.
    renders: Cell<u32>,
}

struct Editor {
    title: String,
}

enum Render {}
impl Event for Render {
    type Parent = Editor;
    type Args<'a> = &'a mut String;
}

enum Zoom {}
impl EventMut for Zoom {
    type Parent = Editor;
    type Args<'a> = u32;
}

struct Fonts {
    name: &'static str,
    size: u32,
}

struct Ruler {
    tick: u32,
}

fn registry() -> di::Registry {
    let mut builder = Builder::new();
    builder.provide(Settings { font: "mono", renders: Cell::new(0) });
    // P1: the constructor and the hook borrow the settings from the registry through `cx`.
    builder
        .attach(|cx, _: &mut Editor| Fonts {
            name: cx.get::<Settings>().map_or("default", |settings| settings.font),
            size: 12,
        })
        .on_mut::<Zoom>(|_, _, fonts, by| fonts.size += *by)
        .on::<Render>(|cx, editor, fonts, out| {
            let settings = cx.get::<Settings>().expect("the app provides the settings");
            settings.renders.set(settings.renders.get() + 1);
            out.push_str(&format!("{} in {} {}", editor.title, fonts.name, fonts.size));
        });
    // P3: this constructor depends on the child of the mod before it.
    builder
        .attach_with(|_, _: &mut Editor, siblings| {
            let fonts = siblings.get::<Fonts>().expect("mod-fonts registers before mod-ruler");
            Ruler { tick: fonts.size * 2 }
        })
        .on::<Render>(|_, _, ruler, out| out.push_str(&format!(", tick {}", ruler.tick)));
    builder.build()
}

#[test]
fn p1_constructors_and_hooks_borrow_what_the_registry_owns() {
    let registry = registry();
    let cx = registry.cx();
    let mut editor = cx.create(Editor { title: "notes".to_string() });
    editor.emit_mut::<Zoom>(cx, &mut 2);
    let mut out = String::new();
    editor.emit::<Render>(cx, &mut &mut out);
    assert_eq!(out, "notes in mono 14, tick 24");
    assert_eq!(cx.get::<Settings>().map(|settings| settings.renders.get()), Some(1));
    assert!(cx.get::<u8>().is_none());
}

/// P2. What it costs those who do not use it: nothing is stored per scope, and the `Cx` is the
/// same 16 bytes. A provided value is found like a table: one lookup by `TypeId`.
#[test]
fn p2_it_costs_nothing_where_it_is_not_used() {
    assert_eq!(size_of::<di::Cx<'_>>(), 16);
    assert_eq!(size_of::<di::Scope<u64>>(), 24);
}

/// P3. The order a dependency between mods needs is the registration order: registered the
/// other way round, the constructor finds nothing, at the first create and not at the lock.
#[test]
fn p3_a_dependency_on_a_sibling_is_ordered_by_registration() {
    let mut builder = Builder::new();
    builder.attach_with(|_, _: &mut Editor, siblings| Ruler {
        tick: siblings.get::<Fonts>().map_or(0, |fonts| fonts.size),
    });
    builder.attach(|_, _: &mut Editor| Fonts { name: "late", size: 12 });
    let registry = builder.build();
    let editor = registry.cx().create(Editor { title: String::new() });
    assert_eq!(editor.child::<Ruler>().map(|ruler| ruler.tick), Some(0), "the fonts did not exist yet");
    assert_eq!(editor.child::<Fonts>().map(|fonts| fonts.name), Some("late"));
}

//! One locked registry, shared by reference between four threads; every thread builds, uses and
//! drops its own scopes. The children hold an `Rc`, so no scope could leave its thread.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use di::{Builder, Event, EventMut, Registry, Scope};

struct Window {
    title: String,
    size: (u32, u32),
}

/// A child that is neither `Send` nor `Sync`.
struct Counter(Rc<Cell<u32>>);

enum Resized {}
impl EventMut for Resized {
    type Parent = Window;
    type Args<'a> = (u32, u32);
}

enum Render {}
impl Event for Render {
    type Parent = Window;
    type Args<'a> = &'a mut String;
}

static CREATED: AtomicUsize = AtomicUsize::new(0);

fn registry() -> Registry {
    let mut builder = Builder::new();
    builder
        .attach(|_, _: &mut Window| {
            CREATED.fetch_add(1, Ordering::Relaxed);
            Counter(Rc::new(Cell::new(0)))
        })
        .on_mut::<Resized>(|_, _, counter, _| counter.0.set(counter.0.get() + 1))
        .on::<Render>(|_, _, counter, out| out.push_str(&format!(" resizes={}", counter.0.get())));
    builder.build()
}

fn island(registry: &Registry, name: &str) -> String {
    let cx = registry.cx();
    let mut window: Scope<Window> = cx.create(Window { title: name.to_string(), size: (1, 1) });
    for round in 0..1000 {
        window.size = (round, round);
        window.emit_mut::<Resized>(cx, &mut (round, round));
    }
    let mut out = window.title.clone();
    window.emit::<Render>(cx, &mut &mut out);
    out
}

#[test]
fn four_islands_share_one_registry() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Registry>();
    assert_send_sync::<di::Cx<'static>>();

    let registry = registry();
    let registry = &registry;
    let rendered: Vec<String> = std::thread::scope(|threads| {
        let handles: Vec<_> = (0..4).map(|n| threads.spawn(move || island(&registry, &format!("island-{n}")))).collect();
        handles.into_iter().map(|handle| handle.join().expect("the island finished")).collect()
    });
    assert_eq!(rendered, ["island-0 resizes=1000", "island-1 resizes=1000", "island-2 resizes=1000", "island-3 resizes=1000"]);
    assert_eq!(CREATED.load(Ordering::Relaxed), 4);
}

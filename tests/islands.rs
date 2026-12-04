//! Islands: one locked registry shared by several threads, each of which creates, uses and
//! drops scopes of its own.
//!
//! The registry is `Send + Sync` because what it stores is registered with those bounds. What
//! the mods build is not bounded: a child of this file's window holds an `Rc`, and stays on the
//! thread that created the window. What the registered closures share between threads, they
//! share through an `Arc`.
//!
//! That a scope cannot leave its thread, and that a registered closure cannot capture an `Rc`,
//! are uses the compiler rejects: see `must_not_compile.rs`.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};

use di::{Builder, Cx, Event, EventMut, Plugin, Registry, Scope};

struct Window {
    title: String,
    size: (u32, u32),
}

impl Window {
    fn new(title: impl Into<String>) -> Window {
        Window {
            title: title.into(),
            size: (800, 600),
        }
    }
}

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

/// A child that is neither `Send` nor `Sync`: it shares its count through an `Rc`.
struct Counter {
    resizes: Rc<Cell<u32>>,
}

/// A child that is a plain struct.
struct Logger {
    resizes: u32,
}

/// What the registered closures of this file share between all threads: how many windows were
/// opened and how many closed.
#[derive(Default)]
struct Census {
    opened: AtomicUsize,
    closed: AtomicUsize,
}

impl Census {
    fn counts(&self) -> (usize, usize) {
        (
            self.opened.load(Ordering::Relaxed),
            self.closed.load(Ordering::Relaxed),
        )
    }
}

/// A child that tells the census when its window dies.
struct Resident(Arc<Census>);

impl Drop for Resident {
    fn drop(&mut self) {
        self.0.closed.fetch_add(1, Ordering::Relaxed);
    }
}

/// A patch and three mods with children. The closures capture nothing, or the census in an
/// `Arc`: they are `Send + Sync`. Two of the children they build are not.
struct IslandPlugin {
    census: Arc<Census>,
}

impl Plugin for IslandPlugin {
    fn register(self, builder: &mut Builder) {
        let IslandPlugin { census } = self;
        builder.attach(|_, window: &mut Window| window.title.push('*'));
        builder
            .attach(|_, _: &mut Window| Counter {
                resizes: Rc::new(Cell::new(0)),
            })
            .on_mut::<Resized>(|_, _, counter, _| counter.resizes.set(counter.resizes.get() + 1))
            .on::<Render>(|_, _, counter, out| {
                out.push_str(&format!(" rc={}", counter.resizes.get()))
            });
        builder
            .attach(|_, _: &mut Window| Logger { resizes: 0 })
            .on_mut::<Resized>(|_, _, logger, _| logger.resizes += 1)
            .on::<Render>(|_, _, logger, out| {
                out.push_str(&format!(" resizes={}", logger.resizes))
            });
        builder.attach(move |_, _: &mut Window| {
            census.opened.fetch_add(1, Ordering::Relaxed);
            Resident(Arc::clone(&census))
        });
    }
}

fn registry(census: &Arc<Census>) -> Registry {
    let mut builder = Builder::new();
    builder.add(IslandPlugin {
        census: Arc::clone(census),
    });
    builder.build()
}

/// What one island does: a window of its own, resized `rounds` times, rendered and dropped.
fn island(cx: Cx<'_>, name: &str, rounds: u32) -> String {
    let mut window = cx.create(Window::new(name));
    for round in 0..rounds {
        window.size = (round, round);
        cx.emit_mut::<Resized>(&mut window, &mut (round, round));
    }
    // A second handle to the count of this window's counter, kept on this thread.
    let count = Scope::child::<Counter>(&window)
        .map(|counter| Rc::clone(&counter.resizes))
        .expect("the counter rides along");
    let mut out = window.title.clone();
    cx.emit::<Render>(&window, &mut &mut out);
    drop(window);
    // The window's counter died with it, here, where it was made.
    assert_eq!((Rc::strong_count(&count), count.get()), (1, rounds));
    out
}

#[test]
fn the_registry_and_its_contexts_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    // Checked when this file compiles.
    assert_send_sync::<Registry>();
    assert_send_sync::<Cx<'_>>();
    // What sharing costs in bytes: nothing. A context is a reference and a depth, a scope is
    // its parent and one link, which is two pointers.
    assert_eq!(size_of::<Cx<'_>>(), 2 * size_of::<usize>());
    assert_eq!(size_of::<Scope<usize>>(), 3 * size_of::<usize>());
}

#[test]
fn threads_share_one_registry_by_reference() {
    let census = Arc::new(Census::default());
    let registry = registry(&census);
    let registry = &registry;
    let rendered: Vec<String> = thread::scope(|threads| {
        let islands: Vec<_> = (0..8)
            .map(|n| threads.spawn(move || island(registry.cx(), &format!("island-{n}"), 1000)))
            .collect();
        islands
            .into_iter()
            .map(|island| island.join().expect("the island finished"))
            .collect()
    });
    for (n, line) in rendered.iter().enumerate() {
        assert_eq!(*line, format!("island-{n}* rc=1000 resizes=1000"));
    }
    assert_eq!(census.counts(), (8, 8));
}

#[test]
fn threads_share_one_registry_through_an_arc() {
    let census = Arc::new(Census::default());
    let shared = Arc::new(registry(&census));
    let workers: Vec<JoinHandle<String>> = (0..4)
        .map(|n| {
            let registry = Arc::clone(&shared);
            thread::spawn(move || island(registry.cx(), &format!("arc-{n}"), 10))
        })
        .collect();
    // The threads outlive the handle of the thread that built the registry.
    drop(shared);
    for (n, worker) in workers.into_iter().enumerate() {
        assert_eq!(
            worker.join().expect("the island finished"),
            format!("arc-{n}* rc=10 resizes=10")
        );
    }
    assert_eq!(census.counts(), (4, 4));
}

#[test]
fn the_context_of_a_registry_in_a_static_goes_to_any_thread() {
    static CENSUS: OnceLock<Arc<Census>> = OnceLock::new();
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    let census = CENSUS.get_or_init(Arc::default);
    // A `Cx<'static>` is `Copy` and `Send`: every thread gets its own copy.
    let cx: Cx<'static> = REGISTRY.get_or_init(|| registry(census)).cx();
    let other = thread::spawn(move || island(cx, "static", 3));
    assert_eq!(island(cx, "main", 1), "main* rc=1 resizes=1");
    assert_eq!(
        other.join().expect("the island finished"),
        "static* rc=3 resizes=3"
    );
    assert_eq!(census.counts(), (2, 2));
}

#[test]
fn hooks_run_on_the_thread_that_emits_with_the_children_of_its_scope() {
    let census = Arc::new(Census::default());
    let registry = registry(&census);
    let registry = &registry;
    thread::scope(|threads| {
        let other = threads.spawn(move || {
            let cx = registry.cx();
            let mut window = cx.create(Window::new("other"));
            for _ in 0..7 {
                cx.emit_mut::<Resized>(&mut window, &mut (1, 1));
            }
            let logger = Scope::child::<Logger>(&window).map(|logger| logger.resizes);
            let counter = Scope::child::<Counter>(&window).map(|counter| counter.resizes.get());
            (logger, counter)
        });
        let cx = registry.cx();
        let mut window = cx.create(Window::new("main"));
        cx.emit_mut::<Resized>(&mut window, &mut (1, 1));
        // One registry, two windows alive at once on two threads: nothing is shared but the
        // code of the mods.
        assert_eq!(
            other.join().expect("the island finished"),
            (Some(7), Some(7))
        );
        let logger = Scope::child::<Logger>(&window).map(|logger| logger.resizes);
        assert_eq!(logger, Some(1));
    });
    assert_eq!(census.counts(), (2, 2));
}

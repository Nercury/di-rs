//! Thread modes as a type parameter with a default, on `di-modes` (a patched copy of the build
//! under test). What a single-threaded user keeps, what a threaded app gets, and where the
//! parameter shows up.

use std::cell::Cell;
use std::rc::Rc;
use std::thread;

use di::{Builder, Cx, Erased, Event, EventMut, Islands, Local, Mode, Registry, Scope, Sendable};
use editor_core::{Log, Window, WindowOps, open_window};

fn assert_send_sync<T: Send + Sync>() {}

/// Compiles only if `$type` does NOT implement `$trait`.
macro_rules! assert_not {
    ($type:ty: $trait:ident) => {
        const _: fn() = || {
            trait Ambiguous<A> {
                fn check() {}
            }
            impl<T: ?Sized> Ambiguous<()> for T {}
            impl<T: ?Sized + $trait> Ambiguous<u8> for T {}
            let _ = <$type as Ambiguous<_>>::check;
        };
    };
}

// The default mode is step 1: nothing crosses a thread.
assert_not!(Registry: Sync);
assert_not!(Registry: Send);
assert_not!(Cx<'static>: Send);
assert_not!(Scope<Window>: Send);
// Islands: the registry crosses, scopes do not, and a scope is the same type as in step 1.
assert_not!(Scope<IslandWindow>: Send);
// Sendable: a scope whose parent is `Send` crosses; one whose parent is not does not.
assert_not!(Scope<Rc<u8>, dyn std::any::Any + Send>: Send);

/// M1. The scenario's five crates, UNCHANGED, against the copy with the mode parameter: every
/// `di::Builder`, `di::Cx<'_>` and `di::Scope<Window>` in them means the default mode.
#[test]
fn m1_the_unchanged_scenario_runs_in_the_default_mode() {
    let log = Log::new();
    let mut builder = Builder::new();
    mod_theme::register(&mut builder);
    mod_logger::register(&mut builder, Some(log.clone()));
    mod_statusbar::register(&mut builder, Some(log.clone()));
    mod_clock::register(&mut builder, Some(log.clone()));
    let registry: Registry = builder.build();
    let cx: Cx<'_> = registry.cx();

    let mut window: Scope<Window> = open_window(cx, "main");
    assert_eq!(window.render(cx), "main 800x600 dark resizes=0 status[clock]");
    window.resize(cx, 1024, 768);
    window.resize(cx, 640, 480);
    assert_eq!(window.render(cx), "main 640x480 dark resizes=2 status[clock]");
    drop(window);
    assert_eq!(log.take(), ["clock dropped", "statusbar dropped", "logger: closed after 2 resizes"]);

    // What the parameter costs a single-threaded user in bytes: nothing.
    assert_eq!(size_of::<Cx<'_>>(), 16);
    assert_eq!(size_of::<Scope<()>>(), 16);
    assert_eq!(size_of::<Scope<u64>>(), 24);
    assert_eq!(size_of::<Scope<Window>>(), size_of::<Window>() + 16);
    assert_eq!(size_of::<Registry>(), size_of::<Registry<Islands>>());
    println!(
        "M1 modes: Registry {} B, Cx {} B, Scope<Window> {} B in every mode",
        size_of::<Registry>(),
        size_of::<Cx<'_>>(),
        size_of::<Scope<Window>>()
    );
}

// ---- a small editor whose crates are written for every mode -------------------------------------

struct IslandWindow {
    title: String,
    size: (u32, u32),
}

enum Resized {}
impl EventMut for Resized {
    type Parent = IslandWindow;
    type Args<'a> = (u32, u32);
}

enum Render {}
impl Event for Render {
    type Parent = IslandWindow;
    type Args<'a> = &'a mut String;
}

/// What a base crate writes when it wants to serve every mode: the behaviour is generic over how
/// the scope keeps its children, and each method over the mode of the `Cx` it is given.
trait WindowBehaviour<K: ?Sized> {
    fn resize<M: Mode<Child = K>>(&mut self, cx: Cx<'_, M>, width: u32, height: u32);
    fn render<M: Mode<Child = K>>(&self, cx: Cx<'_, M>) -> String;
}

impl<K: ?Sized + Erased> WindowBehaviour<K> for Scope<IslandWindow, K> {
    fn resize<M: Mode<Child = K>>(&mut self, cx: Cx<'_, M>, width: u32, height: u32) {
        self.size = (width, height);
        self.emit_mut::<Resized>(cx, &mut (width, height));
    }

    fn render<M: Mode<Child = K>>(&self, cx: Cx<'_, M>) -> String {
        let mut out = format!("{} {}x{}", self.title, self.size.0, self.size.1);
        self.emit::<Render>(cx, &mut &mut out);
        out
    }
}

fn open<M: Mode>(cx: Cx<'_, M>, title: &str) -> Scope<IslandWindow, M::Child> {
    cx.create(IslandWindow { title: title.to_string(), size: (800, 600) })
}

/// A child that is neither `Send` nor `Sync`.
struct Counter(Rc<Cell<u32>>);

/// A plain-struct child.
struct Logger {
    resizes: u32,
}

/// A mod written for one mode names it. (A mod generic over the mode cannot call `attach`:
/// fixture `modes_generic_mod`.)
fn register_counter(builder: &mut Builder<Islands>) {
    builder
        .attach(|_, _: &mut IslandWindow| Counter(Rc::new(Cell::new(0))))
        .on_mut::<Resized>(|_, _, counter, _| counter.0.set(counter.0.get() + 1))
        .on::<Render>(|_, _, counter, out| out.push_str(&format!(" rc={}", counter.0.get())));
}

/// The same logger registration three times, once per mode: only the signature differs.
macro_rules! register_logger {
    ($name:ident, $mode:ty) => {
        fn $name(builder: &mut Builder<$mode>) {
            builder
                .attach(|_, _: &mut IslandWindow| Logger { resizes: 0 })
                .on_mut::<Resized>(|_, _, logger, _| logger.resizes += 1)
                .on::<Render>(|_, _, logger, out| out.push_str(&format!(" resizes={}", logger.resizes)));
        }
    };
}
register_logger!(register_logger_local, Local);
register_logger!(register_logger_islands, Islands);
register_logger!(register_logger_sendable, Sendable);

/// M2. Islands: one registry shared by threads, a `!Send` child, and scopes of the same type as
/// in the default mode.
#[test]
fn m2_islands_mode_shares_the_registry_and_keeps_scopes_local() {
    assert_send_sync::<Registry<Islands>>();
    assert_send_sync::<Cx<'static, Islands>>();

    let mut builder = Builder::<Islands>::in_mode();
    register_counter(&mut builder);
    register_logger_islands(&mut builder);
    let registry = builder.build();
    let registry = &registry;
    let rendered: Vec<String> = thread::scope(|threads| {
        let islands: Vec<_> = (0..4)
            .map(|n| {
                threads.spawn(move || {
                    let cx = registry.cx();
                    // The same type as a scope of the default mode: `Scope<IslandWindow>`.
                    let mut window: Scope<IslandWindow> = open(cx, &format!("island-{n}"));
                    for _ in 0..=n {
                        window.resize(cx, 1, 1);
                    }
                    window.render(cx)
                })
            })
            .collect();
        islands.into_iter().map(|island| island.join().unwrap()).collect()
    });
    assert_eq!(rendered[3], "island-3 1x1 rc=4 resizes=4");

    // The default mode with the same logger, through the same generic base crate code.
    let mut builder = Builder::new();
    register_logger_local(&mut builder);
    let registry = builder.build();
    let cx = registry.cx();
    let mut window: Scope<IslandWindow> = open(cx, "local");
    window.resize(cx, 2, 2);
    assert_eq!(window.render(cx), "local 2x2 resizes=1");
}

/// M3. Sendable: a whole scope moves to another thread and back.
#[test]
fn m3_sendable_mode_moves_a_whole_scope() {
    assert_send_sync::<Registry<Sendable>>();
    fn assert_send<T: Send>(value: T) -> T {
        value
    }

    let mut builder = Builder::<Sendable>::in_mode();
    register_logger_sendable(&mut builder);
    let registry = builder.build();
    let registry = &registry;
    let cx = registry.cx();
    let mut window: Scope<IslandWindow, dyn std::any::Any + Send> = assert_send(open(cx, "moving"));
    window.resize(cx, 1, 1);
    let window = thread::scope(|threads| {
        threads
            .spawn(move || {
                window.resize(registry.cx(), 2, 2);
                window
            })
            .join()
            .unwrap()
    });
    assert_eq!(window.render(cx), "moving 2x2 resizes=2");
    assert_eq!(size_of::<Scope<IslandWindow, dyn std::any::Any + Send>>(), size_of::<Scope<IslandWindow>>());
}

/// M4. Emitting with the `Cx` of a registry of another mode: the child kinds have to agree, and
/// then it is the foreign-registry case step 1 documents (no hooks found here, a panic or other
/// hooks in general). `Local` and `Islands` scopes are one type, so the compiler cannot tell.
#[test]
fn m4_a_scope_does_not_remember_its_mode() {
    let mut local = Builder::new();
    register_logger_local(&mut local);
    let local = local.build();
    let islands = Builder::<Islands>::in_mode().build();

    let mut window = open(local.cx(), "local");
    window.resize(islands.cx(), 5, 5); // compiles: both keep children as `dyn Any`
    assert_eq!(window.render(local.cx()), "local 5x5 resizes=0", "the islands registry has no hooks: none ran");
}

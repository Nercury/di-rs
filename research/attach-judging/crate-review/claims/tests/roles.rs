//! The sections "Phases" and "What each role has to know" of the crate docs: the statements
//! that can be run. (Those that are about what does not compile are in wrong_turns.)

mod support;

use std::cell::Cell;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use di::{Builder, Cx, Event, EventMut, Registry, Scope};
use support::{line_of, panic_of};

struct Window {
    title: String,
    size: (u32, u32),
    popup: bool,
}

impl Window {
    fn new(title: &str) -> Window {
        Window {
            title: title.to_string(),
            size: (800, 600),
            popup: false,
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
    type Args<'a> = RenderArgs<'a>;
}

struct RenderArgs<'a> {
    out: &'a mut String,
    /// Owned results, collected from the hooks.
    notes: Vec<String>,
}

// ---------------------------------------------------------------------------------------------
// Phases: "A Registry is a plain value: the app keeps it in a local, in an Rc or an Arc, in a
// static, or leaks it for a &'static Registry ... Neither a Scope nor anything else here holds
// a pointer to it." "Registry and Cx [are] Send + Sync." "A Scope is neither Send nor Sync."

#[test]
fn phases_the_registry_is_a_plain_value_and_shared_by_threads() {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<Registry>();
    send_sync::<Cx<'static>>();
    send_sync::<Builder>();
    // A scope is `'static` when its parent is: it borrows nothing, the registry least of all.
    fn is_static<T: 'static>(_: &T) {}

    let local = Builder::new().build();
    let scope = local.cx().create(1u8);
    is_static(&scope);
    drop(local);
    assert_eq!(*scope, 1);

    let counted = Rc::new(Builder::new().build());
    assert_eq!(*counted.cx().create(2u8), 2);
    let shared = Arc::new(Builder::new().build());
    let moved = Arc::clone(&shared);
    let answer = std::thread::spawn(move || *moved.cx().create(3u8))
        .join()
        .unwrap();
    assert_eq!(answer, 3);
    let leaked: &'static Registry = Box::leak(Box::new(Builder::new().build()));
    let cx: Cx<'static> = leaked.cx();
    assert_eq!(
        std::thread::spawn(move || *cx.create(4u8)).join().unwrap(),
        4
    );
    // `Cx` is `Copy`.
    let (one, two) = (cx, cx);
    assert_eq!((one.depth(), two.depth()), (0, 0));
}

// ---------------------------------------------------------------------------------------------
// Base crate: "Arguments are lent to every hook as &mut: they can lend a buffer and collect
// owned results." "a hook can still pass the arguments it was lent on to another scope of the
// same parent type." Mod crate: "An event does not reach a nested scope by itself; the mod that
// attached that scope forwards it by emitting on it."

struct Tooltip;

#[test]
fn arguments_lend_a_buffer_collect_results_and_can_be_passed_on() {
    let mut builder = Builder::new();
    // A mod that gives every window that is not a popup a popup window of its own.
    builder
        .attach(|cx, window: &mut Window| {
            (!window.popup).then(|| {
                let mut popup = Window::new("popup");
                popup.popup = true;
                cx.create(popup)
            })
        })
        .on::<Render>(|cx, _, popup, args| {
            if let Some(popup) = popup {
                args.out.push_str(" [");
                // The arguments this hook was lent, passed on to another scope.
                cx.emit::<Render>(popup, args);
                args.out.push(']');
            }
        });
    builder
        .attach(|_, _: &mut Window| Tooltip)
        .on::<Render>(|_, window, _, args| {
            args.out.push_str(&window.title);
            args.notes.push(format!("tooltip of {}", window.title));
        });
    let registry = builder.build();
    let cx = registry.cx();
    let window = cx.create(Window::new("main"));

    let mut out = String::new();
    let mut args = RenderArgs {
        out: &mut out,
        notes: Vec::new(),
    };
    cx.emit::<Render>(&window, &mut args);
    let notes = args.notes;
    assert_eq!(out, " [popup]main");
    assert_eq!(notes, ["tooltip of popup", "tooltip of main"]);
}

// ---------------------------------------------------------------------------------------------
// Base crate: "Scope<P> is a type of this crate, so the orphan rule keeps the base crate from
// implementing Display ... for it. An adapter that holds &Scope<P> and a Cx can implement them."
// Main crate: "an adapter that carries a scope and a context into a signature that has no room
// for one".

struct Shown<'a>(&'a Scope<Window>, Cx<'a>);

impl fmt::Display for Shown<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Shown(window, cx) = *self;
        let mut out = format!("{} {}x{}", window.title, window.size.0, window.size.1);
        cx.emit::<Render>(
            window,
            &mut RenderArgs {
                out: &mut out,
                notes: Vec::new(),
            },
        );
        f.write_str(&out)
    }
}

// ---------------------------------------------------------------------------------------------
// Main crate: "Where no local reference reaches: one struct that owns the registry and the
// scopes and takes the context from its own field".

struct App {
    registry: Registry,
    windows: Vec<Scope<Window>>,
}

impl App {
    fn open(&mut self, title: &str) {
        let cx = self.registry.cx();
        self.windows.push(cx.create(Window::new(title)));
    }

    fn resize_all(&mut self, width: u32, height: u32) {
        // The context borrows one field while the scopes of the other are changed.
        let cx = self.registry.cx();
        for window in &mut self.windows {
            window.size = (width, height);
            cx.emit_mut::<Resized>(window, &mut (width, height));
        }
    }

    fn show(&self) -> Vec<String> {
        let cx = self.registry.cx();
        self.windows
            .iter()
            .map(|window| Shown(window, cx).to_string())
            .collect()
    }
}

struct Counter {
    resizes: u32,
    renders: Cell<u32>,
}

#[test]
fn one_struct_owns_the_registry_and_the_scopes_and_an_adapter_implements_display() {
    let mut builder = Builder::new();
    builder
        .attach(|_, _: &mut Window| Counter {
            resizes: 0,
            renders: Cell::new(0),
        })
        // Exclusive event: a plain field. Shared event: a `Cell`.
        .on_mut::<Resized>(|_, _, counter, _| counter.resizes += 1)
        .on::<Render>(|_, _, counter, args| {
            counter.renders.set(counter.renders.get() + 1);
            args.out.push_str(&format!(
                " resizes={} renders={}",
                counter.resizes,
                counter.renders.get()
            ));
        });
    let mut app = App {
        registry: builder.build(),
        windows: Vec::new(),
    };
    app.open("a");
    app.open("b");
    app.resize_all(640, 480);
    assert_eq!(
        app.show(),
        [
            "a 640x480 resizes=1 renders=1",
            "b 640x480 resizes=1 renders=1"
        ]
    );
    // The app can be moved: nothing in it points into it.
    let moved = app;
    assert_eq!(moved.show()[0], "a 640x480 resizes=1 renders=2");
}

// ---------------------------------------------------------------------------------------------
// Mod crate: "With track_caller, what di reports about a registration names the place in the
// main crate that ran the function." Main crate: "A missing one is silent, a child registered
// twice panics, a patch registered twice runs twice."

mod mod_crate {
    pub struct Marker;

    #[track_caller]
    pub fn register(builder: &mut di::Builder) {
        builder.attach(|_, window: &mut super::Window| window.size.0 += 1);
        builder.attach(|_, _: &mut super::Window| Marker);
    }

    /// The same without the attribute.
    pub fn register_untracked(builder: &mut di::Builder) {
        builder.attach(|_, _: &mut super::Window| 0u8);
    }

    pub fn line_of_untracked_attach() -> u32 {
        line!() - 4
    }
}

#[test]
fn track_caller_names_the_place_in_the_main_crate() {
    let mut builder = Builder::new();
    #[rustfmt::skip]
    let first = { mod_crate::register(&mut builder); line!() };
    #[rustfmt::skip]
    let (twice, second) = (panic_of(|| mod_crate::register(&mut builder)).expect("a panic"), line!());
    let (message, raised_at) = twice;
    assert_eq!(line_of(&raised_at), second);
    assert!(message.contains(&format!("roles.rs:{first}:")), "{message}");
    assert!(
        message.contains(&format!("roles.rs:{second}:")),
        "{message}"
    );
    assert!(message.ends_with("run it once"), "{message}");

    // Without the attribute both places are the one line inside the mod crate.
    mod_crate::register_untracked(&mut builder);
    let (message, raised_at) =
        panic_of(|| mod_crate::register_untracked(&mut builder)).expect("a panic");
    assert_eq!(line_of(&raised_at), mod_crate::line_of_untracked_attach());
    assert!(message.contains("by this same call"), "{message}");

    // The child was rejected the second time; the patch in front of it was registered twice.
    let registry = builder.build();
    let window = registry.cx().create(Window::new("w"));
    assert_eq!(window.size.0, 802);
    assert_eq!(Scope::child_count(&window), 2);
}

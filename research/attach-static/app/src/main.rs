//! The main crate of the editor scenario on the static `di` (research build `attach-static`).
//!
//! Run from `research/attach-static`: `cargo +stable run -p app`. It exits with status 0 only if
//! every check passes.
//!
//! `main` runs each crate's registration, in the order theme, logger, status bar, clock (after
//! `core`, which declares `Window` as a parent type): a registration is a value a crate returns,
//! and the app folds it into the registry with `with`. It then opens the window "main", renders,
//! resizes twice, renders again, drops the window, and prints one line per check:
//!
//! - `c1` decoupling: reads the manifests; `cargo +stable tree -p app -e normal` shows the same.
//! - `c2` patch, `c3` live state, `c4` nested, `c5` dying: the scenario's observable behaviour.
//! - `c6` unused costs nothing, `c7` panic safety, `c8` re-entrancy, `c9` access, `c11` order:
//!   each builds its own small registry.
//! - `c10` no unsafe: reads the crate roots.
//! - `x1` conditional mod: a mod registered as `Option<M>`, the static design's answer to a
//!   registration that depends on run-time data.
//! - `x2` generic spread: what app code looks like once the registry or a window leaves `main`.
//!
//! Allocations are counted with the allocator of the `measure` crate, the only crate with
//! `unsafe`. What must not compile (an undeclared parent, a constructor cycle, ...) is checked by
//! `cargo +stable run -p diagnostics`, which the check lines refer to as fixtures.

#![forbid(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::panic::{self, AssertUnwindSafe};
use std::rc::Rc;

use core::{OpenWindow, Sink, Theme, Window, WindowMod};
use di::{Create, Mod, Registry, Scope};
use measure::count;
use mod_clock::Clock;
use mod_logger::ResizeLog;
use mod_statusbar::Attached;

/// Prints the check lines and remembers whether any failed.
#[derive(Default)]
struct Report {
    failures: usize,
}

impl Report {
    /// `outcome` is the evidence of a passed check or the reason of a failed one.
    fn check(&mut self, id: &str, name: &str, outcome: Result<String, String>) {
        match outcome {
            Ok(evidence) => {
                println!("PASS {id} {name}");
                for line in evidence.lines() {
                    println!("     {line}");
                }
            }
            Err(why) => {
                self.failures += 1;
                println!("FAIL {id} {name}: {why}");
            }
        }
    }
}

/// `Err` with the message unless the condition holds.
fn ensure(condition: bool, message: impl FnOnce() -> String) -> Result<(), String> {
    if condition { Ok(()) } else { Err(message()) }
}

fn lines(sink: &Sink) -> Vec<String> {
    sink.borrow().clone()
}

/// Test value that writes its label into the sink when dropped.
struct Note {
    sink: Sink,
    label: &'static str,
}

impl Note {
    fn new(sink: &Sink, label: &'static str) -> Note {
        Note { sink: sink.clone(), label }
    }
}

impl Drop for Note {
    fn drop(&mut self) {
        self.sink.borrow_mut().push(self.label.to_string());
    }
}

fn main() {
    let mut report = Report::default();
    let sink = Sink::default();

    // The registration of every crate, run by the app in this order.
    let registry = Registry::new()
        .with(core::register())
        .with(mod_theme::register())
        .with(mod_logger::register(Some(sink.clone())))
        .with(mod_statusbar::register(Some(sink.clone())))
        .with(mod_clock::register(Some(sink.clone())));

    let mut window = core::open(&registry, Window::new("main").record_drop(&sink));
    let first = window.render();
    println!("render 1: {first}");
    window.resize(1024, 768);
    window.resize(640, 480);
    let second = window.render();
    println!("render 2: {second}");
    println!("window:   {}", std::any::type_name_of_val(&window));
    println!("registry: {}", std::any::type_name_of_val(&registry));

    let nested = {
        let bar: &Attached<_> = window.child();
        let clock: &Clock = bar.0.child();
        (bar.0.segments.clone(), clock.ticks)
    };
    drop(window);
    let after_drop = lines(&sink);
    println!("sink:     {after_drop:?}");

    report.check("c1", "decoupling", decoupling());
    report.check("c2", "patch", patch());
    report.check("c3", "live state", live_state(&first, &second));
    report.check("c4", "nested", nested_mods(&first, nested));
    report.check("c5", "dying", dying(&after_drop));
    report.check("c6", "unused costs nothing", unused_costs_nothing());
    report.check("c7", "panic safety", panic_safety());
    report.check("c8", "re-entrancy", reentrancy());
    report.check("c9", "access", access());
    report.check("c10", "no unsafe", no_unsafe());
    report.check("c11", "order", order());
    report.check("x1", "conditional mod", conditional_mod());
    report.check("x2", "generic spread", generic_spread());

    if report.failures > 0 {
        println!("{} check(s) failed", report.failures);
        std::process::exit(1);
    }
}

/// The `[dependencies]` keys of a manifest.
fn dependencies(manifest: &str) -> Vec<&str> {
    manifest
        .lines()
        .skip_while(|line| line.trim() != "[dependencies]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split('=').next())
        .map(str::trim)
        .filter(|name| !name.is_empty() && !name.starts_with('#'))
        .collect()
}

fn decoupling() -> Result<String, String> {
    let manifests = [
        ("di", include_str!("../../di/Cargo.toml")),
        ("core", include_str!("../../core/Cargo.toml")),
        ("mod-theme", include_str!("../../mod-theme/Cargo.toml")),
        ("mod-logger", include_str!("../../mod-logger/Cargo.toml")),
        ("mod-statusbar", include_str!("../../mod-statusbar/Cargo.toml")),
        ("mod-clock", include_str!("../../mod-clock/Cargo.toml")),
        ("app", include_str!("../Cargo.toml")),
    ];
    let expected: [(&str, &[&str]); 7] = [
        ("di", &[]),
        ("core", &["di"]),
        ("mod-theme", &["di", "core"]),
        ("mod-logger", &["di", "core"]),
        ("mod-statusbar", &["di", "core"]),
        ("mod-clock", &["di", "mod-statusbar"]),
        ("app", &["di", "core", "mod-theme", "mod-logger", "mod-statusbar", "mod-clock", "measure"]),
    ];
    let mut evidence = String::new();
    for ((name, manifest), (_, expected)) in manifests.iter().zip(expected) {
        let found = dependencies(manifest);
        ensure(found == expected, || format!("{name} depends on {found:?}, expected {expected:?}"))?;
        evidence += &format!("{name} -> {found:?}\n");
    }
    evidence += "registration: main() folds core::register(), mod_theme::register(), mod_logger::register(..), \
                 mod_statusbar::register(..), mod_clock::register(..) into the registry, in this order";
    Ok(evidence)
}

fn patch() -> Result<String, String> {
    let bare = Registry::new().with(core::register());
    let themed = Registry::new().with(core::register()).with(mod_theme::register());

    let light = core::open_window(&bare, "w").render();
    let prebuilt = Window::new("w");
    let (window, created) = count(|| core::open(&themed, prebuilt));
    let dark = window.render();
    let children_bytes = size_of_val(window.parts().1);
    let handle_bytes = size_of_val(&window);
    let ((), dropped) = count(|| drop(window));

    ensure(light.contains("light") && dark.contains("dark"), || format!("renders: {light:?}, {dark:?}"))?;
    ensure(children_bytes == 0 && handle_bytes == size_of::<Window>(), || {
        format!("children take {children_bytes} bytes")
    })?;
    ensure(created.allocs == 0 && dropped.allocs == 0, || format!("allocations: {created:?}, {dropped:?}"))?;
    ensure(size_of_val(&themed) == 0, || "the registry with the theme is not zero-sized".to_string())?;
    Ok(format!(
        "without the theme: {light:?}; with it: {dark:?}\n\
         create + drop with the theme: 0 allocations; its child is `()`: children take 0 bytes, the handle is \
         {handle_bytes} bytes like Window; the registry holding the theme is 0 bytes"
    ))
}

fn live_state(first: &str, second: &str) -> Result<String, String> {
    ensure(first.contains("resizes=0"), || format!("first render: {first:?}"))?;
    ensure(second.contains("resizes=2"), || format!("second render: {second:?}"))?;
    ensure(["main", "800x600", "dark", "status[clock]"].iter().all(|part| first.contains(part)), || {
        format!("first render: {first:?}")
    })?;
    ensure(["640x480", "dark", "status[clock]"].iter().all(|part| second.contains(part)), || {
        format!("second render: {second:?}")
    })?;
    Ok(format!("render 1: {first:?}\nrender 2: {second:?}"))
}

fn nested_mods(first: &str, (segments, ticks): (Vec<String>, u32)) -> Result<String, String> {
    ensure(first.contains("status[clock]"), || format!("first render: {first:?}"))?;
    ensure(segments == ["clock"] && ticks == 0, || format!("segments {segments:?}, clock ticks {ticks}"))?;

    // Without the clock's registration the same status bar mod creates a status bar with no mods.
    let no_clock = Registry::new().with(core::register()).with(mod_statusbar::register(None));
    let window = core::open_window(&no_clock, "w");
    let rendered = window.render();
    ensure(rendered.contains("status[]"), || format!("render without the clock: {rendered:?}"))?;
    Ok(format!(
        "the window's child `Attached<_>` holds a Scope<StatusBar, _> with segments {segments:?} and a `Clock` child; \
         without mod_clock::register the render is {rendered:?}"
    ))
}

fn dying(after_drop: &[String]) -> Result<String, String> {
    let expected = ["clock", "statusbar", "logger: closed after 2 resizes", "window"];
    ensure(after_drop == expected, || format!("sink after the drop: {after_drop:?}"))?;
    Ok(format!("sink after the drop: {after_drop:?}"))
}

fn unused_costs_nothing() -> Result<String, String> {
    struct Tab(#[allow(dead_code)] u64);

    // `Tab` and `Window` are declared and have no mods; another parent type has one.
    let registry = Registry::new()
        .with(core::register())
        .with(di::parent::<Tab>())
        .with(di::parent::<mod_statusbar::StatusBar>())
        .with(mod_clock::register(None));

    let (tab, tab_counts) = count(|| registry.create(Tab(7)));
    let tab_bytes = size_of_val(&tab);
    let prebuilt = Window::new("w");
    let (window, window_counts) = count(|| core::open(&registry, prebuilt));
    let window_bytes = size_of_val(&window);
    let ((), drop_counts) = count(|| {
        drop(tab);
        drop(window);
    });

    ensure(tab_counts.allocs == 0 && window_counts.allocs == 0 && drop_counts.allocs == 0, || {
        format!("allocations: {tab_counts:?}, {window_counts:?}, {drop_counts:?}")
    })?;
    ensure(tab_bytes == size_of::<Tab>() && window_bytes == size_of::<Window>(), || {
        format!("handles take {tab_bytes} and {window_bytes} bytes")
    })?;
    Ok(format!(
        "0 allocations; Scope<Tab, ()> is {tab_bytes} bytes like Tab, Scope<Window, ()> is {window_bytes} bytes like Window\n\
         what it still costs: nothing at run time (the slot is found by the compiler, there is no lookup); \
         the parent type has to be declared with di::parent(), else `create` does not compile (fixture missing_parent)"
    ))
}

fn panic_safety() -> Result<String, String> {
    struct Job {
        _note: Note,
    }

    // Room for every line, so that the sink's buffer does not grow inside the counted region.
    let sink: Sink = Rc::new(RefCell::new(Vec::with_capacity(16)));
    let armed = Rc::new(Cell::new(true));
    let registry = Registry::new()
        .with(di::parent::<Job>())
        .with(di::attach::<Job, _>(di::mod_fn({
            let sink = sink.clone();
            move |_: &mut Job| Note::new(&sink, "a")
        })))
        .with(di::attach::<Job, _>(di::mod_fn({
            let sink = sink.clone();
            move |_: &mut Job| Note::new(&sink, "b")
        })))
        .with(di::attach::<Job, _>(di::mod_fn({
            let (sink, armed) = (sink.clone(), armed.clone());
            move |_: &mut Job| {
                if armed.get() {
                    panic!("the third mod panics");
                }
                Note::new(&sink, "c")
            }
        })));

    let hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let (panicked, counts) = count(|| {
        // The panic payload is dropped inside the counted region.
        panic::catch_unwind(AssertUnwindSafe(|| registry.create(Job { _note: Note::new(&sink, "job") }))).is_err()
    });
    panic::set_hook(hook);

    ensure(panicked, || "the create did not panic".to_string())?;
    let after_panic = lines(&sink);
    ensure(after_panic == ["b", "a", "job"], || format!("drops after the panic: {after_panic:?}"))?;
    // The only allocations that outlive the failed create are the three lines in the sink.
    let live = counts.allocs - counts.frees;
    ensure(live == after_panic.len(), || format!("{live} allocations outlive the failed create: {counts:?}"))?;

    sink.borrow_mut().clear();
    armed.set(false);
    let job = registry.create(Job { _note: Note::new(&sink, "job") });
    ensure(sink.borrow().is_empty(), || "something was dropped while the job is alive".to_string())?;
    drop(job);
    let after_reuse = lines(&sink);
    ensure(after_reuse == ["c", "b", "a", "job"], || format!("drops after the second create: {after_reuse:?}"))?;
    Ok(format!(
        "mods a, b built, mod c panicked: drops {after_panic:?} (2 children + the parent built, 3 values dropped); \
         of the {} allocations of the failed create, the {live} that are still live are the lines in the sink\n\
         the same registry then created and dropped a job: {after_reuse:?}",
        counts.allocs
    ))
}

fn reentrancy() -> Result<String, String> {
    struct Session;

    /// Mod of `Session` that opens a window through the registry while the session is built.
    struct OpenInner;

    impl<C, I, K> Mod<Session, C, I> for OpenInner
    where
        C: Create<Window, I, Children = K>,
        K: WindowMod,
    {
        type Child = Scope<Window, K>;

        fn attach(&self, _session: &mut Session, cx: &C) -> Self::Child {
            core::open_window(cx, "inner")
        }
    }

    let registry = Registry::new()
        .with(core::register())
        .with(mod_theme::register())
        .with(mod_logger::register(None))
        .with(mod_statusbar::register(None))
        .with(mod_clock::register(None))
        .with(di::parent::<Session>())
        .with(di::attach::<Session, _>(OpenInner));

    let session = registry.create(Session);
    let inner: &Scope<Window, _> = session.child();
    let rendered = inner.render();
    ensure(["inner", "dark", "status[clock]", "resizes=0"].iter().all(|part| rendered.contains(part)), || {
        format!("inner window: {rendered:?}")
    })?;
    Ok(format!(
        "a mod of Session opened a window through the registry while the session was built: {rendered:?}\n\
         a constructor cycle (a mod of X that creates an X) does not compile, even one that would end at run time: \
         E0275 (fixtures cycle, cycle_erased)"
    ))
}

fn access() -> Result<String, String> {
    let sink = Sink::default();
    let registry = Registry::new()
        .with(core::register())
        .with(mod_logger::register(Some(sink.clone())))
        .with(mod_statusbar::register(Some(sink.clone())))
        .with(mod_clock::register(Some(sink.clone())));
    let mut scope = core::open(&registry, Window::new("w").record_drop(&sink));

    // Read and mutate the window through the handle.
    ensure(scope.size == (800, 600) && scope.theme == Theme::Light, || "unexpected window state".to_string())?;
    scope.title.push_str("-renamed");

    // The behaviour also works behind a trait object.
    let erased: &mut dyn OpenWindow = &mut scope;
    erased.resize(10, 20);

    // Reach a mod's value by type, also mutably.
    let resizes = scope.child::<ResizeLog, _>().resizes;
    ensure(resizes == 1, || format!("the logger saw {resizes} resizes"))?;
    scope.child_mut::<ResizeLog, _>().resizes = 40;
    let rendered = scope.render();
    ensure(rendered.contains("w-renamed 10x20") && rendered.contains("resizes=40"), || {
        format!("render: {rendered:?}")
    })?;

    // Take the window back out: the children are dropped, the window is not.
    let window: Window = scope.into_parent();
    let after_take = lines(&sink);
    ensure(after_take == ["clock", "statusbar", "logger: closed after 40 resizes"], || {
        format!("after into_parent: {after_take:?}")
    })?;
    ensure(window.title == "w-renamed", || "the window was not returned intact".to_string())?;
    drop(window);
    ensure(sink.borrow().last().is_some_and(|line| line == "window"), || {
        "the window was not dropped last".to_string()
    })?;
    Ok(format!(
        "read and wrote Window fields through Deref/DerefMut; resized through `&mut dyn OpenWindow`; \
         read and wrote the logger's ResizeLog with child::<ResizeLog, _>() / child_mut(): {rendered:?}\n\
         into_parent() dropped the children first {after_take:?} and returned the Window, which was dropped later"
    ))
}

fn no_unsafe() -> Result<String, String> {
    let sources = [
        ("di", include_str!("../../di/src/lib.rs")),
        ("core", include_str!("../../core/src/lib.rs")),
        ("mod-theme", include_str!("../../mod-theme/src/lib.rs")),
        ("mod-logger", include_str!("../../mod-logger/src/lib.rs")),
        ("mod-statusbar", include_str!("../../mod-statusbar/src/lib.rs")),
        ("mod-clock", include_str!("../../mod-clock/src/lib.rs")),
        ("app", include_str!("main.rs")),
    ];
    for (name, source) in sources {
        ensure(source.lines().any(|line| line == "#![forbid(unsafe_code)]"), || {
            format!("{name} does not forbid unsafe code")
        })?;
    }
    Ok("#![forbid(unsafe_code)] is in the crate root of di, core, mod-theme, mod-logger, mod-statusbar, mod-clock and app".to_string())
}

fn order() -> Result<String, String> {
    let light = || di::attach::<Window, _>(di::mod_fn(|window: &mut Window| window.theme = Theme::Light));

    let dark_then_light = Registry::new().with(core::register()).with(mod_theme::register()).with(light());
    let light_then_dark = Registry::new().with(core::register()).with(light()).with(mod_theme::register());
    let last_light = core::open_window(&dark_then_light, "w").theme;
    let last_dark = core::open_window(&light_then_dark, "w").theme;
    ensure(last_light == Theme::Light && last_dark == Theme::Dark, || {
        format!("themes: {last_light:?}, {last_dark:?}")
    })?;

    // The same mod registered twice is attached twice.
    let twice =
        Registry::new().with(core::register()).with(mod_logger::register(None)).with(mod_logger::register(None));
    let mut window = core::open_window(&twice, "w");
    window.resize(1, 1);
    let rendered = window.render();
    ensure(rendered.matches("resizes=1").count() == 2, || {
        format!("render with the logger registered twice: {rendered:?}")
    })?;
    Ok(format!(
        "dark then light -> {last_light:?}; light then dark -> {last_dark:?}: the later registration patches later\n\
         the same mod registered twice is attached twice, in order: {rendered:?}"
    ))
}

fn conditional_mod() -> Result<String, String> {
    let open = |dark: bool| {
        let registry =
            Registry::new().with(core::register()).with(di::attach::<Window, _>(dark.then_some(mod_theme::DarkTheme)));
        let window = core::open_window(&registry, "w");
        (window.theme, size_of_val(&window) - size_of::<Window>())
    };
    let (on, extra) = open(true);
    let (off, _) = open(false);
    ensure(on == Theme::Dark && off == Theme::Light, || format!("themes: {on:?}, {off:?}"))?;
    Ok(format!(
        "a mod registered as Option<DarkTheme> is decided at run time: Some -> {on:?}, None -> {off:?}; \
         its child is Option<()>, {extra} extra byte(s) in the handle"
    ))
}

/// App code outside `main` that creates windows: generic over the registry and its index
/// parameter, like `core::open_window` itself. The return type names the children as
/// `C::Children`.
fn open_pair<C, I>(cx: &C) -> (Scope<Window, C::Children>, Scope<Window, C::Children>)
where
    C: Create<Window, I>,
    C::Children: WindowMod,
{
    (core::open_window(cx, "left"), core::open_window(cx, "right"))
}

/// App state that holds an open window: generic over the window-with-mods type.
struct Editor<W> {
    focused: W,
}

impl<W: OpenWindow> Editor<W> {
    fn zoom(&mut self) -> String {
        self.focused.resize(1920, 1080);
        self.focused.render()
    }
}

/// App code that must not be generic takes the behaviour as a trait object.
fn describe(window: &dyn OpenWindow) -> usize {
    window.render().len()
}

fn generic_spread() -> Result<String, String> {
    let registry = Registry::new().with(core::register()).with(mod_theme::register()).with(mod_logger::register(None));
    let (left, right) = open_pair(&registry);
    let mut editor = Editor { focused: left };
    let zoomed = editor.zoom();
    ensure(zoomed == "left 1920x1080 dark resizes=1", || format!("zoomed: {zoomed:?}"))?;

    // Erasing the window type to store it without a type parameter costs one allocation.
    let (boxed, counts) = count(|| -> Box<dyn OpenWindow> { Box::new(right) });
    let length = describe(&*boxed);
    ensure(counts.allocs == 1 && length == "right 800x600 dark resizes=0".len(), || format!("{counts:?}, {length}"))?;
    Ok(format!(
        "fn open_pair<C, I>(cx: &C) where C: Create<Window, I>, C::Children: WindowMod; struct Editor<W: OpenWindow>: {zoomed:?}\n\
         without type parameters: &dyn OpenWindow by reference for free, Box<dyn OpenWindow> to store ({} allocation of {} bytes)",
        counts.allocs, counts.bytes
    ))
}

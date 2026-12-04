//! The main crate of the editor scenario of the `attach-components` build.
//!
//! It names every crate of the scenario; besides it only the `measure` harness does. It runs
//! each mod crate's `register` in the order theme, logger, statusbar, clock, opens the window
//! "main", renders, resizes twice, renders again and drops the window. Then it prints one line
//! per check, `PASS c<N> <name>` or `FAIL c<N> <name>: <why>`, and exits 0 only if all pass.
//! Indented lines are detail.
//!
//! Commands, from the workspace root:
//!
//! - `cargo +stable run -p app`: this program;
//! - `cargo +stable tree -p editor-core --edges normal` and the same with `-p mod-clock`,
//!   `-p app`: the dependency directions that check c1 reads from the manifests;
//! - `cargo +stable run --release -p measure`: the measurements;
//! - `cargo +stable run -p compile-checks`: the must-not-compile fixtures.
//!
//! The checks that claim "no allocation" read the counting allocator of the `measure` crate,
//! which is the one crate of the build with `unsafe` in it.

#![forbid(unsafe_code)]

use std::cell::Cell;
use std::fmt::Write;
use std::panic::{self, AssertUnwindSafe};
use std::rc::Rc;

use di::{MAX_DEPTH, Registry, Scope};
use editor_core::{Log, Render, Theme, Window, WindowOps, open_window};
use measure::counted;
use mod_clock::Clock;
use mod_logger::Logger;
use mod_statusbar::StatusBar;

/// Fails the surrounding check with a message unless the condition holds.
macro_rules! ensure {
    ($condition:expr, $($why:tt)+) => {
        if !$condition {
            return Err(format!($($why)+));
        }
    };
}

type Check = Result<(), String>;

/// Every mod crate's registration, in the app's order. `log` is the sink of the logger and the
/// drop record of the status bar and the clock.
fn register_all(registry: &mut Registry, log: &Log) {
    mod_theme::register(registry);
    mod_logger::register(registry, Some(log.clone()));
    mod_statusbar::register(registry, Some(log.clone()));
    mod_clock::register(registry, Some(log.clone()));
}

/// What the scenario showed, for the checks to judge.
struct Run {
    first: String,
    second: String,
    /// Refresh count of the clock after the two renders, reached by type through the status bar.
    clock_refreshes: Option<u32>,
    /// The shared log after the window was dropped.
    log: Vec<String>,
}

fn scenario() -> Run {
    let log = Log::default();
    let mut registry = Registry::new();
    register_all(&mut registry, &log);

    let mut window = open_window(&registry, "main");
    window.record_drop(log.clone());
    let first = window.render();
    window.resize(1024, 768);
    window.resize(640, 480);
    let second = window.render();
    let clock_refreshes =
        window.get::<Scope<StatusBar>>().and_then(|bar| bar.get::<Clock>()).map(|clock| clock.refreshes);
    drop(window);
    Run { first, second, clock_refreshes, log: log.take() }
}

/// Names in the `[dependencies]` table of a manifest.
fn dependencies(manifest: &str) -> Vec<&str> {
    manifest
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != "[dependencies]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.split('=').next())
        .map(str::trim)
        .collect()
}

fn c1_decoupling() -> Check {
    let expected: [(&str, &str, &[&str]); 7] = [
        ("di", include_str!("../../di/Cargo.toml"), &[]),
        ("core", include_str!("../../core/Cargo.toml"), &["di"]),
        ("mod-theme", include_str!("../../mod-theme/Cargo.toml"), &["di", "editor-core"]),
        ("mod-logger", include_str!("../../mod-logger/Cargo.toml"), &["di", "editor-core"]),
        ("mod-statusbar", include_str!("../../mod-statusbar/Cargo.toml"), &["di", "editor-core"]),
        ("mod-clock", include_str!("../../mod-clock/Cargo.toml"), &["di", "mod-statusbar"]),
        (
            "app",
            include_str!("../Cargo.toml"),
            &["di", "editor-core", "mod-theme", "mod-logger", "mod-statusbar", "mod-clock", "measure"],
        ),
    ];
    for (name, manifest, wanted) in expected {
        let found = dependencies(manifest);
        ensure!(found == wanted, "{name} depends on {found:?}, expected {wanted:?}");
    }
    Ok(())
}

fn c2_patch() -> Check {
    let mut themed = Registry::new();
    mod_theme::register(&mut themed);

    let window = Window::new("main");
    let (mut scope, counts) = counted(|| themed.create(window));
    ensure!(counts.allocs == 0, "creating a window with the theme mod allocated {} times", counts.allocs);
    ensure!(scope.component_count() == 0, "the theme mod left {} components", scope.component_count());
    ensure!(scope.theme == Theme::Dark, "the theme is {:?}", scope.theme);
    let dark = scope.render();
    ensure!(dark.contains("dark"), "render with the theme mod: {dark}");

    let light = open_window(&Registry::new(), "main").render();
    ensure!(light.contains("light"), "render without the theme mod: {light}");

    // A mod without a value can hook an event as well: still no component and no allocation
    // when a window is created.
    drop(scope);
    themed.on(|window: &mut Window, _, render: &mut Render| {
        if window.theme == Theme::Dark {
            render.out.push_str(" night");
        }
    });
    let window = Window::new("main");
    let (mut scope, counts) = counted(|| themed.create(window));
    ensure!(
        counts.allocs == 0 && scope.component_count() == 0,
        "a hook without a component cost {} allocations",
        counts.allocs
    );
    let night = scope.render();
    ensure!(night == "main 800x600 dark night", "render with a hook that has no component: {night}");
    Ok(())
}

fn c3_live_state(run: &Run) -> Check {
    for part in ["main", "800x600", "resizes=0"] {
        ensure!(run.first.contains(part), "first render lacks {part:?}: {}", run.first);
    }
    for part in ["640x480", "resizes=2"] {
        ensure!(run.second.contains(part), "second render lacks {part:?}: {}", run.second);
    }
    Ok(())
}

fn c4_nested(run: &Run) -> Check {
    for render in [&run.first, &run.second] {
        ensure!(
            render.contains("dark") && render.contains("status[clock]"),
            "render lacks the clock segment: {render}"
        );
    }
    // The clock is a component of the status bar's scope, which is a component of the window's
    // scope. Each window render refreshed it once.
    ensure!(run.clock_refreshes == Some(2), "clock refreshes after two renders: {:?}", run.clock_refreshes);

    // Without the clock mod the status bar that the statusbar mod creates has no segment.
    let mut registry = Registry::new();
    mod_statusbar::register(&mut registry, None);
    let mut window = open_window(&registry, "main");
    let render = window.render();
    ensure!(render.contains("status[]"), "render without the clock mod: {render}");
    ensure!(
        window.get::<Scope<StatusBar>>().is_some_and(|bar| bar.get::<Clock>().is_none()),
        "a clock without the clock mod"
    );

    // A hook without a component of its own reaches the components of other mods by type, here
    // a grandchild: the clock inside the status bar inside the window. It is registered last, so
    // it runs after the status bar's hook refreshed the clock.
    let mut registry = Registry::new();
    register_all(&mut registry, &Log::default());
    registry.on(|_: &mut Window, components, render: &mut Render| {
        let clock = components.get::<Scope<StatusBar>>().and_then(|bar| bar.get::<Clock>());
        let _ = write!(render.out, " clock-refreshes={:?}", clock.map(|clock| clock.refreshes));
    });
    let render = open_window(&registry, "main").render();
    ensure!(
        render.ends_with("status[clock] clock-refreshes=Some(1)"),
        "render with a hook that reads the clock: {render}"
    );
    Ok(())
}

fn c5_dying(run: &Run) -> Check {
    let wanted = ["clock", "statusbar", "logger: closed after 2 resizes", "window"];
    ensure!(run.log == wanted, "log after the drop is {:?}, expected {wanted:?}", run.log);
    Ok(())
}

fn c6_unused() -> Check {
    struct Unmodded(u64);

    // Mods of other parent types are registered; none of `Unmodded`.
    let log = Log::default();
    let mut registry = Registry::new();
    register_all(&mut registry, &log);

    let (mut scope, counts) = counted(|| registry.create(Unmodded(7)));
    ensure!(counts.allocs == 0, "creating a parent without mods allocated {} times", counts.allocs);
    ensure!(scope.component_count() == 0 && scope.0 == 7, "the scope of a parent without mods is not bare");
    let (_, counts) = counted(|| scope.emit(&mut 1u8));
    ensure!(counts.allocs == 0, "emitting on a bare scope allocated");
    let (scope, counts) = counted(|| Registry::new().create(Unmodded(8)));
    ensure!(counts.allocs == 0 && scope.0 == 8, "an empty registry allocated {} times", counts.allocs);

    let overhead = size_of::<Scope<Unmodded>>() - size_of::<Unmodded>();
    println!(
        "  c6: a parent without mods costs one TypeId lookup that misses; its scope is {overhead} bytes larger than the parent"
    );
    Ok(())
}

/// A value that counts itself when built and writes its name to a log when dropped.
struct Tracked {
    name: &'static str,
    log: Log,
}

impl Tracked {
    fn new(name: &'static str, log: &Log, built: &Rc<Cell<u32>>) -> Tracked {
        built.set(built.get() + 1);
        Tracked { name, log: log.clone() }
    }
}

impl Drop for Tracked {
    fn drop(&mut self) {
        self.log.borrow_mut().push(self.name.to_string());
    }
}

/// Runs `f` with panic output silenced. A panic comes back as its message.
fn caught<R>(f: impl FnOnce() -> R) -> Result<R, String> {
    let hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let result = panic::catch_unwind(AssertUnwindSafe(f));
    panic::set_hook(hook);
    result.map_err(|payload| match payload.downcast::<String>() {
        Ok(message) => *message,
        Err(payload) => payload
            .downcast::<&'static str>()
            .map_or_else(|_| "a panic without a message".to_string(), |message| message.to_string()),
    })
}

fn c7_panic_safety() -> Check {
    struct Probe(#[allow(dead_code)] Tracked);
    struct First(#[allow(dead_code)] Tracked);
    struct Second(#[allow(dead_code)] Tracked);
    struct Bomb;
    struct Never(#[allow(dead_code)] Tracked);
    struct Fine;

    let log = Log::default();
    let built = Rc::new(Cell::new(0));
    let mut registry = Registry::new();
    {
        let (log, built) = (log.clone(), built.clone());
        registry.attach(move |_, _: &mut Probe| First(Tracked::new("first", &log, &built)));
    }
    {
        let (log, built) = (log.clone(), built.clone());
        registry.attach(move |_, _: &mut Probe| Second(Tracked::new("second", &log, &built)));
    }
    registry.attach(|_, _: &mut Probe| -> Bomb { panic!("the bomb constructor went off") });
    {
        let (log, built) = (log.clone(), built.clone());
        registry.attach(move |_, _: &mut Probe| Never(Tracked::new("never", &log, &built)));
    }
    registry.attach(|_, _: &mut Fine| 5u8);

    let outcome = caught(|| registry.create(Probe(Tracked::new("probe", &log, &built))));
    let message = match outcome {
        Ok(_) => return Err("create returned although a constructor panicked".to_string()),
        Err(message) => message,
    };
    ensure!(message.contains("bomb"), "unexpected panic: {message}");
    let dropped = log.take();
    ensure!(dropped == ["second", "first", "probe"], "drop order after the panic: {dropped:?}");
    ensure!(built.get() == 3, "{} values were built, 3 were dropped", built.get());

    // The registry stays usable, also after more failed creates than `create` calls may nest:
    // the nesting count is restored when a constructor unwinds.
    for _ in 0..2 * MAX_DEPTH {
        ensure!(
            caught(|| registry.create(Probe(Tracked::new("probe", &log, &built)))).is_err(),
            "a later create did not panic"
        );
    }
    ensure!(log.borrow().len() as u32 == built.get() - 3, "{} built, {} dropped", built.get() - 3, log.borrow().len());
    let fine = registry.create(Fine);
    ensure!(fine.get::<u8>() == Some(&5), "the registry is not usable after the panics");

    // A panic two levels down, in a mod of the status bar that a mod of the window creates,
    // unwinds both scopes under construction, the inner one first.
    let log = Log::default();
    let mut nested = Registry::new();
    mod_logger::register(&mut nested, Some(log.clone()));
    mod_statusbar::register(&mut nested, Some(log.clone()));
    nested.patch(|_, _: &mut StatusBar| panic!("a mod of the status bar went off"));
    let mut window = Window::new("main");
    window.record_drop(log.clone());
    ensure!(caught(|| nested.create(window)).is_err(), "create returned although a nested constructor panicked");
    let dropped = log.take();
    ensure!(
        dropped == ["statusbar", "logger: closed after 0 resizes", "window"],
        "after the nested panic: {dropped:?}"
    );
    Ok(())
}

fn c8_reentrancy() -> Check {
    struct Dialog {
        title: &'static str,
    }
    /// A second window that the window "main" opens for itself.
    struct Palette(Option<Scope<Window>>);
    struct Node(#[allow(dead_code)] Tracked);

    let log = Log::default();
    let mut registry = Registry::new();
    register_all(&mut registry, &log);

    // A constructor creates another parent type while its own parent is being built.
    registry.attach(|registry, dialog: &mut Dialog| open_window(registry, dialog.title));
    let mut dialog = registry.create(Dialog { title: "about" });
    let render = dialog.get_mut::<Scope<Window>>().ok_or("the dialog has no window")?.render();
    ensure!(
        render == "about 800x600 dark resizes=0 status[clock]",
        "window created inside a constructor renders {render}"
    );
    drop(dialog);

    // A constructor creates its own parent type, and stops: only "main" opens a palette.
    registry.attach(|registry, window: &mut Window| {
        Palette((window.title == "main").then(|| open_window(registry, "palette")))
    });
    let main = open_window(&registry, "main");
    let palette = main.get::<Palette>().and_then(|palette| palette.0.as_ref()).ok_or("main has no palette window")?;
    ensure!(palette.title == "palette" && palette.theme == Theme::Dark, "the palette window did not get its mods");
    ensure!(palette.get::<Palette>().is_some_and(|inner| inner.0.is_none()), "the palette opened a palette");
    drop(main);

    // A constructor creates its own parent type every time: a cycle. It ends in a panic at the
    // nesting limit, which unwinds through every scope under construction.
    let built = Rc::new(Cell::new(0));
    log.borrow_mut().clear();
    {
        let (log, built) = (log.clone(), built.clone());
        registry.attach(move |registry, _: &mut Node| registry.create(Node(Tracked::new("node", &log, &built))));
    }
    let outcome = caught(|| registry.create(Node(Tracked::new("node", &log, &built))));
    let message = match outcome {
        Ok(_) => return Err("a constructor cycle returned".to_string()),
        Err(message) => message,
    };
    ensure!(message.contains("without end"), "unexpected panic: {message}");
    ensure!(built.get() == MAX_DEPTH + 1, "{} nodes were built", built.get());
    ensure!(log.borrow().len() as u32 == built.get(), "{} nodes built, {} dropped", built.get(), log.borrow().len());
    ensure!(open_window(&registry, "after").title == "after", "the registry is not usable after the cycle");
    println!("  c8: a constructor cycle panics after {MAX_DEPTH} nested creates: {message}");
    Ok(())
}

fn c9_access() -> Check {
    let log = Log::default();
    let mut registry = Registry::new();
    register_all(&mut registry, &log);
    let mut window = open_window(&registry, "main");
    window.record_drop(log.clone());

    // The scope borrows nothing from the registry: it keeps its hooks after the registry is gone.
    drop(registry);

    // Read and mutate the window through the scope.
    ensure!(window.title == "main", "title is {}", window.title);
    window.title.push('*');

    // A component by type, shared and mutable.
    ensure!(window.get::<Logger>().is_some_and(|logger| logger.resizes == 0), "no logger by type");
    window.get_mut::<Logger>().ok_or("no mutable logger by type")?.resizes = 40;

    // The window and a component, both mutable at once.
    let (parent, mut components) = window.parts();
    let logger = components.get_mut::<Logger>().ok_or("no window and logger at once")?;
    parent.size = (1, 1);
    logger.resizes += 2;
    let render = window.render();
    ensure!(render == "main* 1x1 dark resizes=42 status[clock]", "render after direct access: {render}");

    // A component of a component: the clock belongs to the status bar's scope.
    ensure!(window.get::<Clock>().is_none(), "the window's scope holds a clock");
    let bar = window.get_mut::<Scope<StatusBar>>().ok_or("no status bar by type")?;
    bar.get_mut::<Clock>().ok_or("no clock by type")?.refreshes = 0;
    ensure!(window.component_count() == 2, "{} components", window.component_count());

    // Take the window back out: the components die first, the window stays alive.
    let bare: Window = window.into_parent();
    let dropped = log.borrow().clone();
    ensure!(dropped == ["clock", "statusbar", "logger: closed after 42 resizes"], "after into_parent: {dropped:?}");
    ensure!(
        bare.title == "main*" && bare.size == (1, 1),
        "the window that came back out is not the one that was mutated"
    );
    drop(bare);
    ensure!(log.borrow().last().is_some_and(|last| last == "window"), "the window was not dropped last");
    Ok(())
}

fn c10_no_unsafe() -> Check {
    let roots = [
        ("di", include_str!("../../di/src/lib.rs")),
        ("core", include_str!("../../core/src/lib.rs")),
        ("mod-theme", include_str!("../../mod-theme/src/lib.rs")),
        ("mod-logger", include_str!("../../mod-logger/src/lib.rs")),
        ("mod-statusbar", include_str!("../../mod-statusbar/src/lib.rs")),
        ("mod-clock", include_str!("../../mod-clock/src/lib.rs")),
        ("app", include_str!("main.rs")),
    ];
    for (name, source) in roots {
        ensure!(source.lines().any(|line| line == "#![forbid(unsafe_code)]"), "{name} does not forbid unsafe code");
    }
    Ok(())
}

fn c11_order() -> Check {
    fn light(registry: &mut Registry) {
        registry.patch(|_, window: &mut Window| window.theme = Theme::Light);
    }

    // Two mods patch the same field: the one registered later wins.
    let mut dark_then_light = Registry::new();
    mod_theme::register(&mut dark_then_light);
    light(&mut dark_then_light);
    ensure!(open_window(&dark_then_light, "w").theme == Theme::Light, "dark then light did not end light");
    let mut light_then_dark = Registry::new();
    light(&mut light_then_dark);
    mod_theme::register(&mut light_then_dark);
    ensure!(open_window(&light_then_dark, "w").theme == Theme::Dark, "light then dark did not end dark");

    // Hooks of one event run in registration order too: the logger registered before the
    // status bar, so its text comes first.
    let log = Log::default();
    let mut registry = Registry::new();
    register_all(&mut registry, &log);
    let render = open_window(&registry, "w").render();
    ensure!(render.find("resizes=") < render.find("status["), "hook order in {render}");

    // The same patch twice runs twice.
    let runs = Rc::new(Cell::new(0));
    let mut twice = Registry::new();
    for _ in 0..2 {
        let runs = runs.clone();
        twice.patch(move |_, _: &mut Window| runs.set(runs.get() + 1));
    }
    open_window(&twice, "w");
    ensure!(runs.get() == 2, "a patch registered twice ran {} times", runs.get());

    // The same component twice is rejected, and the registry keeps the first registration.
    let mut registry = Registry::new();
    mod_logger::register(&mut registry, None);
    let message = match caught(|| mod_logger::register(&mut registry, None)) {
        Ok(()) => return Err("the logger mod registered twice".to_string()),
        Err(message) => message,
    };
    ensure!(message.contains("already attached"), "unexpected panic: {message}");
    let mut window = open_window(&registry, "w");
    window.resize(1, 1);
    let render = window.render();
    ensure!(
        window.component_count() == 1 && render.ends_with("resizes=1"),
        "after the rejected registration: {render}"
    );
    println!("  c11: registering a component type twice panics: {message}");

    // Registering a mod of a type while one of its scopes is alive is rejected as well.
    let message = match caught(|| mod_theme::register(&mut registry)) {
        Ok(()) => return Err("a mod registered while a scope of its parent type was alive".to_string()),
        Err(message) => message,
    };
    ensure!(message.contains("while one of its scopes is alive"), "unexpected panic: {message}");
    drop(window);
    mod_theme::register(&mut registry);
    ensure!(open_window(&registry, "w").theme == Theme::Dark, "registration after the scope died did not apply");
    Ok(())
}

fn main() {
    let run = scenario();
    println!("  first render:  {}", run.first);
    println!("  second render: {}", run.second);
    println!("  after the drop: {:?}", run.log);

    let checks: [(&str, &str, Check); 11] = [
        ("c1", "decoupling", c1_decoupling()),
        ("c2", "patch", c2_patch()),
        ("c3", "live state", c3_live_state(&run)),
        ("c4", "nested", c4_nested(&run)),
        ("c5", "dying", c5_dying(&run)),
        ("c6", "unused costs nothing", c6_unused()),
        ("c7", "panic safety", c7_panic_safety()),
        ("c8", "re-entrancy", c8_reentrancy()),
        ("c9", "access", c9_access()),
        ("c10", "no unsafe", c10_no_unsafe()),
        ("c11", "order", c11_order()),
    ];
    let mut failed = 0;
    for (id, name, outcome) in checks {
        match outcome {
            Ok(()) => println!("PASS {id} {name}"),
            Err(why) => {
                failed += 1;
                println!("FAIL {id} {name}: {why}");
            }
        }
    }
    if failed > 0 {
        std::process::exit(1);
    }
}

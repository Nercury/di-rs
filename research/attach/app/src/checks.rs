//! The checks c1 to c11: what every candidate design of step 1 had to pass.

use std::cell::Cell;
use std::rc::Rc;

use di::{Builder, Event, EventMut, Registry, Scope};
use editor_core::{Log, Theme, Window, WindowOps, open_window};
use measure::alloc::count;
use mod_clock::Clock;
use mod_logger::Logger;
use mod_statusbar::StatusBar;

use crate::robust::{control, rejected};
use crate::support::{Outcome, cargo, caught, ensure, probe, run, sources, words};

/// Runs each mod crate's registration in the scenario's order. `log` is the logger's sink and the
/// drop recorder of the status bar and the clock.
pub fn register_all(builder: &mut Builder, log: &Log) {
    mod_theme::register(builder);
    mod_logger::register(builder, Some(log.clone()));
    mod_statusbar::register(builder, Some(log.clone()));
    mod_clock::register(builder, Some(log.clone()));
}

pub fn full_registry(log: &Log) -> Registry {
    let mut builder = Builder::new();
    register_all(&mut builder, log);
    builder.build()
}

/// What the scenario run produced.
pub struct Scenario {
    pub first_render: String,
    pub second_render: String,
    /// The log after the window was dropped.
    pub log: Vec<String>,
    /// Whether the window's scope held a status bar scope, and that one a `Clock`.
    status_bar_has_clock: bool,
    /// Whether the window's own scope held a `Clock`.
    window_has_clock: bool,
}

pub fn run_scenario() -> Scenario {
    let log = Log::new();
    let registry = full_registry(&log);
    let cx = registry.cx();

    let mut window = open_window(cx, "main");
    window.record_drop(log.clone());
    let first_render = window.render(cx);
    window.resize(cx, 1024, 768);
    window.resize(cx, 640, 480);
    let second_render = window.render(cx);
    let status_bar_has_clock = mod_statusbar::of(&window).is_some_and(|bar| bar.child::<Clock>().is_some());
    let window_has_clock = window.child::<Clock>().is_some();
    drop(window);

    Scenario { first_render, second_render, log: log.take(), status_bar_has_clock, window_has_clock }
}

/// The names of the workspace crates `package` depends on directly, from
/// `cargo tree --edges normal --depth 1`.
fn direct_dependencies(package: &str) -> Result<Vec<String>, String> {
    let tree = run(cargo().args([
        "tree",
        "--offline",
        "--edges",
        "normal",
        "--prefix",
        "none",
        "--depth",
        "1",
        "-p",
        package,
    ]))?;
    ensure(tree.success, format!("cargo tree -p {package} failed: {}", tree.stderr.trim()))?;
    // Every line is `<name> v<version> (<path>)`; the first is the package itself.
    let mut names: Vec<String> =
        tree.stdout.lines().skip(1).filter_map(|line| line.split_whitespace().next()).map(str::to_string).collect();
    names.sort();
    Ok(names)
}

pub fn c1_decoupling() -> Outcome {
    let expected: [(&str, &[&str]); 9] = [
        ("di", &[]),
        ("editor-core", &["di"]),
        ("mod-theme", &["di", "editor-core"]),
        ("mod-logger", &["di", "editor-core"]),
        ("mod-statusbar", &["di", "editor-core"]),
        ("mod-clock", &["di", "editor-core", "mod-statusbar"]),
        ("app", &["di", "editor-core", "measure", "mod-clock", "mod-logger", "mod-statusbar", "mod-theme"]),
        ("measure", &["di", "editor-core", "mod-clock", "mod-logger", "mod-statusbar", "mod-theme"]),
        ("fixtures", &["di", "editor-core"]),
    ];
    let mut evidence =
        vec!["direct dependencies according to `cargo tree --edges normal --depth 1 -p <crate>`:".to_string()];
    for (package, dependencies) in expected {
        let found = direct_dependencies(package)?;
        ensure(found == dependencies, format!("{package} depends on {found:?}, expected {dependencies:?}"))?;
        let found = if found.is_empty() { "(nothing)".to_string() } else { found.join(", ") };
        evidence.push(format!("  {package} -> {found}"));
    }
    // In app's own tree `measure` is the library alone: nothing may hang below it. With
    // `--prefix depth` every line starts with its depth.
    let tree = run(cargo().args([
        "tree",
        "--offline",
        "--edges",
        "normal",
        "--prefix",
        "depth",
        "--depth",
        "2",
        "-p",
        "app",
    ]))?;
    ensure(tree.success, format!("cargo tree -p app failed: {}", tree.stderr.trim()))?;
    let mut lines = tree.stdout.lines().skip_while(|line| !line.starts_with("1measure "));
    ensure(lines.next().is_some(), "measure is missing from app's tree")?;
    let below_measure = lines.next().filter(|line| line.starts_with('2'));
    ensure(below_measure.is_none(), format!("in app's tree, measure brings dependencies: {below_measure:?}"))?;

    // The registration of every mod crate is one function of its own that takes the builder.
    for package in ["mod-theme", "mod-logger", "mod-statusbar", "mod-clock"] {
        let registers = sources(package)?
            .iter()
            .flat_map(|(_, text)| text.lines())
            .filter(|line| line.starts_with("pub fn register(builder: &mut di::Builder"))
            .count();
        ensure(
            registers == 1,
            format!("{package} has {registers} functions `pub fn register(builder: &mut di::Builder, ..)`"),
        )?;
    }
    for line in [
        "the base crate (`core/`, package editor-core) names no mod; every mod names it; clock names statusbar and not the reverse",
        "only app and the measurement binaries name all mods; app uses the library of measure (the counting",
        "  allocator), which in app's tree has no dependencies: the binaries get theirs through a feature",
        "registration is one `pub fn register(builder: &mut di::Builder, ..)` per mod crate, run by app in the order",
        "  theme, logger, statusbar, clock",
    ] {
        evidence.push(line.to_string());
    }
    Ok(evidence)
}

pub fn c2_patch() -> Outcome {
    let (_, probe) = count(|| Box::new(0u64));
    ensure(probe.allocs == 1, "the counting allocator is not active")?;

    let mut builder = Builder::new();
    mod_theme::register(&mut builder);
    let registry = builder.build();
    let cx = registry.cx();
    let nothing = Builder::new().build();

    let without = nothing.cx().create(Window::new("w")).render(nothing.cx());
    let window = Window::new("w");
    let (window, create) = count(|| cx.create(window));
    let with = window.render(cx);
    ensure(without == "w 800x600 light", format!("without the mod the window renders `{without}`"))?;
    ensure(with == "w 800x600 dark", format!("with the mod the window renders `{with}`"))?;
    ensure(window.child_count() == 0, format!("the scope holds {} children", window.child_count()))?;
    ensure(
        create.allocs + create.reallocs == 0,
        format!("create made {} allocator calls", create.allocs + create.reallocs),
    )?;
    Ok(vec![
        format!("without mod-theme: `{without}`; with it: `{with}`"),
        format!(
            "children in the scope: {}; allocator calls during create: {}",
            window.child_count(),
            create.allocs + create.reallocs
        ),
    ])
}

pub fn c3_live_state(scenario: &Scenario) -> Outcome {
    for part in ["main", "800x600", "dark", "status[clock]", "resizes=0"] {
        ensure(
            scenario.first_render.contains(part),
            format!("the first render `{}` lacks `{part}`", scenario.first_render),
        )?;
    }
    for part in ["640x480", "dark", "status[clock]", "resizes=2"] {
        ensure(
            scenario.second_render.contains(part),
            format!("the second render `{}` lacks `{part}`", scenario.second_render),
        )?;
    }

    // A plain struct: no shared ownership and no interior mutability is named in any mod crate.
    let shared = ["Rc", "Weak", "Arc", "Cell", "RefCell", "OnceCell", "UnsafeCell", "Mutex", "RwLock"];
    let mut files = 0;
    for package in ["mod-theme", "mod-logger", "mod-statusbar", "mod-clock"] {
        for (path, text) in sources(package)? {
            files += 1;
            let found: Vec<&str> = words(&text).filter(|word| shared.contains(word)).collect();
            ensure(found.is_empty(), format!("{path} names {found:?}"))?;
        }
    }
    let mut evidence = vec![
        format!("first render:  `{}`", scenario.first_render),
        format!("second render: `{}`", scenario.second_render),
        format!(
            "the logger is `struct Logger {{ pub resizes: u32, sink: Option<Log> }}`, {} bytes; its two hooks get it as \
             `&mut Logger` and `&Logger`",
            size_of::<Logger>()
        ),
        format!("none of {shared:?} occurs as a word in the {files} source files of the four mod crates, comments included"),
        "what is shared in the scenario is `editor_core::Log`, the test recorder that the app reads after the window is"
            .to_string(),
        "  gone (the logger's sink, the drop recorder); the mods hold it as `Option<Log>` and it is `None` when measuring"
            .to_string(),
        "where plain ends: the logger changes its count in `Resized`, an exclusive event, and only reads it in `Render`,"
            .to_string(),
        "  a shared one. A hook of a shared event gets `&`, so a mod that changes state of its own while a window renders"
            .to_string(),
        "  keeps that state in a `Cell` (the control form of this fixture) and cannot keep it as a plain field:"
            .to_string(),
        control()?,
    ];
    rejected(
        "shared_hook_state",
        &["error[E0594]", "cannot assign to `renders.0`, which is behind a `&` reference"],
        40,
        &mut evidence,
    )?;
    Ok(evidence)
}

pub fn c4_nested(scenario: &Scenario) -> Outcome {
    ensure(scenario.first_render.contains("status[clock]"), "the clock's segment is not in the rendering")?;
    ensure(scenario.status_bar_has_clock, "the status bar in the window's scope has no Clock child")?;
    ensure(!scenario.window_has_clock, "the window's own scope holds a Clock")?;
    Ok(vec![
        "mod-statusbar's constructor calls `cx.create(StatusBar::new(..))`, so mod-clock's constructor ran on it:"
            .to_string(),
        "  the rendering shows `status[clock]`; the window's scope holds a `Scope<StatusBar>`, and that scope, not the"
            .to_string(),
        "  window's, holds the `Clock`".to_string(),
    ])
}

pub fn c5_dying(scenario: &Scenario) -> Outcome {
    let expected = ["clock dropped", "statusbar dropped", "logger: closed after 2 resizes", "window dropped"];
    ensure(scenario.log == expected, format!("after the drop the log is {:?}", scenario.log))?;
    Ok(vec![format!("the log after `drop(window)`, in order: {:?}", scenario.log)])
}

/// A parent type that no mod is registered for.
struct Unmodded(#[allow(dead_code)] u64);

/// Events of `Window` that no mod hooks.
enum Unheard {}

impl Event for Unheard {
    type Parent = Window;
    type Args<'a> = u32;
}

impl EventMut for Unheard {
    type Parent = Window;
    type Args<'a> = u32;
}

pub fn c6_unused_costs_nothing() -> Outcome {
    let registry = full_registry(&Log::new());
    let cx = registry.cx();
    let (scope, create) = count(|| cx.create(Unmodded(7)));
    let children = scope.child_count();
    let ((), dropped) = count(|| drop(scope));
    ensure(
        create.allocs + create.reallocs == 0,
        format!("create made {} allocator calls", create.allocs + create.reallocs),
    )?;
    ensure(dropped.frees == 0 && children == 0, "the scope of an unmodded type held something")?;

    let mut window = open_window(cx, "w");
    let mut heard = 0;
    let ((), emitted) = count(|| {
        window.emit::<Unheard>(cx, &mut heard);
        window.emit_mut::<Unheard>(cx, &mut heard);
    });
    let calls = emitted.allocs + emitted.reallocs + emitted.frees;
    ensure(calls == 0, format!("emitting an event without hooks made {calls} allocator calls"))?;
    ensure(heard == 0, "an event without hooks reached a hook")?;
    Ok(vec![
        "with all four mods registered, create+drop of a type without mods: 0 allocator calls".to_string(),
        "emitting a shared and an exclusive event that nobody hooks, on a window with all four mods: 0 allocator calls"
            .to_string(),
        format!(
            "what they still cost: one lookup by TypeId that misses, per create and per emit, and a scope {} bytes \
             larger than the parent ({} against {}). Timed by `measure`: the 48-byte window pays 3 to 5 ns per \
             create on top of being moved and dropped, depending on where it is assembled (m0 and its INFO lines), \
             a parent of 8 bytes 1.4 ns, and an emit about 1 ns (`emit hooks=0`)",
            size_of::<Scope<Unmodded>>() - size_of::<Unmodded>(),
            size_of::<Scope<Unmodded>>(),
            size_of::<Unmodded>()
        ),
    ])
}

/// Counts its constructions and reports its drop.
pub struct Noisy {
    name: &'static str,
    log: Log,
}

impl Noisy {
    pub fn new(name: &'static str, log: &Log, made: &Cell<u32>) -> Noisy {
        made.set(made.get() + 1);
        Noisy { name, log: log.clone() }
    }
}

impl Drop for Noisy {
    fn drop(&mut self) {
        self.log.push(format!("{} dropped", self.name));
    }
}

/// A child type per number: a parent has one child of a type.
pub struct Kid<const N: usize>(#[allow(dead_code)] pub Noisy);

struct Fragile(#[allow(dead_code)] Noisy);

/// A parent that owns heap memory, for counting what a failed create leaves behind.
struct Heavy(#[allow(dead_code)] String);

/// A parent whose mod creates an [`Inner`], and that parent.
struct Outer(#[allow(dead_code)] Noisy);
struct Inner(#[allow(dead_code)] Noisy);

pub fn c7_constructor_panic() -> Outcome {
    let log = Log::new();
    let made = Rc::new(Cell::new(0));
    let fail = Rc::new(Cell::new(true));

    let mut builder = Builder::new();
    builder.attach({
        let (log, made) = (log.clone(), made.clone());
        move |_, _: &mut Fragile| Kid::<1>(Noisy::new("first", &log, &made))
    });
    builder.attach({
        let (log, made) = (log.clone(), made.clone());
        move |_, _: &mut Fragile| Kid::<2>(Noisy::new("second", &log, &made))
    });
    builder.attach({
        let (log, made, fail) = (log.clone(), made.clone(), fail.clone());
        move |_, _: &mut Fragile| {
            if fail.get() {
                panic!("the third constructor failed");
            }
            Kid::<3>(Noisy::new("third", &log, &made))
        }
    });
    builder.attach({
        let (log, made) = (log.clone(), made.clone());
        move |_, _: &mut Fragile| Kid::<4>(Noisy::new("fourth", &log, &made))
    });
    // The same shape with values that own heap memory and write nowhere, to count allocations.
    builder.attach(|_, heavy: &mut Heavy| vec![heavy.0.len(); 8]);
    builder.attach(|_, heavy: &mut Heavy| heavy.0.clone());
    builder.attach({
        let fail = fail.clone();
        move |_, _: &mut Heavy| -> Box<u64> {
            if fail.get() {
                panic!("the third constructor failed");
            }
            Box::new(3)
        }
    });
    builder.attach({
        let (log, made) = (log.clone(), made.clone());
        move |_, _: &mut Outer| Kid::<1>(Noisy::new("outer child", &log, &made))
    });
    builder.attach({
        let (log, made) = (log.clone(), made.clone());
        move |cx, _: &mut Outer| cx.create(Inner(Noisy::new("inner", &log, &made)))
    });
    builder.attach({
        let (log, made) = (log.clone(), made.clone());
        move |_, _: &mut Inner| Kid::<1>(Noisy::new("inner child", &log, &made))
    });
    builder.attach(|_, _: &mut Inner| -> u64 { panic!("a constructor of the inner parent failed") });
    let registry = builder.build();
    let cx = registry.cx();

    let failed = caught(|| cx.create(Fragile(Noisy::new("parent", &log, &made))));
    let message = match failed {
        Ok(_) => return Err("create returned although a constructor panicked".to_string()),
        Err(caught) => caught.message,
    };
    let after_panic = log.take();
    ensure(
        after_panic == ["second dropped", "first dropped", "parent dropped"],
        format!("after the panic the log is {after_panic:?}"),
    )?;
    ensure(made.get() == 3, format!("{} values were made, {} dropped", made.get(), after_panic.len()))?;

    // What a failed create allocates, it frees. The parent is built inside the counted region.
    // This is not the first panic that `caught` stops, so the place of the panic, which `caught`
    // keeps, replaces an older one.
    let (panicked, leaked) =
        count(|| caught(|| cx.create(Heavy("a parent that owns heap memory".to_string()))).is_err());
    ensure(panicked, "the create of the heap-owning parent returned")?;
    ensure(
        leaked.allocs == leaked.frees && leaked.allocs >= 5,
        format!("the failed create made {} allocations and {} frees", leaked.allocs, leaked.frees),
    )?;

    // A panic two creates deep: a mod of the outer parent creates the inner one, whose second
    // mod panics.
    let nested = caught(|| cx.create(Outer(Noisy::new("outer", &log, &made))));
    ensure(nested.is_err(), "the create returned although a constructor of a nested parent panicked")?;
    let after_nested = log.take();
    ensure(
        after_nested == ["inner child dropped", "inner dropped", "outer child dropped", "outer dropped"],
        format!("after the nested panic the log is {after_nested:?}"),
    )?;

    // A thousand more failed creates leave nothing behind.
    let before = made.get();
    for _ in 0..1000 {
        ensure(
            caught(|| cx.create(Fragile(Noisy::new("parent", &log, &made)))).is_err(),
            "a create with a panicking constructor returned",
        )?;
    }
    let (made_since, dropped_since) = (made.get() - before, log.take().len() as u32);
    ensure(
        made_since == dropped_since,
        format!("1000 failed creates made {made_since} values and dropped {dropped_since}"),
    )?;

    fail.set(false);
    let scope = cx.create(Fragile(Noisy::new("parent", &log, &made)));
    ensure(scope.child_count() == 4, format!("the next create attached {} children", scope.child_count()))?;
    drop(scope);
    let after_success = log.take();
    ensure(
        after_success == ["fourth dropped", "third dropped", "second dropped", "first dropped", "parent dropped"],
        format!("after the second create the log is {after_success:?}"),
    )?;
    Ok(vec![
        format!("the third of four constructors panics with `{message}`; drops during the unwind: {after_panic:?}"),
        "3 values made, 3 dropped; the fourth constructor never ran".to_string(),
        format!(
            "a failed create of a parent and two children that own heap memory, counted with the panic and its \
             message: {} allocations, {} frees",
            leaked.allocs, leaked.frees
        ),
        format!("a panic in a mod of a parent that a mod of another parent creates; drops: {after_nested:?}"),
        format!("1000 more failed creates: {made_since} values made, {dropped_since} dropped"),
        format!("the same registry then creates a full scope; its drops: {after_success:?}"),
    ])
}

struct Dialog;
struct Folder {
    depth: u32,
}
struct Ouroboros(#[allow(dead_code)] Noisy);

pub fn c8_reentrancy() -> Outcome {
    let log = Log::new();
    let made = Rc::new(Cell::new(0));
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    // A mod of Dialog that opens a window while the dialog is being built.
    builder.attach(|cx, _: &mut Dialog| open_window(cx, "inner"));
    // A mod of Folder that creates a Folder: a recursion that ends.
    builder.attach(|cx, folder: &mut Folder| (folder.depth > 0).then(|| cx.create(Folder { depth: folder.depth - 1 })));
    // A mod of Ouroboros that always creates an Ouroboros: a cycle.
    builder.attach({
        let (log, made) = (log.clone(), made.clone());
        move |cx, _: &mut Ouroboros| cx.create(Ouroboros(Noisy::new("ouroboros", &log, &made)))
    });
    let registry = builder.build();
    let cx = registry.cx();

    let dialog = cx.create(Dialog);
    let inner = dialog.child::<Scope<Window>>().ok_or("the dialog has no window child")?;
    let inner_render = inner.render(cx);
    ensure(
        inner_render == "inner 800x600 dark resizes=0 status[clock]",
        format!("the window opened by a mod renders `{inner_render}`"),
    )?;
    drop(dialog);
    log.take();

    let mut folders = 1;
    let root = cx.create(Folder { depth: 5 });
    let mut folder = &root;
    while let Some(Some(child)) = folder.child::<Option<Scope<Folder>>>() {
        folders += 1;
        folder = child;
    }
    ensure(folders == 6, format!("the folder recursion created {folders} folders"))?;

    let cycle = caught(|| cx.create(Ouroboros(Noisy::new("ouroboros", &log, &made))));
    let message = match cycle {
        Ok(_) => return Err("a constructor cycle returned".to_string()),
        Err(caught) => caught.message,
    };
    let dropped = log.take().len() as u32;
    ensure(
        message.starts_with("di: creating `app::checks::Ouroboros` inside 64 nested creates"),
        format!("the cycle ended with an unexpected panic: `{message}`"),
    )?;
    ensure(made.get() == dropped, format!("the cycle made {} values and dropped {dropped}", made.get()))?;
    ensure(cx.create(Folder { depth: 1 }).child_count() == 1, "the registry is not usable after the cycle")?;

    // The smallest limit is one level. Zero would make every create of a type with mods panic,
    // nested or not, so it is refused where it is set.
    let zero = match caught(|| Builder::new().max_depth(0)) {
        Ok(()) => return Err("Builder::max_depth(0) was accepted".to_string()),
        Err(caught) => caught,
    };
    ensure(
        zero.message.starts_with("di: Builder::max_depth(0) would make every create of a type that has mods")
            && zero.raised_at.starts_with(&source_path("app", "checks.rs")),
        format!("max_depth(0) panicked with `{}` at {}", zero.message, zero.raised_at),
    )?;
    let mut builder = Builder::new();
    builder.max_depth(1);
    builder.attach(|cx, folder: &mut Folder| (folder.depth > 0).then(|| cx.create(Folder { depth: folder.depth - 1 })));
    let one_level = builder.build();
    ensure(
        one_level.cx().create(Folder { depth: 0 }).child_count() == 1,
        "with max_depth(1) a create that nests nothing did not run its mod",
    )?;
    let nested = match caught(|| one_level.cx().create(Folder { depth: 1 })) {
        Ok(_) => return Err("with max_depth(1) a create inside a create returned".to_string()),
        Err(caught) => caught.message,
    };
    ensure(
        nested.starts_with("di: creating `app::checks::Folder` inside 1 nested creates and emits"),
        format!("with max_depth(1) a create inside a create panicked with `{nested}`"),
    )?;

    // What the guard cannot see, in a process of its own because it ends in a stack overflow.
    let bypass = probe(&["bypass"])?;
    let overflow = bypass.stderr.lines().find(|line| line.contains("overflowed its stack")).unwrap_or("").trim();
    let bypass_outcome = if bypass.success {
        format!("it returned: `{}`", bypass.stdout.trim())
    } else if overflow.is_empty() {
        format!("the process ended with {}: {}", bypass.status, bypass.stderr.trim())
    } else {
        format!("the process ended with {} after `{overflow}`", bypass.status)
    };
    Ok(vec![
        format!(
            "a mod of Dialog calls `open_window(cx, ..)`: the dialog's scope holds a window that renders `{inner_render}`"
        ),
        format!("a mod of Folder that creates a Folder while depth > 0: {folders} nested folders, the recursion ends"),
        format!("a mod of X that always creates an X: create panics with `{message}`"),
        format!(
            "  {} values were made on the way down and {dropped} dropped by the unwind; the registry still works",
            made.get()
        ),
        format!("`max_depth(0)` is refused at the call, {}: `{}`", zero.raised_at, zero.message),
        format!("with `max_depth(1)` a create that nests nothing runs its mods, and a create inside it panics: `{nested}`"),
        "not covered by the guard: a constructor that ignores its Cx, reaches the registry through a handle it captured"
            .to_string(),
        format!("  and starts from `Registry::cx()` again counts from zero. Run as a child process: {bypass_outcome}"),
    ])
}

/// A zero-sized child.
struct Marker;

pub fn c9_access() -> Outcome {
    let log = Log::new();
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    builder.attach(|_, _: &mut Window| Marker);
    let registry = builder.build();
    let cx = registry.cx();
    let mut window = open_window(cx, "main");
    window.record_drop(log.clone());

    // Read and mutate the window through the scope.
    ensure(window.title == "main" && window.size == (800, 600), "the window is not readable through the scope")?;
    window.title.push('!');
    window.resize(cx, 320, 200);
    let render = window.render(cx);
    ensure(
        render == "main! 320x200 dark resizes=1 status[clock]",
        format!("after a title change and a resize the window renders `{render}`"),
    )?;

    // Reach children by type, also a zero-sized one.
    let resizes = window.child::<Logger>().map(|logger| logger.resizes);
    ensure(resizes == Some(1), format!("child::<Logger>() reports {resizes:?} resizes"))?;
    let segments = mod_statusbar::of(&window).map(|bar| bar.segments.clone());
    ensure(
        segments.as_deref() == Some(&["clock".to_string()][..]),
        format!("the status bar child has segments {segments:?}"),
    )?;
    ensure(size_of::<Marker>() == 0 && window.child::<Marker>().is_some(), "the zero-sized child is not reachable")?;
    ensure(window.child::<Clock>().is_none(), "the clock belongs to the status bar's scope, not the window's")?;
    let children = window.child_count();
    ensure(children == 3, format!("the window's scope holds {children} children"))?;

    // Mutate a child from outside, then the parent and a child together.
    window.child_mut::<Logger>().ok_or("child_mut::<Logger>() found nothing")?.resizes += 10;
    if let Some(bar) = window.child_mut::<Scope<StatusBar>>() {
        bar.segments.push("battery".to_string());
    }
    let (parent, mut parts) = window.parts();
    let logger = parts.get_mut::<Logger>().ok_or("parts().get_mut::<Logger>() found nothing")?;
    parent.title = format!("{} ({} resizes)", parent.title, logger.resizes);
    logger.resizes = 0;
    ensure(parts.len() == 3 && parts.get::<Marker>().is_some(), "parts() does not see the children")?;
    let render = window.render(cx);
    ensure(
        render == "main! (11 resizes) 320x200 dark resizes=0 status[clock,battery]",
        format!("after the changes through child_mut and parts the window renders `{render}`"),
    )?;

    // Take the window back out.
    let window: Window = window.into_parent();
    let after_take = log.take();
    ensure(
        after_take == ["clock dropped", "statusbar dropped", "logger: closed after 0 resizes"],
        format!("after into_parent the log is {after_take:?}"),
    )?;
    ensure(
        window.theme == Theme::Dark && window.size == (320, 200),
        "the window taken out lost what the mods changed",
    )?;
    // A scope without mods around the same window: nothing of the mods takes part any more.
    let nothing = Builder::new().build();
    let bare = nothing.cx().create(window);
    let orphan_render = bare.render(nothing.cx());
    ensure(
        orphan_render == "main! (11 resizes) 320x200 dark",
        format!("the window taken out renders `{orphan_render}`"),
    )?;
    drop(bare);
    ensure(log.take() == ["window dropped"], "the window taken out did not drop last")?;
    Ok(vec![
        "the scope dereferences to the window: fields read and write through it".to_string(),
        format!(
            "by type: `child::<Logger>()` -> {resizes:?} resizes, `mod_statusbar::of(&window)` -> segments {:?}, \
             `child::<Marker>()` -> a child of 0 bytes; {children} children",
            segments.unwrap_or_default()
        ),
        format!("`child_mut` and `parts()` change children, and parent and child together: `{render}`"),
        format!(
            "`into_parent()` drops the children first ({after_take:?}) and returns a `Window` of {} bytes:",
            size_of::<Window>()
        ),
        format!(
            "  it keeps what the mods patched (dark) and holds nothing of them: in a scope without mods it renders \
             `{orphan_render}`"
        ),
    ])
}

pub fn c10_forbidden() -> Outcome {
    // Spelled in two parts so that this file passes its own scan.
    let keyword = concat!("un", "safe");
    let attribute = format!("#![forbid({keyword}_code)]");
    let mut evidence = Vec::new();
    for package in ["di", "core", "mod-theme", "mod-logger", "mod-statusbar", "mod-clock", "app", "fixtures"] {
        let files = sources(package)?;
        let mut roots = 0;
        for (path, text) in &files {
            // The crate roots: `lib.rs`, `main.rs`, and every further binary.
            if path.ends_with("/lib.rs") || path.ends_with("/main.rs") || path.contains("/bin/") {
                roots += 1;
                ensure(text.contains(&attribute), format!("{path} lacks {attribute}"))?;
            }
            let uses = text
                .lines()
                .map(str::trim)
                .filter(|line| !line.starts_with("//") && *line != attribute && words(line).any(|word| word == keyword))
                .count();
            ensure(uses == 0, format!("{path} has {uses} code lines with `{keyword}`"))?;
        }
        ensure(roots >= 1, format!("{package} has no crate root"))?;
        evidence.push(format!(
            "{package}: {} source file(s), {roots} crate root(s) with `{attribute}`, no other use of the keyword",
            files.len()
        ));
    }
    evidence.push(format!(
        "the build's only {keyword} code is the counting allocator in measure/src/alloc.rs: `GlobalAlloc` is an {keyword} trait"
    ));
    Ok(evidence)
}

/// A second mod that patches the field `mod-theme` patches.
fn register_light(builder: &mut Builder) {
    builder.attach(|_, window: &mut Window| window.theme = Theme::Light);
}

/// A second mod that attaches a `Logger` to windows, as `mod-logger` does. Unlike the
/// registration functions of the mod crates it is not `track_caller`, so the place `di` reports
/// for it is the `attach` in here.
fn register_second_logger(builder: &mut Builder) {
    builder.attach(|_, _: &mut Window| Logger::new(None));
}

/// `<package>/src/<file>` as the compiler spells the path of that source file in a panic location.
fn source_path(package: &str, file: &str) -> String {
    [package, "src", file].join(std::path::MAIN_SEPARATOR_STR)
}

/// The lines of the places in `file` that `message` names, in order.
fn lines_named(message: &str, file: &str) -> Vec<u32> {
    let line = |rest: &str| rest.strip_prefix(':')?.split(':').next()?.parse().ok();
    message.split(file).skip(1).filter_map(line).collect()
}

/// The scenario's rendering when the two mods with render hooks are registered in this order.
fn render_with(register: impl FnOnce(&mut Builder)) -> String {
    let mut builder = Builder::new();
    register(&mut builder);
    let registry = builder.build();
    let cx = registry.cx();
    open_window(cx, "w").render(cx)
}

pub fn c11_order() -> Outcome {
    let theme_of = |register: fn(&mut Builder)| {
        let mut builder = Builder::new();
        register(&mut builder);
        let registry = builder.build();
        registry.cx().create(Window::new("w")).theme
    };
    let first = theme_of(|builder| {
        mod_theme::register(builder);
        register_light(builder);
    });
    let second = theme_of(|builder| {
        register_light(builder);
        mod_theme::register(builder);
    });
    ensure(
        first == Theme::Light && second == Theme::Dark,
        format!("dark then light gives {first:?}, light then dark gives {second:?}"),
    )?;

    let logger_first = render_with(|builder| {
        mod_logger::register(builder, None);
        mod_statusbar::register(builder, None);
    });
    let statusbar_first = render_with(|builder| {
        mod_statusbar::register(builder, None);
        mod_logger::register(builder, None);
    });
    ensure(
        logger_first == "w 800x600 light resizes=0 status[]" && statusbar_first == "w 800x600 light status[] resizes=0",
        format!("logger then statusbar renders `{logger_first}`, statusbar then logger `{statusbar_first}`"),
    )?;

    // The same `(parent, child)` pair from two places: the registration function of the mod
    // crate, which is `track_caller` and so stands for the line that calls it, and this file.
    let ours = source_path("app", "checks.rs");
    let mut called_at = 0;
    let duplicate = caught(|| {
        let mut builder = Builder::new();
        called_at = line!() + 1;
        mod_logger::register(&mut builder, None);
        register_second_logger(&mut builder);
    });
    let duplicate = match duplicate {
        Ok(()) => return Err("attaching a second Logger to Window was accepted".to_string()),
        Err(caught) => caught,
    };
    let expected = format!("di: `mod_logger::Logger` is already attached to `editor_core::Window`: first at {ours}:");
    ensure(
        duplicate.message.starts_with(&expected),
        format!("the second registration panicked with `{}`", duplicate.message),
    )?;
    let named = lines_named(&duplicate.message, &ours);
    ensure(
        named.len() == 2 && named[0] == called_at && named[1] != called_at,
        format!("expected line {called_at} and a second place in {ours}: `{}`", duplicate.message),
    )?;
    ensure(
        duplicate.raised_at.starts_with(&format!("{ours}:{}:", named[1])),
        format!("the panic is reported at `{}`, not at the second place", duplicate.raised_at),
    )?;
    ensure(
        duplicate.message.ends_with("so every mod attaches a type of its own"),
        format!("the message does not say what to do: `{}`", duplicate.message),
    )?;
    // The registration function of a mod crate run twice is the same mistake, made by the main
    // crate: its two calls are what the message names.
    let mut first_call = 0;
    let twice = caught(|| {
        let mut builder = Builder::new();
        first_call = line!() + 1;
        mod_logger::register(&mut builder, None);
        mod_logger::register(&mut builder, None);
    });
    let twice = match twice {
        Ok(()) => return Err("mod_logger::register was accepted twice".to_string()),
        Err(caught) => caught,
    };
    ensure(
        lines_named(&twice.message, &ours) == [first_call, first_call + 1]
            && twice.raised_at.starts_with(&format!("{ours}:{}:", first_call + 1)),
        format!("the second run of mod_logger::register panicked with `{}` at {}", twice.message, twice.raised_at),
    )?;
    // A registration function without `track_caller` run twice is one place twice. The message
    // says so instead of naming it as two.
    let same_place = caught(|| {
        let mut builder = Builder::new();
        register_second_logger(&mut builder);
        register_second_logger(&mut builder);
    });
    let same_place = match same_place {
        Ok(()) => return Err("a registration function was accepted twice".to_string()),
        Err(caught) => caught,
    };
    ensure(
        same_place.message.contains("by this same call, at ")
            && same_place.message.contains("the registration function around it was run twice")
            && lines_named(&same_place.message, &ours).len() == 1,
        format!("a registration function run twice panicked with `{}`", same_place.message),
    )?;

    let mut builder = Builder::new();
    for step in [1, 10, 100] {
        builder.attach(move |_, window: &mut Window| window.size.0 += step);
    }
    let registry = builder.build();
    let width = registry.cx().create(Window::new("w")).size.0;
    ensure(width == 911, format!("three patches from one loop gave a width of {width}"))?;
    Ok(vec![
        format!(
            "two mods set `theme`: registered dark then light -> {first:?}; light then dark -> {second:?}: the later \
             registration runs later"
        ),
        format!(
            "two mods hook `Render`: logger then statusbar -> `{logger_first}`; statusbar then logger -> `{statusbar_first}`"
        ),
        format!("a second Logger for Window, attached by this file, is rejected: `{}`", duplicate.message),
        format!(
            "  line {called_at} is this file's call of `mod_logger::register`, which is `#[track_caller]`; the panic \
             itself is reported at {}, the second `attach`, not inside di",
            duplicate.raised_at
        ),
        format!("`mod_logger::register` run twice names its two calls: `{}`", twice.message),
        format!("a registration function without `#[track_caller]` run twice is one place: `{}`", same_place.message),
        format!(
            "three pure patches registered by one loop are accepted and all run: the width is 800 + 1 + 10 + 100 = {width}"
        ),
    ])
}

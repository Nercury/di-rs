//! The main crate of the editor scenario for the `attach-lean-erased` research build (see the `di`
//! crate docs for the design).
//!
//! It is the only crate that names every mod: it runs each mod crate's `register` function in the
//! order theme, logger, statusbar, clock, freezes the registry, opens the window `main`, renders,
//! resizes twice, renders again and drops the window. Then it prints one line per check,
//! `PASS c<N> <name>` or `FAIL c<N> <name>: <why>`, each followed by indented evidence, and exits
//! with status 1 if any check failed.
//!
//! Commands, from the workspace root:
//!
//! - `cargo +stable run -p app`: the scenario and the checks c1 to c11.
//! - `cargo +stable run -p app --bin must-not-compile`: uses of `di` that the compiler rejects,
//!   each paired with a control that compiles, with the compiler's output.
//!
//! The checks count allocations with the counting allocator in the library of the `measure`
//! crate. That library is what holds the build's `unsafe` code; this crate takes it without the
//! feature that gives the measurement binaries their dependencies on the scenario crates.

#![forbid(unsafe_code)]

use std::cell::Cell;
use std::fmt::Display;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::process::{Command, ExitCode};
use std::rc::Rc;

use core::{Log, Theme, Window};
use di::{Builder, Registry, Scope};
use measure::alloc::{Counting, count};
use mod_clock::Clock;
use mod_logger::Logger;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// What a check found: evidence lines when it passed, the reason when it failed.
type Outcome = Result<Vec<String>, String>;

fn ensure(condition: bool, why: impl Display) -> Result<(), String> {
    if condition { Ok(()) } else { Err(why.to_string()) }
}

/// Runs each mod crate's registration in the scenario's order. `log` is the logger's sink and the
/// drop recorder of the status bar and the clock.
fn register_all(builder: &mut Builder, log: &Log) {
    mod_theme::register(builder);
    mod_logger::register(builder, Some(log.clone()));
    mod_statusbar::register(builder, Some(log.clone()));
    mod_clock::register(builder, Some(log.clone()));
}

fn full_registry(log: &Log) -> Registry {
    let mut builder = Builder::new();
    register_all(&mut builder, log);
    builder.build()
}

/// What the scenario run produced.
struct Scenario {
    first_render: String,
    second_render: String,
    /// The log after the window was dropped.
    log: Vec<String>,
    /// Whether the status bar in the window's scope had a `Clock` child.
    status_bar_has_clock: bool,
}

fn run_scenario() -> Scenario {
    let log = Log::new();
    let registry = full_registry(&log);

    let mut window = core::open_window(registry.cx(), "main");
    window.log_drop(log.clone());
    let first_render = window.render();
    window.resize(1024, 768);
    window.resize(640, 480);
    let second_render = window.render();
    let status_bar_has_clock = mod_statusbar::of(&window).is_some_and(|bar| bar.child::<Clock>().is_some());
    drop(window);

    Scenario { first_render, second_render, log: log.take(), status_bar_has_clock }
}

/// Runs `f` with the default panic message silenced and returns the panic's message if it panicked.
fn panic_message<R>(f: impl FnOnce() -> R) -> Result<R, String> {
    let hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let result = panic::catch_unwind(AssertUnwindSafe(f));
    panic::set_hook(hook);
    result.map_err(|payload| match payload.downcast::<String>() {
        Ok(message) => *message,
        Err(payload) => payload.downcast::<&str>().map(|message| message.to_string()).unwrap_or_default(),
    })
}

/// Runs `cargo tree --edges normal -p <package>` with `prefix` as its `--prefix`, limited to
/// `depth` levels, and returns the lines below the package itself.
fn cargo_tree(package: &str, prefix: &str, depth: &str) -> Result<Vec<String>, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let output = Command::new(cargo)
        .args(["tree", "--offline", "--edges", "normal", "--prefix", prefix, "--depth", depth, "-p", package])
        .current_dir(workspace)
        .output()
        .map_err(|error| format!("cargo tree did not start: {error}"))?;
    if !output.status.success() {
        return Err(format!("cargo tree -p {package} failed: {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).lines().skip(1).map(str::to_string).collect())
}

/// The names of the workspace crates `package` depends on directly.
fn direct_dependencies(package: &str) -> Result<Vec<String>, String> {
    // Every line is `<name> v<version> (<path>)`.
    let lines = cargo_tree(package, "none", "1")?;
    let mut names: Vec<String> =
        lines.iter().filter_map(|line| line.split_whitespace().next()).map(str::to_string).collect();
    names.sort();
    Ok(names)
}

fn c1_decoupling() -> Outcome {
    let expected: [(&str, &[&str]); 9] = [
        ("di", &[]),
        ("core", &["di"]),
        ("mod-theme", &["core", "di"]),
        ("mod-logger", &["core", "di"]),
        ("mod-statusbar", &["core", "di"]),
        ("mod-clock", &["core", "di", "mod-statusbar"]),
        ("app", &["core", "di", "measure", "mod-clock", "mod-logger", "mod-statusbar", "mod-theme"]),
        ("measure", &["core", "di", "mod-clock", "mod-logger", "mod-statusbar", "mod-theme"]),
        ("sketch-threads", &[]),
    ];
    let mut evidence =
        vec!["direct dependencies according to `cargo tree --edges normal --depth 1 -p <crate>`:".to_string()];
    for (package, dependencies) in expected {
        let found = direct_dependencies(package)?;
        ensure(found == dependencies, format!("{package} depends on {found:?}, expected {dependencies:?}"))?;
        let found = if found.is_empty() { "(nothing)".to_string() } else { found.join(", ") };
        evidence.push(format!("  {package} -> {found}"));
    }
    // In app's own tree, `measure` is the library alone: nothing may hang below it. With
    // `--prefix depth` every line starts with its depth.
    let tree = cargo_tree("app", "depth", "2")?;
    let below_measure = tree.iter().skip_while(|line| !line.starts_with("1measure ")).nth(1);
    ensure(
        tree.iter().any(|line| line.starts_with("1measure "))
            && below_measure.is_none_or(|line| !line.starts_with('2')),
        format!("in app's tree, measure brings dependencies: {below_measure:?}"),
    )?;
    for line in [
        "core names no mod; every mod names core; clock names statusbar and not the reverse",
        "only app and the measurement binaries name all mods; app uses the library of measure (the counting",
        "  allocator), which in app's tree has no dependencies: the binaries get theirs through a feature",
        "registration is one `pub fn register(&mut di::Builder, ..)` per mod crate, called by app",
    ] {
        evidence.push(line.to_string());
    }
    Ok(evidence)
}

fn c2_patch() -> Outcome {
    let (_, probe) = count(|| Box::new(0u64));
    ensure(probe.allocs == 1, "the counting allocator is not active")?;

    let mut builder = Builder::new();
    mod_theme::register(&mut builder);
    let registry = builder.build();

    let without = Window::new("w").render();
    let window = Window::new("w");
    let (window, create) = count(|| registry.create(window));
    let with = window.render();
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

fn c3_live_state(scenario: &Scenario) -> Outcome {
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
    Ok(vec![
        format!("first render:  `{}`", scenario.first_render),
        format!("second render: `{}`", scenario.second_render),
    ])
}

fn c4_nested(scenario: &Scenario) -> Outcome {
    ensure(scenario.first_render.contains("status[clock]"), "the clock's segment is not in the rendering")?;
    ensure(scenario.status_bar_has_clock, "the status bar in the window's scope has no Clock child")?;
    Ok(vec![
        "mod-statusbar's constructor calls `cx.create(StatusBar::new(..))`, so mod-clock's constructor ran on it:"
            .to_string(),
        "  the rendering shows `status[clock]`, and the status bar's own scope holds a `Clock`".to_string(),
    ])
}

fn c5_dying(scenario: &Scenario) -> Outcome {
    let expected = ["clock dropped", "statusbar dropped", "logger: closed after 2 resizes", "window dropped"];
    ensure(scenario.log == expected, format!("after the drop the log is {:?}", scenario.log))?;
    Ok(vec![format!("the log after `drop(window)`, in order: {:?}", scenario.log)])
}

/// A parent type that no mod is registered for.
struct Unmodded(#[allow(dead_code)] u64);

fn c6_unused_costs_nothing() -> Outcome {
    let registry = full_registry(&Log::new());
    let (scope, create) = count(|| registry.create(Unmodded(7)));
    let children = scope.child_count();
    let ((), dropped) = count(|| drop(scope));
    ensure(
        create.allocs + create.reallocs == 0,
        format!("create made {} allocator calls", create.allocs + create.reallocs),
    )?;
    ensure(dropped.frees == 0 && children == 0, "the scope of an unmodded type held something")?;
    Ok(vec![
        "with all four mods registered, create+drop of a type without mods: 0 allocator calls".to_string(),
        format!(
            "what it still costs: one TypeId lookup that misses (timed by `measure`, m0), and a scope {} bytes larger than the parent ({} vs {})",
            size_of::<Scope<Unmodded>>() - size_of::<Unmodded>(),
            size_of::<Scope<Unmodded>>(),
            size_of::<Unmodded>()
        ),
    ])
}

/// Counts its constructions and reports its drop.
struct Noisy {
    name: &'static str,
    log: Log,
}

impl Noisy {
    fn new(name: &'static str, log: &Log, made: &Cell<u32>) -> Noisy {
        made.set(made.get() + 1);
        Noisy { name, log: log.clone() }
    }
}

impl Drop for Noisy {
    fn drop(&mut self) {
        self.log.push(format!("{} dropped", self.name));
    }
}

struct Fragile(#[allow(dead_code)] Noisy);

fn c7_panic_safety() -> Outcome {
    let log = Log::new();
    let made = Rc::new(Cell::new(0));
    let fail = Rc::new(Cell::new(true));

    let mut builder = Builder::new();
    builder.attach({
        let (log, made) = (log.clone(), made.clone());
        move |_, _: &mut Fragile| Noisy::new("first", &log, &made)
    });
    builder.attach({
        let (log, made) = (log.clone(), made.clone());
        move |_, _: &mut Fragile| Noisy::new("second", &log, &made)
    });
    builder.attach({
        let (log, made, fail) = (log.clone(), made.clone(), fail.clone());
        move |_, _: &mut Fragile| {
            if fail.get() {
                panic!("the third constructor failed");
            }
            Noisy::new("third", &log, &made)
        }
    });
    builder.attach({
        let (log, made) = (log.clone(), made.clone());
        move |_, _: &mut Fragile| Noisy::new("fourth", &log, &made)
    });
    let registry = builder.build();

    let failed = panic_message(|| registry.create(Fragile(Noisy::new("parent", &log, &made))));
    let message = match failed {
        Ok(_) => return Err("create returned although a constructor panicked".to_string()),
        Err(message) => message,
    };
    let after_panic = log.take();
    ensure(
        after_panic == ["second dropped", "first dropped", "parent dropped"],
        format!("after the panic the log is {after_panic:?}"),
    )?;
    ensure(made.get() == 3, format!("{} values were made, {} dropped", made.get(), after_panic.len()))?;

    fail.set(false);
    let scope = registry.create(Fragile(Noisy::new("parent", &log, &made)));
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
        format!("the same registry then creates a full scope; its drops: {after_success:?}"),
    ])
}

struct Dialog;
struct Folder {
    depth: u32,
}
struct Ouroboros(#[allow(dead_code)] Noisy);

fn c8_reentrancy() -> Outcome {
    let log = Log::new();
    let made = Rc::new(Cell::new(0));
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    // A mod of Dialog that opens a window while the dialog is being built.
    builder.attach(|cx, _: &mut Dialog| core::open_window(cx, "inner"));
    // A mod of Folder that creates a Folder: a recursion that ends.
    builder.attach(|cx, folder: &mut Folder| (folder.depth > 0).then(|| cx.create(Folder { depth: folder.depth - 1 })));
    // A mod of Ouroboros that always creates an Ouroboros: a cycle.
    builder.attach({
        let (log, made) = (log.clone(), made.clone());
        move |cx, _: &mut Ouroboros| cx.create(Ouroboros(Noisy::new("ouroboros", &log, &made)))
    });
    let registry = builder.build();

    let dialog = registry.create(Dialog);
    let inner = dialog.child::<Scope<Window>>().ok_or("the dialog has no window child")?;
    let inner_render = inner.render();
    ensure(
        inner_render == "inner 800x600 dark resizes=0 status[clock]",
        format!("the window opened by a mod renders `{inner_render}`"),
    )?;
    drop(dialog);
    log.take();

    let mut folders = 1;
    let root = registry.create(Folder { depth: 5 });
    let mut folder = &root;
    while let Some(Some(child)) = folder.child::<Option<Scope<Folder>>>() {
        folders += 1;
        folder = child;
    }
    ensure(folders == 6, format!("the folder recursion created {folders} folders"))?;

    let cycle = panic_message(|| registry.create(Ouroboros(Noisy::new("ouroboros", &log, &made))));
    let message = match cycle {
        Ok(_) => return Err("a constructor cycle returned".to_string()),
        Err(message) => message,
    };
    let dropped = log.take().len() as u32;
    ensure(message.starts_with("di:"), format!("the cycle ended with an unexpected panic: `{message}`"))?;
    ensure(made.get() == dropped, format!("the cycle made {} values and dropped {dropped}", made.get()))?;
    ensure(registry.create(Folder { depth: 1 }).child_count() == 1, "the registry is not usable after the cycle")?;
    Ok(vec![
        format!(
            "a mod of Dialog calls `core::open_window(cx, ..)`: the dialog's scope holds a window that renders `{inner_render}`"
        ),
        format!("a mod of Folder that creates a Folder while depth > 0: {folders} nested folders, the recursion ends"),
        format!("a mod of X that always creates an X: create panics with `{message}`"),
        format!(
            "  {} values were made on the way down and {dropped} dropped by the unwind; the registry still works",
            made.get()
        ),
    ])
}

fn c9_access() -> Outcome {
    let log = Log::new();
    let registry = full_registry(&log);
    let mut window = core::open_window(registry.cx(), "main");
    window.log_drop(log.clone());

    // Read and mutate the window through the scope.
    ensure(window.title == "main" && window.size == (800, 600), "the window is not readable through the scope")?;
    window.title.push('!');
    window.resize(320, 200);
    let render = window.render();
    ensure(
        render == "main! 320x200 dark resizes=1 status[clock]",
        format!("after a title change and a resize the window renders `{render}`"),
    )?;

    // Reach children by type.
    let resizes = window.child::<Logger>().map(Logger::resizes);
    ensure(resizes == Some(1), format!("child::<Logger>() reports {resizes:?} resizes"))?;
    let segments = mod_statusbar::of(&window).map(|bar| bar.segments.clone());
    ensure(
        segments.as_deref() == Some(&["clock".to_string()][..]),
        format!("the status bar child has segments {segments:?}"),
    )?;
    ensure(window.child_mut::<Logger>().is_some(), "child_mut::<Logger>() found nothing")?;
    ensure(window.child::<Clock>().is_none(), "the clock belongs to the status bar's scope, not the window's")?;
    let children = window.child_count();
    ensure(children == 2, format!("the window's scope holds {children} children"))?;

    // Take the window back out.
    let window: Window = window.into_parent();
    let after_take = log.take();
    ensure(
        after_take == ["clock dropped", "statusbar dropped", "logger: closed after 1 resizes"],
        format!("after into_parent the log is {after_take:?}"),
    )?;
    let orphan_render = window.render();
    ensure(orphan_render == "main! 320x200 dark resizes=1", format!("the window taken out renders `{orphan_render}`"))?;
    drop(window);
    ensure(log.take() == ["window dropped"], "the window taken out did not drop last")?;
    Ok(vec![
        "the scope dereferences to the window: fields and methods read and write through it".to_string(),
        format!(
            "by type: `child::<Logger>()` -> {resizes:?} resizes, `mod_statusbar::of(&window)` -> segments {:?}; {children} children",
            segments.unwrap_or_default()
        ),
        format!("`into_parent()` drops the children first ({after_take:?}) and returns the window"),
        format!(
            "  the window keeps the mods' patches: it renders `{orphan_render}`: the logger's hooks still share their counter,"
        ),
        "  and the status bar's hook holds a Weak and has nothing left to show".to_string(),
    ])
}

fn c10_forbidden() -> Outcome {
    // Spelled in two parts so that this file passes its own scan.
    let keyword = concat!("un", "safe");
    let attribute = format!("#![forbid({keyword}_code)]");
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut evidence = Vec::new();
    for package in ["di", "core", "mod-theme", "mod-logger", "mod-statusbar", "mod-clock", "app", "sketch-threads"] {
        let mut files = Vec::new();
        collect_sources(&workspace.join(package).join("src"), &mut files)?;
        let mut roots = 0;
        for (path, text) in &files {
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            let is_root =
                name == "lib.rs" || name == "main.rs" || path.parent().is_some_and(|dir| dir.ends_with("bin"));
            if is_root {
                roots += 1;
                ensure(text.contains(&attribute), format!("{} lacks {attribute}", path.display()))?;
            }
            let uses = text
                .lines()
                .map(str::trim)
                .filter(|line| !line.starts_with("//") && *line != attribute && line.contains(keyword))
                .count();
            ensure(uses == 0, format!("{} has {uses} code lines with `{keyword}`", path.display()))?;
        }
        evidence.push(format!(
            "{package}: {} source file(s), {roots} crate root(s) with `{attribute}`, no other use of the keyword",
            files.len()
        ));
    }
    Ok(evidence)
}

fn collect_sources(dir: &Path, files: &mut Vec<(std::path::PathBuf, String)>) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|error| format!("{}: {error}", dir.display()))? {
        let path = entry.map_err(|error| error.to_string())?.path();
        if path.is_dir() {
            collect_sources(&path, files)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let text = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
            files.push((path, text));
        }
    }
    Ok(())
}

/// A second mod that patches the field `mod-theme` patches.
fn register_light(builder: &mut Builder) {
    builder.attach(|_, window: &mut Window| window.theme = Theme::Light);
}

fn c11_order() -> Outcome {
    let mut dark_then_light = Builder::new();
    mod_theme::register(&mut dark_then_light);
    register_light(&mut dark_then_light);
    let first = dark_then_light.build().create(Window::new("w")).theme;

    let mut light_then_dark = Builder::new();
    register_light(&mut light_then_dark);
    mod_theme::register(&mut light_then_dark);
    let second = light_then_dark.build().create(Window::new("w")).theme;

    ensure(
        first == Theme::Light && second == Theme::Dark,
        format!("dark then light gives {first:?}, light then dark gives {second:?}"),
    )?;

    let twice = panic_message(|| {
        let mut builder = Builder::new();
        mod_theme::register(&mut builder);
        mod_theme::register(&mut builder);
    });
    let message = match twice {
        Ok(()) => return Err("registering mod-theme twice was accepted".to_string()),
        Err(message) => message,
    };
    ensure(message.contains("already registered"), format!("registering twice panicked with `{message}`"))?;
    Ok(vec![
        format!(
            "two mods set `theme`: registered dark then light -> {first:?}; light then dark -> {second:?}: the later registration runs later"
        ),
        format!("the same registration run twice is rejected when it is registered: `{message}`"),
    ])
}

fn main() -> ExitCode {
    let scenario = run_scenario();
    println!("{}", scenario.first_render);
    println!("{}", scenario.second_render);
    for line in &scenario.log {
        println!("{line}");
    }
    println!();

    let checks: [(&str, &str, Outcome); 11] = [
        ("c1", "decoupling", c1_decoupling()),
        ("c2", "patch", c2_patch()),
        ("c3", "live state", c3_live_state(&scenario)),
        ("c4", "nested", c4_nested(&scenario)),
        ("c5", "dying", c5_dying(&scenario)),
        ("c6", "unused costs nothing", c6_unused_costs_nothing()),
        ("c7", "panic safety", c7_panic_safety()),
        ("c8", "re-entrancy", c8_reentrancy()),
        ("c9", "access", c9_access()),
        ("c10", concat!("no un", "safe"), c10_forbidden()),
        ("c11", "order", c11_order()),
    ];
    let mut failures = 0;
    for (id, name, outcome) in checks {
        match outcome {
            Ok(evidence) => {
                println!("PASS {id} {name}");
                for line in evidence {
                    println!("    {line}");
                }
            }
            Err(why) => {
                failures += 1;
                println!("FAIL {id} {name}: {why}");
            }
        }
    }
    if failures == 0 {
        ExitCode::SUCCESS
    } else {
        println!("{failures} check(s) failed");
        ExitCode::FAILURE
    }
}

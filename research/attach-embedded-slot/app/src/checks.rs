//! The eleven checks every candidate build of this step has to pass.

use std::cell::RefCell;
use std::mem::size_of;
use std::rc::Rc;

use di::{Hosted, Registry, Slot};
use editor_core::probe::Sink;
use editor_core::{Theme, Window, WindowMod, open_window};
use mod_clock::Clock;
use mod_logger::Logger;
use mod_statusbar::StatusBar;

use crate::Scenario;
use crate::support::{Outcome, cargo_tree, ensure, lines, panic_message, register_all};

/// Each package of the scenario and the packages it depends on directly.
const DEPENDENCIES: [(&str, &[&str]); 7] = [
    ("di", &[]),
    ("core", &["di"]),
    ("mod-theme", &["core", "di"]),
    ("mod-logger", &["core", "di"]),
    ("mod-statusbar", &["core", "di"]),
    ("mod-clock", &["core", "di", "mod-statusbar"]),
    ("app", &["core", "di", "mod-clock", "mod-logger", "mod-statusbar", "mod-theme"]),
];

/// Core depends on no mod, mods depend on core, the clock on the status bar, and only the app
/// names them all. Asked of `cargo tree`, package by package.
pub fn c1_decoupling() -> Outcome {
    for (package, expected) in DEPENDENCIES {
        let tree = cargo_tree(&[
            "--package",
            package,
            "--edges",
            "normal",
            "--depth",
            "1",
            "--prefix",
            "none",
            "--format",
            "{p}",
        ])?;
        // The first line is the package itself; each further line starts with a dependency's name.
        let mut found: Vec<&str> = tree.lines().skip(1).filter_map(|line| line.split_whitespace().next()).collect();
        found.sort_unstable();
        found.dedup();
        ensure!(found == expected, "{package} depends on {found:?}, not on {expected:?}");
    }
    Ok(())
}

/// The theme mod changes what a window renders and leaves nothing in the window's slot. That it
/// allocates nothing is counted by `measure` (m1), which exits with 1 otherwise.
pub fn c2_patch(scenario: &Scenario) -> Outcome {
    let unmodded = open_window(&Registry::new(), "w");
    ensure!(unmodded.render() == "[w] 800x600 light", "a window without mods renders {:?}", unmodded.render());

    let mut registry = Registry::new();
    mod_theme::register(&mut registry);
    let themed = open_window(&registry, "w");
    ensure!(themed.render() == "[w] 800x600 dark", "with the theme mod a window renders {:?}", themed.render());
    ensure!(themed.theme == Theme::Dark, "the theme field is {:?}", themed.theme);
    ensure!(themed.mod_count() == 0, "the theme mod left {} value(s) in the slot", themed.mod_count());

    for render in [&scenario.first, &scenario.second] {
        ensure!(render.contains(" dark"), "the scenario rendered {render:?}");
    }
    println!("  note c2: the slot stays empty; the allocation count (0) is `RESULT m1` of measure");
    Ok(())
}

/// Rendering shows the logger's count as it is at that moment.
pub fn c3_live_state(scenario: &Scenario) -> Outcome {
    ensure!(scenario.first.contains("resizes=0"), "the first render is {:?}", scenario.first);
    ensure!(scenario.second.contains("resizes=2"), "the second render is {:?}", scenario.second);
    ensure!(
        scenario.first.contains("[main] 800x600") && scenario.second.contains("640x480"),
        "the renders are {:?} and {:?}",
        scenario.first,
        scenario.second
    );
    Ok(())
}

/// The clock's segment reaches the window's rendering through the status bar, which a mod built
/// through the registry.
pub fn c4_nested(scenario: &Scenario) -> Outcome {
    for render in [&scenario.first, &scenario.second] {
        ensure!(render.contains("status[clock]"), "the scenario rendered {render:?}");
    }

    let sink = Sink::default();
    let mut registry = Registry::new();
    register_all(&mut registry, &sink);
    let window = open_window(&registry, "w");
    let Some(bar) = window.get_mod::<StatusBar>() else {
        return Err("no StatusBar rides in the window".into());
    };
    ensure!(bar.segments == ["clock"], "the status bar's segments are {:?}", bar.segments);
    ensure!(bar.mods().get::<Clock>().is_some(), "no Clock rides in the status bar");

    // Each half alone: a status bar nobody modded, and a clock mod whose parent type is never built.
    let mut bar_only = Registry::new();
    mod_statusbar::register(&mut bar_only, None);
    let render = open_window(&bar_only, "w").render();
    ensure!(render == "[w] 800x600 light status[]", "with the status bar alone a window renders {render:?}");
    let mut clock_only = Registry::new();
    mod_clock::register(&mut clock_only, None);
    let render = open_window(&clock_only, "w").render();
    ensure!(render == "[w] 800x600 light", "with the clock alone a window renders {render:?}");
    Ok(())
}

/// Dropping the window drops the clock, the status bar, the logger and then the window itself.
pub fn c5_dying(scenario: &Scenario) -> Outcome {
    let expected = ["clock dropped", "statusbar dropped", "logger: closed after 2 resizes", "window dropped"];
    ensure!(scenario.after_drop == expected, "after the drop the sink holds {:?}", scenario.after_drop);
    Ok(())
}

/// A parent type nobody registered a mod for.
struct Lone(u32);

/// A parent without mods gets an empty slot: one null wide pointer in the parent, nothing on the
/// heap. What it still costs is one lookup of its type in the registry per build. `measure`
/// counts the allocations (m0) and exits with 1 if there is one.
pub fn c6_unused() -> Outcome {
    let sink = Sink::default();
    let mut registry = Registry::new();
    register_all(&mut registry, &sink);

    let lone = registry.host(Lone(7));
    ensure!(lone.mods().is_empty(), "a parent type without mods got {} value(s)", lone.mods().len());
    ensure!(lone.0 == 7, "the parent's value changed to {}", lone.0);
    ensure!(size_of::<Slot>() == 2 * size_of::<usize>(), "a slot takes {} bytes", size_of::<Slot>());

    // The same for a window, when the registry only holds a mod of another parent type.
    let mut clock_only = Registry::new();
    mod_clock::register(&mut clock_only, None);
    let window = open_window(&clock_only, "w");
    ensure!(window.mod_count() == 0, "a window without window mods got {} value(s)", window.mod_count());
    println!("  note c6: the slot stays empty; the allocation count (0) and the time are `RESULT m0` of measure");
    Ok(())
}

/// A mod constructor panics after the logger, the status bar and the clock were built: they are
/// dropped last built first, then the window; nothing stays alive; the registry works afterwards.
pub fn c7_panic_safety() -> Outcome {
    let sink = Sink::default();
    let mut registry = Registry::new();
    // Registered first, so that the window reports its own drop even though it never leaves `open_window`.
    let note = sink.clone();
    registry.patch(move |_, window: &mut Window| window.observe_drop(&note));
    mod_logger::register(&mut registry, Some(sink.clone()));
    mod_statusbar::register(&mut registry, Some(sink.clone()));
    mod_clock::register(&mut registry, Some(sink.clone()));
    registry.patch(|_, window: &mut Window| {
        if window.title == "boom" {
            panic!("the bomb mod went off");
        }
    });

    // Every live window, logger, status bar and clock holds one handle to the sink.
    let handles = Rc::strong_count(&sink);
    let message = panic_message(|| drop(open_window(&registry, "boom")));
    ensure!(message.as_deref() == Some("the bomb mod went off"), "the build ended with {message:?}");
    let expected = ["clock dropped", "statusbar dropped", "logger: closed after 0 resizes", "window dropped"];
    ensure!(lines(&sink) == expected, "after the panic the sink holds {:?}", lines(&sink));
    let alive = Rc::strong_count(&sink) - handles;
    ensure!(alive == 0, "{alive} value(s) built before the panic are still alive");

    sink.borrow_mut().clear();
    let window = open_window(&registry, "fine");
    let alive = Rc::strong_count(&sink) - handles;
    ensure!(alive == 4, "{alive} values are alive in a window built after the panic, expected 4");
    ensure!(
        window.render() == "[fine] 800x600 light resizes=0 status[clock]",
        "after the panic the registry builds a window that renders {:?}",
        window.render()
    );
    drop(window);
    ensure!(lines(&sink) == expected, "dropping the later window left {:?}", lines(&sink));
    Ok(())
}

/// A mod of `Window` that owns another window.
struct Palette(Option<Window>);

impl WindowMod for Palette {
    fn render(&self, _window: &Window, out: &mut String) {
        if let Some(child) = &self.0 {
            out.push_str(" palette{");
            out.push_str(&child.render());
            out.push('}');
        }
    }
}

/// A parent type whose mod builds the same parent type again, every time.
struct Loop;

/// A mod constructor builds another parent through the registry while its own parent is being
/// built. A constructor cycle panics once 128 builds are nested, instead of overflowing the stack.
pub fn c8_reentrancy() -> Outcome {
    let sink = Sink::default();
    let mut registry = Registry::new();
    register_all(&mut registry, &sink);
    registry.attach(|registry, window: &mut Window| {
        Palette((window.title == "main").then(|| open_window(registry, "palette")))
    });
    let render = open_window(&registry, "main").render();
    let expected =
        "[main] 800x600 dark resizes=0 status[clock] palette{[palette] 800x600 dark resizes=0 status[clock]}";
    ensure!(render == expected, "a window whose mod opened a window renders {render:?}");

    // Where the stack is each time the looping constructor runs.
    let stack = Rc::new(RefCell::new(Vec::new()));
    let marks = stack.clone();
    registry.attach(move |registry, _: &mut Hosted<Loop>| {
        let mark = 0_u8;
        marks.borrow_mut().push(std::ptr::from_ref(&mark).addr());
        registry.host(Loop)
    });
    for attempt in 1..=2 {
        stack.borrow_mut().clear();
        let message = panic_message(|| drop(registry.host(Loop)));
        let Some(message) = message else {
            return Err("a constructor cycle came to an end".into());
        };
        ensure!(message.contains("128 builds are nested"), "attempt {attempt}: the cycle panicked with {message:?}");
        let depth = stack.borrow().len();
        ensure!(depth == 128, "attempt {attempt}: the looping constructor ran {depth} times before the panic");
    }
    let stack = stack.borrow();
    println!(
        "  note c8: 128 nested builds used {} bytes of stack each in this build profile",
        (stack[0] - stack[127]) / 127
    );

    let render = open_window(&registry, "after").render();
    ensure!(render.starts_with("[after] 800x600 dark resizes=0"), "after the cycle a window renders {render:?}");
    Ok(())
}

/// What the holder of a window can do: it holds the `Window` itself.
pub fn c9_access() -> Outcome {
    let sink = Sink::default();
    let mut registry = Registry::new();
    register_all(&mut registry, &sink);
    let mut window = open_window(&registry, "main");
    window.observe_drop(&sink);

    // Read and mutate the window: its fields and methods, with no handle in between.
    window.title.push('*');
    window.resize(10, 20);
    ensure!(window.size == (10, 20) && window.theme == Theme::Dark, "the window's fields are off");
    ensure!(window.render() == "[main*] 10x20 dark resizes=1 status[clock]", "it renders {:?}", window.render());

    // Reach a mod's value by type, also a mod of a mod.
    ensure!(window.get_mod::<Logger>().map(Logger::resizes) == Some(1), "the logger is not reachable by type");
    let Some(bar) = window.get_mod_mut::<StatusBar>() else {
        return Err("the status bar is not reachable by type".into());
    };
    bar.segments.push("ln 1".to_owned());
    ensure!(bar.mods().get::<Clock>().map(|clock| clock.ticks) == Some(0), "the clock is not reachable by type");
    ensure!(window.render().ends_with("status[clock,ln 1]"), "it renders {:?}", window.render());
    // `window.get_mod::<Clock>()` does not compile: a `Clock` is not a `WindowMod`, so it cannot
    // be in a window's slot.

    // Take the window back out: the mods are dropped first, and what is left is the window.
    window.strip();
    let expected = ["clock dropped", "statusbar dropped", "logger: closed after 1 resizes"];
    ensure!(lines(&sink) == expected, "stripping the window left {:?}", lines(&sink));
    ensure!(window.render() == "[main*] 10x20 dark", "a stripped window renders {:?}", window.render());
    window.resize(30, 40);
    drop(window);
    ensure!(lines(&sink).last().map(String::as_str) == Some("window dropped"), "the window's own drop is missing");
    Ok(())
}

/// The crate roots of the library, the base crate, the mods and the app, as compiled.
const CRATE_ROOTS: [(&str, &str); 7] = [
    ("di", include_str!("../../di/src/lib.rs")),
    ("core", include_str!("../../core/src/lib.rs")),
    ("mod-theme", include_str!("../../mod-theme/src/lib.rs")),
    ("mod-logger", include_str!("../../mod-logger/src/lib.rs")),
    ("mod-statusbar", include_str!("../../mod-statusbar/src/lib.rs")),
    ("mod-clock", include_str!("../../mod-clock/src/lib.rs")),
    ("app", include_str!("main.rs")),
];

/// Every crate root carries the attribute, and `forbid` cannot be lifted further down: that the
/// build compiles is the rest of the proof.
pub fn c10_no_unsafe() -> Outcome {
    for (name, root) in CRATE_ROOTS {
        let forbids = root.lines().any(|line| line.trim() == "#![forbid(unsafe_code)]");
        ensure!(forbids, "{name} does not forbid unsafe code");
    }
    Ok(())
}

/// The title of a window from a registry filled by `register`.
fn title_after(register: impl FnOnce(&mut Registry)) -> String {
    let mut registry = Registry::new();
    register(&mut registry);
    open_window(&registry, "t").title
}

/// The rendering of a window from a registry filled by `register`.
fn render_after(register: impl FnOnce(&mut Registry)) -> String {
    let mut registry = Registry::new();
    register(&mut registry);
    open_window(&registry, "t").render()
}

/// Patches and contract calls follow registration order. Registering one constructor twice is
/// refused when it is registered.
pub fn c11_order() -> Outcome {
    let a_then_b = title_after(|registry| {
        registry.patch(|_, window: &mut Window| window.title.push_str("+a"));
        registry.patch(|_, window: &mut Window| window.title.push_str("+b"));
    });
    let b_then_a = title_after(|registry| {
        registry.patch(|_, window: &mut Window| window.title.push_str("+b"));
        registry.patch(|_, window: &mut Window| window.title.push_str("+a"));
    });
    ensure!(a_then_b == "t+a+b" && b_then_a == "t+b+a", "two patches gave {a_then_b:?} and {b_then_a:?}");

    let dark_then_light = render_after(|registry| {
        mod_theme::register(registry);
        registry.patch(|_, window: &mut Window| window.theme = Theme::Light);
    });
    let light_then_dark = render_after(|registry| {
        registry.patch(|_, window: &mut Window| window.theme = Theme::Light);
        mod_theme::register(registry);
    });
    ensure!(
        dark_then_light == "[t] 800x600 light" && light_then_dark == "[t] 800x600 dark",
        "two theme patches gave {dark_then_light:?} and {light_then_dark:?}"
    );

    // The parts mods add to the rendering are in registration order too.
    let logger_first = render_after(|registry| {
        mod_logger::register(registry, None);
        mod_statusbar::register(registry, None);
    });
    let bar_first = render_after(|registry| {
        mod_statusbar::register(registry, None);
        mod_logger::register(registry, None);
    });
    ensure!(
        logger_first.ends_with("resizes=0 status[]") && bar_first.ends_with("status[] resizes=0"),
        "two rendering mods gave {logger_first:?} and {bar_first:?}"
    );

    // A patch-only mod and a mod with a value, each registered a second time.
    registered_twice("mod_theme", mod_theme::register)?;
    registered_twice("mod_logger", |registry| mod_logger::register(registry, None))?;

    // Two constructors made by different expressions are two mods, even if they attach the same type.
    let mut registry = Registry::new();
    registry.attach(|_, _: &mut Window| Palette(None));
    registry.attach(|_, _: &mut Window| Palette(None));
    let count = open_window(&registry, "t").mod_count();
    ensure!(count == 2, "two constructors of one type left {count} value(s)");
    Ok(())
}

/// Runs a crate's registration twice on one registry and expects the second run to be refused
/// with a message that names the crate and the parent type.
fn registered_twice(name: &str, register: fn(&mut Registry)) -> Outcome {
    let message = panic_message(|| {
        let mut registry = Registry::new();
        register(&mut registry);
        register(&mut registry);
    });
    let Some(message) = message else {
        return Err(format!("{name} was registered twice without complaint"));
    };
    let names_both = message.contains(name) && message.contains("editor_core::Window");
    ensure!(message.contains("is already registered") && names_both, "{name} twice panicked with {message:?}");
    Ok(())
}

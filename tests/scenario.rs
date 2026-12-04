//! The editor of `examples/editor.rs`, checked: what the example prints, and what its crates do
//! when they are registered in other combinations.
//!
//! The example is compiled into this test as a module, so the scenario exists once.

mod common;

// The example's `main` and the parts of its crates that only it uses are not called from here.
#[allow(dead_code)]
#[path = "../examples/editor.rs"]
mod editor;

use std::any::type_name;

use common::panic_of;
use di::{Builder, Plugin, Registry, Scope};
use editor::editor_core::{Log, Render, Theme, Window, WindowOps, open_window};
use editor::mod_clock::{Clock, ClockPlugin};
use editor::mod_logger::{Logger, LoggerPlugin};
use editor::mod_statusbar::{StatusBar, StatusBarPlugin};
use editor::mod_theme::ThemePlugin;
use editor::{app, mod_statusbar};

fn registry_of(register: impl FnOnce(&mut Builder)) -> Registry {
    let mut builder = Builder::new();
    register(&mut builder);
    builder.build()
}

#[test]
fn the_example_renders_twice_and_drops_in_order() {
    let run = app::run();
    assert_eq!(
        run.first_render,
        "main 800x600 dark resizes=0 status[clock]"
    );
    assert_eq!(
        run.second_render,
        "main 640x480 dark resizes=2 status[clock]"
    );
    // The status bar was attached after the logger, so it goes first, its own child before it;
    // the window goes last.
    assert_eq!(
        run.dropped,
        [
            "clock dropped",
            "statusbar dropped",
            "logger: closed after 2 resizes",
            "window dropped"
        ]
    );
}

#[test]
fn a_window_without_mods_is_plain_and_a_patch_leaves_no_child() {
    let nothing = Builder::new().build();
    let plain = open_window(nothing.cx(), "w");
    assert_eq!(plain.render(nothing.cx()), "w 800x600 light");
    // The scope adds the link to the first child, two pointers, and nothing per mod.
    assert_eq!(
        size_of_val(&plain),
        size_of::<Window>() + 2 * size_of::<usize>()
    );

    let themed = registry_of(|builder| builder.add(ThemePlugin));
    let window = open_window(themed.cx(), "w");
    assert_eq!(window.render(themed.cx()), "w 800x600 dark");
    assert_eq!(Scope::child_count(&window), 0);
}

#[test]
fn the_order_of_the_registrations_is_the_order_of_patches_and_hooks() {
    struct LightPlugin;
    impl Plugin for LightPlugin {
        fn register(self, builder: &mut Builder) {
            builder.attach(|_, window: &mut Window| window.theme = Theme::Light);
        }
    }
    let theme_of = |registry: Registry| open_window(registry.cx(), "w").theme;
    let dark_then_light = registry_of(|builder| {
        builder.add(ThemePlugin);
        builder.add(LightPlugin);
    });
    let light_then_dark = registry_of(|builder| {
        builder.add(LightPlugin);
        builder.add(ThemePlugin);
    });
    assert_eq!(theme_of(dark_then_light), Theme::Light);
    assert_eq!(theme_of(light_then_dark), Theme::Dark);

    let render_of = |registry: Registry| open_window(registry.cx(), "w").render(registry.cx());
    let logger_first = registry_of(|builder| {
        builder.add(LoggerPlugin { sink: None });
        builder.add(StatusBarPlugin { dropped: None });
    });
    let statusbar_first = registry_of(|builder| {
        builder.add(StatusBarPlugin { dropped: None });
        builder.add(LoggerPlugin { sink: None });
    });
    assert_eq!(
        render_of(logger_first),
        "w 800x600 light resizes=0 status[]"
    );
    assert_eq!(
        render_of(statusbar_first),
        "w 800x600 light status[] resizes=0"
    );
}

#[test]
fn a_mod_of_a_mod_needs_the_mod_it_builds_on() {
    // The clock is a mod of the status bar. Without `mod_statusbar` no status bar is ever
    // created, and the clock would never run: its plugin requires the status bar's, and the
    // registry is not built without it.
    let mut builder = Builder::new();
    let line = line!() + 1;
    builder.add(ClockPlugin { dropped: None });
    let (message, _) = panic_of(|| builder.build()).expect("a panic");
    assert!(
        message.contains(&format!(
            "`{}` is required at ",
            type_name::<StatusBarPlugin>()
        )) && message.contains(&format!(" by `{}`", type_name::<ClockPlugin>()))
            && message.ends_with("but it was never added"),
        "{message}"
    );
    // The requirement is reported at the `require` call in the clock's plugin, not where the
    // app added that plugin.
    assert!(
        !message.contains(&format!("{}:{line}:", file!())),
        "{message}"
    );

    // The status bar has two names: its mods register for `StatusBar`, and in the window's
    // scope it is a `Scope<StatusBar>`.
    let both = registry_of(|builder| {
        builder.add(StatusBarPlugin { dropped: None });
        builder.add(ClockPlugin { dropped: None });
    });
    let window = open_window(both.cx(), "w");
    assert!(Scope::child::<StatusBar>(&window).is_none());
    let bar = mod_statusbar::of(&window).expect("the status bar rides along");
    assert_eq!(bar.segments, ["clock"]);
    assert!(Scope::child::<Clock>(bar).is_some());
}

#[test]
fn a_mod_that_opens_a_window_gets_a_window_with_every_mod() {
    /// A parent of another kind whose mod opens a window while the dialog is built.
    struct Dialog;

    let log = Log::default();
    let registry = registry_of(|builder| {
        app::register_all(builder, &log);
        builder.attach(|cx, _: &mut Dialog| open_window(cx, "inner"));
    });
    let cx = registry.cx();
    let mut dialog = cx.create(Dialog);
    let inner = Scope::child_mut::<Scope<Window>>(&mut dialog).expect("the window rides along");
    inner.resize(cx, 320, 200);
    assert_eq!(
        inner.render(cx),
        "inner 320x200 dark resizes=1 status[clock]"
    );
    drop(dialog);
    assert_eq!(
        log.take(),
        [
            "clock dropped",
            "statusbar dropped",
            "logger: closed after 1 resizes"
        ]
    );
}

#[test]
fn a_hook_forwards_an_event_to_a_nested_scope_with_the_arguments_it_was_lent() {
    // A mod of `Window` that keeps a second window, the mirror, and shows it in the rendering.
    // An event does not reach a nested scope by itself: the hook emits `Render` on the mirror,
    // with the arguments it was lent. A window titled `mirror` gets no mirror, which ends the
    // recursion.
    let registry = registry_of(|builder| {
        builder.add(LoggerPlugin { sink: None });
        builder
            .attach(|cx, window: &mut Window| {
                (window.title != "mirror").then(|| open_window(cx, "mirror"))
            })
            .on::<Render>(|cx, _, mirror, render| {
                if let Some(mirror) = mirror {
                    render.out.push_str(" mirror[");
                    cx.emit::<Render>(mirror, render);
                    render.out.push(']');
                }
            });
    });
    let cx = registry.cx();
    // The mirror's hooks ran, here the logger's. The mirror's own part, its title and size, did
    // not: only the crate that defines `Render` can construct its arguments and start an emit
    // with them, and a hook that passes them on skips that.
    assert_eq!(
        open_window(cx, "w").render(cx),
        "w 800x600 light resizes=0 mirror[ resizes=0]"
    );
}

#[test]
fn a_window_taken_out_of_its_scope_keeps_the_patches_and_nothing_else() {
    let log = Log::default();
    let registry = registry_of(|builder| app::register_all(builder, &log));
    let cx = registry.cx();
    let mut window = open_window(cx, "main");
    window.resize(cx, 320, 200);
    Scope::child_mut::<Logger>(&mut window)
        .expect("the logger rides along")
        .resizes += 10;
    assert_eq!(
        window.render(cx),
        "main 320x200 dark resizes=11 status[clock]"
    );

    let window: Window = Scope::into_parent(window);
    assert_eq!(
        log.take(),
        [
            "clock dropped",
            "statusbar dropped",
            "logger: closed after 11 resizes"
        ]
    );
    assert_eq!((window.theme, window.size), (Theme::Dark, (320, 200)));
    // In a scope without mods nothing of them takes part any more.
    let nothing = Builder::new().build();
    let bare = nothing.cx().create(window);
    assert_eq!(bare.render(nothing.cx()), "main 320x200 dark");
}

#[test]
fn a_plugin_with_configuration_added_twice_names_the_two_places_in_the_main_crate() {
    // `add` is `#[track_caller]`: what `di` reports are the lines of this file that added the
    // plugin.
    let mut builder = Builder::new();
    let first = line!() + 1;
    builder.add(LoggerPlugin { sink: None });
    let again = line!() + 1;
    let caught = panic_of(|| builder.add(LoggerPlugin { sink: None }));
    let (message, raised_at) = caught.expect("a panic");
    let here = file!();
    let logger = "scenario::editor::mod_logger::LoggerPlugin";
    assert!(
        message.starts_with(&format!("di: `{logger}` was added at {here}:{first}:")),
        "{message}"
    );
    assert!(
        message.contains(&format!("and is added again at {here}:{again}:")),
        "{message}"
    );
    assert!(
        raised_at.starts_with(&format!("{here}:{again}:")),
        "{raised_at}"
    );
}

#[test]
fn a_plugin_without_configuration_added_twice_registers_once() {
    let registry = registry_of(|builder| {
        builder.add(ThemePlugin);
        builder.add(ThemePlugin);
    });
    let window = open_window(registry.cx(), "w");
    assert_eq!(window.theme, Theme::Dark);
}

#[test]
fn the_app_can_turn_a_mod_crate_off_or_put_another_in_its_place() {
    let log = Log::default();
    let mut builder = Builder::new();
    builder.disable::<ThemePlugin>();
    app::register_all(&mut builder, &log);
    let registry = builder.build();
    let window = open_window(registry.cx(), "w");
    assert_eq!(
        window.render(registry.cx()),
        "w 800x600 light resizes=0 status[clock]"
    );
    drop(window);

    // A replacement that attaches no status bar: the clock's requirement is met by it, and the
    // clock, a mod of the status bar, has nothing to run on.
    struct NoBar;
    impl Plugin for NoBar {
        fn register(self, _: &mut Builder) {}
    }
    let mut builder = Builder::new();
    builder.replace::<StatusBarPlugin, _>(NoBar);
    app::register_all(&mut builder, &log);
    let registry = builder.build();
    let window = open_window(registry.cx(), "w");
    assert!(mod_statusbar::of(&window).is_none());
    assert_eq!(window.render(registry.cx()), "w 800x600 dark resizes=0");
}

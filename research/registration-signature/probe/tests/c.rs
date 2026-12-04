//! C: H1 plus the plugin trait, with the scenario's crates of stage s4.

mod common;

use std::fmt::Write;
use std::marker::PhantomData;

use c_core::{Render, Window, WindowOps, open_window_async, try_open_window};
use c_db::DbPlugin;
use c_logger::LoggerPlugin;
use c_palette::PalettePlugin;
use c_statusbar::StatusBarPlugin;
use common::{panic_of, show};
use di_c::{Builder, Plugin, Scope};

fn render_all(builder: Builder) -> String {
    let registry = builder.build();
    let cx = registry.cx();
    let window = support::block_on(open_window_async(cx, "main")).unwrap();
    window.render(cx)
}

#[test]
fn two_dependents_add_it_once() {
    let mut builder = Builder::new();
    builder.add(LoggerPlugin { sink: None });
    builder.add(StatusBarPlugin { dropped: None });
    assert_eq!(render_all(builder), "main 800x600 light accent=teal resizes=0 status[]");
}

#[test]
fn a_configured_plugin_runs_once() {
    let mut builder = Builder::new();
    builder.add(LoggerPlugin { sink: None });
    let caught = panic_of("C: a configured plugin added twice", || {
        builder.add(LoggerPlugin { sink: None });
    });
    assert!(caught.message.contains("`mod_logger::LoggerPlugin` ran at"));
}

#[test]
fn require_names_the_plugins() {
    struct NeedsPalette;
    impl Plugin for NeedsPalette {
        fn register(self, builder: &mut Builder) {
            builder.require::<PalettePlugin>();
        }
    }
    let mut builder = Builder::new();
    builder.add(NeedsPalette);
    let caught = panic_of("C: a required plugin that nobody added", || {
        let _registry = builder.build();
    });
    assert!(caught.message.contains("`mod_palette::PalettePlugin` is required at"));
    assert!(caught.message.contains("by `c::require_names_the_plugins::NeedsPalette`"));
}

/// A palette of the app's own, to replace the one of `mod-palette`.
struct NightPalette;

struct Night;

impl Plugin for NightPalette {
    fn register(self, builder: &mut Builder) {
        builder.attach(|_, _: &mut Window| Night).on::<Render>(|_, _, _, render| {
            let _ = write!(render.out, " accent=night");
        });
    }
}

#[test]
fn replace_satisfies_what_requires_the_replaced() {
    let mut builder = Builder::new();
    builder.replace::<PalettePlugin, _>(NightPalette);
    builder.require::<PalettePlugin>();
    builder.add(LoggerPlugin { sink: None });
    assert_eq!(render_all(builder), "main 800x600 light accent=night resizes=0");
}

#[test]
fn disable_of_a_required_plugin_is_reported() {
    let mut builder = Builder::new();
    builder.disable::<PalettePlugin>();
    builder.require::<PalettePlugin>();
    builder.add(LoggerPlugin { sink: None });
    let caught = panic_of("C: disable of a required plugin", || {
        let _registry = builder.build();
    });
    assert!(caught.message.contains("it is disabled at"));
}

#[test]
fn disable_after_add_panics() {
    let mut builder = Builder::new();
    builder.add(LoggerPlugin { sink: None });
    let caught = panic_of("C: disable after the plugin ran", || {
        builder.disable::<PalettePlugin>();
    });
    assert!(caught.message.contains("ran already"));
}

fn legacy_register(builder: &mut Builder) {
    builder.attach(|_, _: &mut Window| 5u8);
}

#[test]
fn a_registration_function_is_a_plugin() {
    let mut builder = Builder::new();
    builder.add(legacy_register);
    builder.add(legacy_register);
    let registry = builder.build();
    let window = registry.cx().create(Window::new("main"));
    assert_eq!(Scope::child_count(&window), 1);

    // `disable::<T>()` names a type, and the type of a function item has no name. The nearest
    // spelling, `fn(&mut Builder)`, is the type of a function pointer: another type.
    let mut builder = Builder::new();
    builder.disable::<fn(&mut Builder)>();
    builder.add(legacy_register);
    let caught = panic_of("C: disable::<fn(&mut Builder)>() for a registration function", || {
        let _registry = builder.build();
    });
    assert!(caught.message.contains("nothing tried to run it"));
}

struct Metrics<T>(PhantomData<fn() -> T>);

struct Count<T>(PhantomData<fn() -> T>);

impl<T: 'static> Plugin for Metrics<T> {
    fn register(self, builder: &mut Builder) {
        builder.attach(|_, _: &mut Window| Count::<T>(PhantomData));
    }
}

#[test]
fn generic_plugins_are_one_plugin_per_parameter() {
    let mut builder = Builder::new();
    builder.add(Metrics::<u8>(PhantomData));
    builder.add(Metrics::<u16>(PhantomData));
    builder.add(Metrics::<u8>(PhantomData));
    let registry = builder.build();
    let window = registry.cx().create(Window::new("main"));
    assert_eq!(Scope::child_count(&window), 2);
}

#[test]
#[allow(clippy::type_complexity)]
fn plugins_chosen_at_runtime_as_boxed_closures_share_one_type() {
    // A list built from configuration: boxed closures all have the type
    // `Box<dyn FnOnce(&mut Builder)>`, which is one plugin type, and not zero-sized.
    let chosen: Vec<Box<dyn FnOnce(&mut Builder)>> = vec![
        Box::new(|builder: &mut Builder| builder.add(LoggerPlugin { sink: None })),
        Box::new(|builder: &mut Builder| builder.add(PalettePlugin)),
    ];
    let mut builder = Builder::new();
    let mut chosen = chosen.into_iter();
    builder.add(chosen.next().unwrap());
    let next = chosen.next().unwrap();
    let caught = panic_of("C: two boxed closures added as plugins", || {
        builder.add(next);
    });
    assert!(caught.message.contains("alloc::boxed::Box<dyn"));
    // Calling them instead of adding them works, without identity for the list itself.
    let mut builder = Builder::new();
    for register in [
        Box::new(|builder: &mut Builder| builder.add(LoggerPlugin { sink: None }))
            as Box<dyn FnOnce(&mut Builder)>,
        Box::new(|builder: &mut Builder| builder.add(PalettePlugin)),
    ] {
        register(&mut builder);
    }
    let _registry = builder.build();
}

#[test]
fn a_direct_register_call_bypasses_identity() {
    let mut builder = Builder::new();
    PalettePlugin.register(&mut builder);
    let caught = panic_of("C: register called directly, then the plugin added", || {
        builder.add(LoggerPlugin { sink: None });
    });
    assert!(caught.message.contains("while `mod_palette::PalettePlugin` runs"));
    // `register` is a trait method and not `track_caller`: the attach is reported in the mod
    // crate, on the line of the `attach` call.
    assert!(caught.location.contains("mod-palette/src/lib.rs"), "{}", caught.location);
}

#[test]
fn an_error_names_the_plugin() {
    let mut builder = Builder::new();
    builder.add(DbPlugin { url: "file:///nowhere".to_string() });
    let registry = builder.build();
    let error = try_open_window(registry.cx(), "main").map(|_| ()).unwrap_err();
    assert_eq!(error.registered_by(), Some("mod_db::DbPlugin"));
    show("C: di::Error of a plugin", &error);
    let caught = panic_of("C: Cx::create meets a fallible mod of a plugin", || {
        let _window = c_core::open_window(registry.cx(), "main");
    });
    assert!(caught.message.contains("by `mod_db::DbPlugin`"));
}

#[test]
fn the_full_scenario_with_the_palette_disabled() {
    let mut builder = Builder::new();
    builder.disable::<PalettePlugin>();
    builder.add(c_theme::ThemePlugin);
    builder.add(LoggerPlugin { sink: None });
    builder.add(StatusBarPlugin { dropped: None });
    builder.add(DbPlugin { url: "db://local".to_string() });
    builder.add(c_fetch::FetchPlugin { lang: "en".to_string() });
    assert_eq!(render_all(builder), "main 800x600 dark resizes=0 status[] db[db://local] dict[en]");
}

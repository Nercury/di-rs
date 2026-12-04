//! Plugins: the type that a mod crate registers through. Its identity makes adding idempotent
//! for a plugin without fields, lets other plugins require it, and lets the app disable or
//! replace it; and what it registers is named after it.

mod common;

use std::any::type_name;
use std::fmt;
use std::marker::PhantomData;

use common::{Trace, panic_of};
use di::{Builder, Cx, Event, Plugin, Registry, Scope};

struct Window;

enum Render {}

impl Event for Render {
    type Parent = Window;
    type Args<'a> = String;
}

fn render(registry: &Registry) -> String {
    let cx = registry.cx();
    let window = cx.create(Window);
    let mut out = String::new();
    cx.emit::<Render>(&window, &mut out);
    out
}

/// A plugin without fields that two others build on.
struct PalettePlugin;

struct Palette;

impl Plugin for PalettePlugin {
    fn register(self, builder: &mut Builder) {
        builder
            .attach(|_, _: &mut Window| Palette)
            .on::<Render>(|_, _, _, out| out.push_str(" palette"));
    }
}

/// A plugin with a field that adds the palette.
struct LoggerPlugin {
    name: &'static str,
}

struct Logger(&'static str);

impl Plugin for LoggerPlugin {
    fn register(self, builder: &mut Builder) {
        let LoggerPlugin { name } = self;
        builder.add(PalettePlugin);
        builder
            .attach(move |_, _: &mut Window| Logger(name))
            .on::<Render>(|_, _, logger, out| {
                out.push(' ');
                out.push_str(logger.0);
            });
    }
}

/// Another plugin with a field that adds the palette.
struct StatusPlugin {
    trace: Option<Trace>,
}

struct Status;

impl Plugin for StatusPlugin {
    fn register(self, builder: &mut Builder) {
        let StatusPlugin { trace } = self;
        builder.add(PalettePlugin);
        if let Some(trace) = trace {
            trace.push("status registers");
        }
        builder
            .attach(|_, _: &mut Window| Status)
            .on::<Render>(|_, _, _, out| out.push_str(" status"));
    }
}

#[test]
fn a_plugin_without_fields_that_two_plugins_add_registers_once() {
    let mut builder = Builder::new();
    builder.add(LoggerPlugin { name: "log" });
    builder.add(StatusPlugin { trace: None });
    builder.add(PalettePlugin);
    let registry = builder.build();
    // The palette registered where it was first added, before the logger's own mod.
    assert_eq!(render(&registry), " palette log status");
}

#[test]
fn a_plugin_with_fields_added_twice_names_both_places() {
    let mut builder = Builder::new();
    let first = line!() + 1;
    builder.add(LoggerPlugin { name: "log" });
    let again = line!() + 1;
    let caught = panic_of(|| builder.add(LoggerPlugin { name: "other" }));
    let (message, raised_at) = caught.expect("a panic");
    let here = file!();
    assert!(
        message.starts_with(&format!(
            "di: `{}` was added at {here}:{first}:",
            type_name::<LoggerPlugin>()
        )),
        "{message}"
    );
    assert!(
        message.contains(&format!("and is added again at {here}:{again}:")),
        "{message}"
    );
    assert!(message.contains("`Builder::require`"), "{message}");
    assert!(
        raised_at.starts_with(&format!("{here}:{again}:")),
        "{raised_at}"
    );
}

/// Requires the palette and adds nothing.
struct NeedsPalette;

impl Plugin for NeedsPalette {
    fn register(self, builder: &mut Builder) {
        builder.require::<PalettePlugin>();
    }
}

#[test]
fn a_required_plugin_that_nobody_added_is_reported_at_build() {
    let mut builder = Builder::new();
    builder.add(NeedsPalette);
    builder.require::<StatusPlugin>();
    let (message, raised_at) = panic_of(|| builder.build()).expect("a panic");
    let lines: Vec<&str> = message.lines().collect();
    assert_eq!(lines[0], "di: the registry cannot be built:", "{message}");
    assert_eq!(lines.len(), 3, "both problems in one list: {message}");
    let palette = format!("- `{}` is required at ", type_name::<PalettePlugin>());
    assert!(
        lines.iter().any(|line| line.starts_with(&palette)
            && line.contains(&format!(" by `{}`", type_name::<NeedsPalette>()))
            && line.ends_with("but it was never added")),
        "the requirement names the plugin that made it: {message}"
    );
    let status = format!(
        "- `{}` is required at {}",
        type_name::<StatusPlugin>(),
        file!()
    );
    assert!(
        lines.iter().any(|line| line.starts_with(&status)),
        "{message}"
    );
    let mut sorted = lines[1..].to_vec();
    sorted.sort();
    assert_eq!(lines[1..], sorted[..], "the list is sorted");
    assert!(raised_at.starts_with(file!()), "{raised_at}");
}

#[test]
fn a_requirement_is_met_by_a_plugin_added_after_it() {
    let mut builder = Builder::new();
    builder.add(NeedsPalette);
    builder.add(PalettePlugin);
    let registry = builder.build();
    assert_eq!(render(&registry), " palette");
}

/// A palette of the app's own, to replace `PalettePlugin`.
struct NightPalette;

impl Plugin for NightPalette {
    fn register(self, builder: &mut Builder) {
        builder.on::<Render>(|_, _, out| out.push_str(" night"));
    }
}

#[test]
fn replace_runs_another_plugin_and_meets_what_requires_the_replaced_one() {
    let mut builder = Builder::new();
    builder.replace::<PalettePlugin, _>(NightPalette);
    builder.add(NeedsPalette);
    builder.add(LoggerPlugin { name: "log" });
    let registry = builder.build();
    assert_eq!(render(&registry), " night log");
}

#[test]
fn disable_keeps_a_plugin_from_running_wherever_it_is_added() {
    let mut builder = Builder::new();
    builder.disable::<PalettePlugin>();
    builder.add(LoggerPlugin { name: "log" });
    builder.add(StatusPlugin { trace: None });
    let registry = builder.build();
    assert_eq!(render(&registry), " log status");
}

#[test]
fn a_disabled_plugin_that_is_required_or_never_added_is_reported_at_build() {
    let mut builder = Builder::new();
    builder.disable::<PalettePlugin>();
    builder.require::<PalettePlugin>();
    builder.add(LoggerPlugin { name: "log" });
    let (message, _) = panic_of(|| builder.build()).expect("a panic");
    assert!(
        message.contains(&format!(
            "`{}` is required at {}",
            type_name::<PalettePlugin>(),
            file!()
        )) && message.contains("but it is disabled at"),
        "{message}"
    );

    let mut builder = Builder::new();
    builder.disable::<StatusPlugin>();
    let (message, _) = panic_of(|| builder.build()).expect("a panic");
    assert!(
        message.ends_with("but nothing tried to add it"),
        "a disable that does nothing is a mistake too: {message}"
    );
}

#[test]
fn disable_after_the_plugin_ran_panics() {
    let mut builder = Builder::new();
    builder.add(LoggerPlugin { name: "log" });
    let (message, raised_at) = panic_of(|| builder.disable::<PalettePlugin>()).expect("a panic");
    assert!(
        message.contains(&format!("but it was added already at {}", file!()))
            && message.contains(&format!(" by `{}`", type_name::<LoggerPlugin>())),
        "{message}"
    );
    assert!(
        message.ends_with("disable it before what adds it"),
        "{message}"
    );
    assert!(raised_at.starts_with(file!()), "{raised_at}");
}

#[test]
fn a_plugin_registers_where_it_is_added() {
    let trace = Trace::default();
    let mut builder = Builder::new();
    trace.push("before");
    builder.add(StatusPlugin {
        trace: Some(trace.clone()),
    });
    trace.push("after");
    assert_eq!(trace.take(), ["before", "status registers", "after"]);
}

/// Two plugins that attach the same child type.
struct OneTag;
struct OtherTag;

struct Tag(#[allow(dead_code)] u8);

impl Plugin for OneTag {
    fn register(self, builder: &mut Builder) {
        builder.attach(|_, _: &mut Window| Tag(1));
    }
}

impl Plugin for OtherTag {
    fn register(self, builder: &mut Builder) {
        builder.attach(|_, _: &mut Window| Tag(2));
    }
}

#[test]
fn two_plugins_that_attach_one_type_are_both_named() {
    let mut builder = Builder::new();
    builder.add(OneTag);
    let (message, raised_at) = panic_of(|| builder.add(OtherTag)).expect("a panic");
    assert!(
        message.contains(&format!(" by `{}`, again at ", type_name::<OneTag>())),
        "{message}"
    );
    assert!(
        message.contains(&format!(" by `{}`; a parent type", type_name::<OtherTag>())),
        "{message}"
    );
    // A trait method cannot be `track_caller`: the panic is reported at the `attach` call in
    // the plugin, and the message names the plugin.
    assert!(raised_at.starts_with(file!()), "{raised_at}");
}

#[test]
fn a_register_call_bypasses_identity_and_is_reported_when_the_plugin_is_added() {
    let mut builder = Builder::new();
    PalettePlugin.register(&mut builder);
    let (message, _) = panic_of(|| builder.add(LoggerPlugin { name: "log" })).expect("a panic");
    let palette = type_name::<PalettePlugin>();
    assert!(
        message.contains("by this same call, first at ")
            && message.contains(&format!(", again at {}", file!()))
            && message.contains(&format!(" by `{palette}`: the call ran twice")),
        "{message}"
    );
    assert!(
        message.contains("its `register` called directly runs again"),
        "{message}"
    );
}

#[test]
fn what_is_registered_outside_of_a_plugin_is_named_by_its_place_alone() {
    let mut builder = Builder::new();
    builder.add(OneTag);
    let (message, _) = panic_of(|| {
        builder.attach(|_, _: &mut Window| Tag(3));
    })
    .expect("a panic");
    assert!(
        message.contains(&format!(" by `{}`, again at ", type_name::<OneTag>())),
        "{message}"
    );
    // The second place is the `attach` call of this test, with no plugin after it.
    let second = message
        .split(", again at ")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .expect("a second place");
    assert!(second.starts_with(file!()), "{message}");
    assert!(!second.contains(" by `"), "{message}");
}

#[test]
fn a_panic_inside_a_plugin_does_not_leave_its_name_on_later_registrations() {
    let mut builder = Builder::new();
    builder.add(OneTag);
    assert!(panic_of(|| builder.add(OtherTag)).is_some());
    // Registered after the panic and outside of any plugin: no plugin is named.
    builder.try_attach(|_, _: &mut Window| Err::<u8, Failed>(Failed));
    let registry = builder.build();
    let Err(error) = registry.cx().try_create(Window) else {
        panic!("the constructor fails")
    };
    assert_eq!(error.registered_by(), None);
}

#[derive(Debug)]
struct Failed;

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("failed")
    }
}

impl std::error::Error for Failed {}

/// A plugin whose constructor may fail.
struct DbPlugin {
    url: &'static str,
}

struct Connection;

impl Plugin for DbPlugin {
    fn register(self, builder: &mut Builder) {
        let DbPlugin { url } = self;
        builder.try_attach(move |_, _: &mut Window| {
            if url.starts_with("db://") {
                Ok(Connection)
            } else {
                Err(Failed)
            }
        });
    }
}

#[test]
fn an_error_and_a_too_weak_create_name_the_plugin() {
    let mut builder = Builder::new();
    builder.add(DbPlugin {
        url: "file:///nowhere",
    });
    let registry = builder.build();
    let Err(error) = registry.cx().try_create(Window) else {
        panic!("the connection fails")
    };
    assert_eq!(error.registered_by(), Some(type_name::<DbPlugin>()));
    assert!(
        error
            .to_string()
            .contains(&format!(" by `{}` failed: failed", type_name::<DbPlugin>())),
        "{error}"
    );
    let (message, _) = panic_of(|| registry.cx().create(Window)).expect("a panic");
    assert!(
        message.contains(&format!(" by `{}` may fail", type_name::<DbPlugin>())),
        "{message}"
    );
}

#[test]
fn infallible_names_the_plugin_that_declared_it() {
    struct CorePlugin;
    impl Plugin for CorePlugin {
        fn register(self, builder: &mut Builder) {
            builder.infallible::<Window>();
        }
    }
    let mut builder = Builder::new();
    builder.add(CorePlugin);
    builder.add(DbPlugin { url: "db://local" });
    let (message, _) = panic_of(|| builder.build()).expect("a panic");
    assert!(
        message.contains(&format!(
            " by `{}` to be created",
            type_name::<CorePlugin>()
        )) && message.contains(&format!(" by `{}` needs", type_name::<DbPlugin>())),
        "{message}"
    );
}

/// One plugin per type parameter.
struct Metrics<T>(PhantomData<fn() -> T>);

struct Count<T>(PhantomData<fn() -> T>);

impl<T: 'static> Plugin for Metrics<T> {
    fn register(self, builder: &mut Builder) {
        builder.attach(|_, _: &mut Window| Count::<T>(PhantomData));
    }
}

#[test]
fn a_generic_plugin_is_one_plugin_per_parameter() {
    let mut builder = Builder::new();
    builder.add(Metrics::<u8>(PhantomData));
    builder.add(Metrics::<u16>(PhantomData));
    builder.add(Metrics::<u8>(PhantomData));
    let registry = builder.build();
    let window = registry.cx().create(Window);
    assert_eq!(Scope::child_count(&window), 2);
}

#[test]
fn plugins_chosen_at_runtime_are_values_of_their_own_types() {
    // Registrations chosen from configuration go through a list of functions that add plugins:
    // each plugin keeps its identity, and the list itself has none.
    let chosen: [fn(&mut Builder); 2] = [
        |builder| builder.add(LoggerPlugin { name: "log" }),
        |builder| builder.add(PalettePlugin),
    ];
    let mut builder = Builder::new();
    for add in chosen {
        add(&mut builder);
    }
    let registry = builder.build();
    assert_eq!(render(&registry), " palette log");
}

#[test]
fn a_mod_registered_by_a_plugin_runs_with_the_same_cx_as_any_other() {
    struct Depth;
    impl Plugin for Depth {
        fn register(self, builder: &mut Builder) {
            builder.attach(|cx: Cx<'_>, _: &mut Window| cx.depth());
        }
    }
    let mut builder = Builder::new();
    builder.add(Depth);
    let registry = builder.build();
    let window = registry.cx().create(Window);
    assert_eq!(Scope::child::<u32>(&window), Some(&1));
}

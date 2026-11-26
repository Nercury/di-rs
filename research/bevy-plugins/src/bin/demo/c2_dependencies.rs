//! Check 2: how one plugin depends on another. Bevy has no declarative dependency list;
//! a plugin checks `is_plugin_added` / `get_added_plugins` itself (in `build` or in
//! `finish`), adds the dependency itself, or depends on it implicitly through a resource.
//! Each pattern fails at a different moment when the dependency is missing.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_plugins::support::{
    ChildRun, SCENARIO_TIMEOUT, check, header, print_trace, result, run_scenario, take_trace,
    trace,
};
use std::time::Duration;

/// Configuration published by `CorePlugin` for other plugins' systems.
#[derive(Resource)]
struct CoreConfig {
    greeting: &'static str,
}

/// The dependency. Its settings live in the plugin value (readable by dependents through
/// `get_added_plugins`) and are also published as a resource.
struct CorePlugin {
    greeting: &'static str,
}

impl Default for CorePlugin {
    fn default() -> Self {
        CorePlugin { greeting: "default" }
    }
}

impl Plugin for CorePlugin {
    fn build(&self, app: &mut App) {
        trace(format!("build CorePlugin(greeting={})", self.greeting));
        app.insert_resource(CoreConfig {
            greeting: self.greeting,
        });
    }
}

/// Checks its dependency in `build`: correct only if `CorePlugin` was added before it.
struct CheckedInBuild;

impl Plugin for CheckedInBuild {
    fn build(&self, app: &mut App) {
        trace("build CheckedInBuild");
        assert!(
            app.is_plugin_added::<CorePlugin>(),
            "CheckedInBuild requires CorePlugin; add CorePlugin first"
        );
    }
}

/// Checks its dependency in `finish`, after every plugin has been built.
struct CheckedInFinish;

impl Plugin for CheckedInFinish {
    fn build(&self, _app: &mut App) {
        trace("build CheckedInFinish");
    }
    fn finish(&self, app: &mut App) {
        trace("finish CheckedInFinish");
        assert!(
            app.is_plugin_added::<CorePlugin>(),
            "CheckedInFinish requires CorePlugin"
        );
        let greeting = app.get_added_plugins::<CorePlugin>()[0].greeting;
        trace(format!("CheckedInFinish reads CorePlugin.greeting={greeting}"));
    }
}

/// Adds its dependency with default settings when it is missing.
struct AutoAdds;

impl Plugin for AutoAdds {
    fn build(&self, app: &mut App) {
        trace("build AutoAdds");
        if !app.is_plugin_added::<CorePlugin>() {
            trace("AutoAdds: CorePlugin missing, adding CorePlugin::default()");
            app.add_plugins(CorePlugin::default());
        }
        let greeting = app.get_added_plugins::<CorePlugin>()[0].greeting;
        trace(format!("AutoAdds reads CorePlugin.greeting={greeting}"));
    }
}

/// Depends on `CorePlugin` only through the resource it inserts.
struct UsesCoreResource;

impl Plugin for UsesCoreResource {
    fn build(&self, app: &mut App) {
        trace("build UsesCoreResource");
        app.add_systems(Update, |config: Res<CoreConfig>| {
            trace(format!("system reads CoreConfig.greeting={}", config.greeting));
        });
    }
}

/// Looks itself up while it is being built, finished and cleaned up.
struct SelfInspecting;

impl SelfInspecting {
    fn report(phase: &str, app: &App) {
        trace(format!(
            "{phase}: is_plugin_added::<Self>()={} get_added_plugins::<Self>().len()={}",
            app.is_plugin_added::<SelfInspecting>(),
            app.get_added_plugins::<SelfInspecting>().len()
        ));
    }
}

impl Plugin for SelfInspecting {
    fn build(&self, app: &mut App) {
        Self::report("build", app);
    }
    fn finish(&self, app: &mut App) {
        Self::report("finish", app);
    }
    fn cleanup(&self, app: &mut App) {
        Self::report("cleanup", app);
    }
}

/// A resource that nothing inserts.
#[derive(Resource)]
struct NeverInserted;

/// Waits in `ready` for a resource another plugin was supposed to provide.
struct WaitsInReady;

impl Plugin for WaitsInReady {
    fn build(&self, _app: &mut App) {
        trace("build WaitsInReady");
    }
    fn ready(&self, app: &App) -> bool {
        app.world().contains_resource::<NeverInserted>()
    }
}

pub fn scenario(name: &str) -> bool {
    match name {
        "2-build-check-wrong-order" => {
            let mut app = App::new();
            app.add_plugins(CheckedInBuild);
            app.add_plugins(CorePlugin::default());
            trace("app assembled; calling App::run()");
            let _exit = app.run();
        }
        "2-finish-check-missing" => {
            let mut app = App::new();
            app.add_plugins(CheckedInFinish);
            trace("app assembled; calling App::run()");
            let _exit = app.run();
        }
        "2-autoadd-then-explicit" => {
            let mut app = App::new();
            app.add_plugins(AutoAdds);
            app.add_plugins(CorePlugin { greeting: "custom" });
            trace("app assembled; calling App::run()");
            let _exit = app.run();
        }
        "2-resource-missing" => {
            let mut app = App::new();
            app.add_plugins(UsesCoreResource);
            app.add_systems(Startup, || trace("Startup schedule ran"));
            trace("app assembled; calling App::run()");
            let _exit = app.run();
        }
        "2-ready-never" => {
            let mut app = App::new();
            app.add_plugins((TaskPoolPlugin::default(), WaitsInReady));
            trace("app assembled; calling App::run()");
            let _exit = app.run();
            trace("App::run() returned");
        }
        _ => return false,
    }
    true
}

fn reached(child: &ChildRun, marker: &str) -> bool {
    child.trace_lines().contains(&marker)
}

fn checked_in_build() {
    let mut app = App::new();
    app.add_plugins(CorePlugin::default());
    app.add_plugins(CheckedInBuild);
    take_trace();
    check(
        "2.1a check in build, dependency first",
        true,
        "CorePlugin then CheckedInBuild assembles without error",
    );

    let child = run_scenario("2-build-check-wrong-order", SCENARIO_TIMEOUT);
    child.print("add_plugins(CheckedInBuild) before add_plugins(CorePlugin)");
    let message = child.panic_headline().unwrap_or_default();
    check(
        "2.1b check in build, dependency later",
        child.exit_code == Some(101)
            && message.contains("requires CorePlugin")
            && !reached(&child, "app assembled; calling App::run()"),
        format!(
            "panics inside the dependent's add_plugins, during assembly, even though the \
             dependency would have been added on the next line: {message:?}"
        ),
    );
}

fn checked_in_finish() {
    let mut app = App::new();
    app.add_plugins(CheckedInFinish);
    app.add_plugins(CorePlugin { greeting: "added later" });
    app.finish();
    app.cleanup();
    let events = take_trace();
    print_trace("add_plugins(CheckedInFinish) then add_plugins(CorePlugin); finish()", &events);
    check(
        "2.2a check in finish, any order",
        events.iter().any(|e| e == "CheckedInFinish reads CorePlugin.greeting=added later"),
        "finish runs after all builds, so the check is independent of add order and can read \
         the dependency's settings with get_added_plugins",
    );

    let child = run_scenario("2-finish-check-missing", SCENARIO_TIMEOUT);
    child.print("add_plugins(CheckedInFinish) without CorePlugin; run()");
    let message = child.panic_headline().unwrap_or_default();
    check(
        "2.2b check in finish, dependency missing",
        child.exit_code == Some(101)
            && message.contains("requires CorePlugin")
            && reached(&child, "app assembled; calling App::run()")
            && reached(&child, "finish CheckedInFinish"),
        format!("assembly succeeds; App::run() panics in the finish phase: {message:?}"),
    );
}

fn auto_add() {
    let mut app = App::new();
    app.add_plugins(AutoAdds);
    let events = take_trace();
    print_trace("add_plugins(AutoAdds) alone", &events);
    let defaulted = events.iter().any(|e| e == "AutoAdds reads CorePlugin.greeting=default");

    let mut app = App::new();
    app.add_plugins(CorePlugin { greeting: "custom" });
    app.add_plugins(AutoAdds);
    let events = take_trace();
    print_trace("add_plugins(CorePlugin { greeting: \"custom\" }) then add_plugins(AutoAdds)", &events);
    let reused = events.iter().any(|e| e == "AutoAdds reads CorePlugin.greeting=custom");
    check(
        "2.3a auto-add",
        defaulted && reused,
        "the dependent adds CorePlugin::default() when it is missing and reuses the app's \
         configured instance when it was added first",
    );

    let child = run_scenario("2-autoadd-then-explicit", SCENARIO_TIMEOUT);
    child.print("add_plugins(AutoAdds) then add_plugins(CorePlugin { greeting: \"custom\" })");
    let message = child.panic_headline().unwrap_or_default();
    check(
        "2.3b auto-add, app configures the dependency afterwards",
        child.exit_code == Some(101) && message.contains("plugin was already added"),
        format!(
            "the app's own CorePlugin now collides with the auto-added one: {message:?}"
        ),
    );
}

fn implicit_resource_dependency() {
    let mut app = App::new();
    app.add_plugins((CorePlugin::default(), UsesCoreResource));
    let _exit = app.run();
    let events = take_trace();
    let works = events.iter().any(|e| e == "system reads CoreConfig.greeting=default");

    let child = run_scenario("2-resource-missing", SCENARIO_TIMEOUT);
    child.print("add_plugins(UsesCoreResource) without CorePlugin; run()");
    let message = child.panic_headline().unwrap_or_default();
    check(
        "2.4 implicit dependency through Res<CoreConfig>",
        works
            && child.exit_code == Some(101)
            && message.contains("Resource does not exist")
            && reached(&child, "Startup schedule ran"),
        format!(
            "nothing is checked during assembly or finish; the panic comes from the first \
             schedule run of the system that needs the resource (Startup already ran): \
             {message:?}"
        ),
    );
}

fn self_inspection() {
    let mut app = App::new();
    app.add_plugins(SelfInspecting);
    SelfInspecting::report("after add_plugins returned", &app);
    app.finish();
    app.cleanup();
    let events = take_trace();
    print_trace("SelfInspecting looks itself up", &events);
    let expected = [
        "build: is_plugin_added::<Self>()=false get_added_plugins::<Self>().len()=0",
        "after add_plugins returned: is_plugin_added::<Self>()=true get_added_plugins::<Self>().len()=1",
        "finish: is_plugin_added::<Self>()=true get_added_plugins::<Self>().len()=0",
        "cleanup: is_plugin_added::<Self>()=true get_added_plugins::<Self>().len()=0",
    ];
    check(
        "2.5 lookups of the running plugin",
        events == expected,
        "during its own build a plugin is not yet registered; during its own finish/cleanup \
         get_added_plugins does not find it (the app swaps it out of the registry while calling \
         it) although is_plugin_added does",
    );
}

fn ready_never() {
    let child = run_scenario("2-ready-never", Duration::from_secs(3));
    child.print("add_plugins((TaskPoolPlugin, WaitsInReady)); run(), killed after 3 s");
    check(
        "2.6 dependency awaited in ready()",
        child.timed_out
            && reached(&child, "app assembled; calling App::run()")
            && !reached(&child, "App::run() returned"),
        "a ready() that never becomes true makes the default runner spin forever: no panic, no \
         log line (without TaskPoolPlugin it panics instead, see 1.1f)",
    );
}

pub fn run() {
    header("Check 2: plugin dependencies");
    checked_in_build();
    checked_in_finish();
    auto_add();
    implicit_resource_dependency();
    self_inspection();
    ready_never();
    result(
        "2 summary",
        "no declarative dependencies: a check in build fails at add time and depends on add \
         order; a check in finish fails at App::run; a resource-only dependency fails at the \
         first system run; auto-adding conflicts with a later explicit add; ready() hangs",
    );
}

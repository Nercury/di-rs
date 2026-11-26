//! Check 1: plugin lifecycle (`build` / `ready` / `finish` / `cleanup`), plugin groups,
//! and what happens when the same plugin is added twice.

use bevy_app::PluginGroupBuilder;
use bevy_app::prelude::*;
use bevy_plugins::support::{
    SCENARIO_TIMEOUT, check, header, print_trace, result, run_scenario, take_logs, take_trace,
    trace,
};
use std::marker::PhantomData;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Implements `ready`, `finish` and `cleanup` so that each call records `<method> <label>`.
macro_rules! traced_hooks {
    ($label:literal) => {
        fn ready(&self, _app: &App) -> bool {
            trace(concat!("ready ", $label));
            true
        }
        fn finish(&self, _app: &mut App) {
            trace(concat!("finish ", $label));
        }
        fn cleanup(&self, _app: &mut App) {
            trace(concat!("cleanup ", $label));
        }
    };
}

/// Adds `Inner` from its own `build`: shows nested builds and the resulting registry order.
struct Outer;

impl Plugin for Outer {
    fn build(&self, app: &mut App) {
        trace("build Outer: enter");
        app.add_plugins(Inner);
        trace("build Outer: exit");
    }
    traced_hooks!("Outer");
}

struct Inner;

impl Plugin for Inner {
    fn build(&self, _app: &mut App) {
        trace("build Inner");
    }
    traced_hooks!("Inner");
}

/// Reports "not ready" on its first two polls, like a plugin waiting for async setup.
#[derive(Default)]
struct SlowReady {
    polls: AtomicUsize,
}

impl Plugin for SlowReady {
    fn build(&self, _app: &mut App) {
        trace("build SlowReady");
    }
    fn ready(&self, _app: &App) -> bool {
        let poll = self.polls.fetch_add(1, Ordering::SeqCst) + 1;
        let ready = poll >= 3;
        trace(format!("ready SlowReady -> {ready} (poll {poll})"));
        ready
    }
    fn finish(&self, _app: &mut App) {
        trace("finish SlowReady");
    }
    fn cleanup(&self, _app: &mut App) {
        trace("cleanup SlowReady");
    }
}

struct Trailing;

impl Plugin for Trailing {
    fn build(&self, _app: &mut App) {
        trace("build Trailing");
    }
    traced_hooks!("Trailing");
}

/// Adds another plugin from `finish`, which is allowed because the app is not yet
/// marked finished while the `finish` loop runs.
struct LateAdder;

impl Plugin for LateAdder {
    fn build(&self, _app: &mut App) {
        trace("build LateAdder");
    }
    fn finish(&self, app: &mut App) {
        trace("finish LateAdder: calls add_plugins(Late)");
        app.add_plugins(Late);
    }
    fn cleanup(&self, _app: &mut App) {
        trace("cleanup LateAdder");
    }
}

struct Late;

impl Plugin for Late {
    fn build(&self, _app: &mut App) {
        trace("build Late");
    }
    traced_hooks!("Late");
}

// Members of a plugin group. `build` records the name so the output shows the order the
// group builder produced.
#[derive(Default)]
struct GroupA;
#[derive(Default)]
struct GroupB;
struct GroupC {
    setting: u32,
}
struct InsertedBefore;
struct InsertedAfter;
struct NotInGroup;

impl Default for GroupC {
    fn default() -> Self {
        GroupC { setting: 1 }
    }
}

impl Plugin for GroupA {
    fn build(&self, _app: &mut App) {
        trace("build GroupA");
    }
}
impl Plugin for GroupB {
    fn build(&self, _app: &mut App) {
        trace("build GroupB");
    }
}
impl Plugin for GroupC {
    fn build(&self, _app: &mut App) {
        trace(format!("build GroupC(setting={})", self.setting));
    }
}
impl Plugin for InsertedBefore {
    fn build(&self, _app: &mut App) {
        trace("build InsertedBefore");
    }
}
impl Plugin for InsertedAfter {
    fn build(&self, _app: &mut App) {
        trace("build InsertedAfter");
    }
}
impl Plugin for NotInGroup {
    fn build(&self, _app: &mut App) {
        trace("build NotInGroup");
    }
}

struct DemoGroup;

impl PluginGroup for DemoGroup {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(GroupA)
            .add(GroupB)
            .add(GroupC::default())
    }
}

/// Opts out of uniqueness, so several instances may be added.
struct Repeatable(u32);

impl Plugin for Repeatable {
    fn build(&self, _app: &mut App) {
        trace(format!("build Repeatable({})", self.0));
    }
    fn is_unique(&self) -> bool {
        false
    }
}

/// Generic plugins get one name per type argument, so each instantiation is distinct.
struct Generic<T>(PhantomData<fn() -> T>);

impl<T: 'static> Plugin for Generic<T> {
    fn build(&self, _app: &mut App) {
        trace(format!("build {}", std::any::type_name::<Self>()));
    }
}

/// Overrides `name()`. Uniqueness is decided by name, so two instances are accepted.
struct Named(&'static str);

impl Plugin for Named {
    fn build(&self, _app: &mut App) {
        trace(format!("build Named({})", self.0));
    }
    fn name(&self) -> &str {
        self.0
    }
}

/// Two unrelated plugin types that report the same name, e.g. from two crates.
struct NameClashA;
struct NameClashB;

impl Plugin for NameClashA {
    fn build(&self, _app: &mut App) {
        trace("build NameClashA");
    }
    fn name(&self) -> &str {
        "shared-name"
    }
}

impl Plugin for NameClashB {
    fn build(&self, _app: &mut App) {
        trace("build NameClashB");
    }
    fn name(&self) -> &str {
        "shared-name"
    }
}

fn fn_plugin(_app: &mut App) {
    trace("build fn_plugin");
}

pub fn scenario(name: &str) -> bool {
    match name {
        "1-ready-without-taskpool" => {
            let mut app = App::new();
            app.add_plugins(SlowReady::default());
            trace("-- App::run()");
            let _exit = app.run();
            trace("App::run() returned");
        }
        "1-add-after-finish" => {
            let mut app = App::new();
            app.finish();
            trace("App::finish() returned");
            app.add_plugins(Trailing);
            trace("add_plugins after finish returned");
        }
        "1-group-set-missing" => {
            trace("calling DemoGroup.set(NotInGroup)");
            App::new().add_plugins(DemoGroup.set(NotInGroup));
            trace("set returned");
        }
        "1-duplicate-unique" => {
            let mut app = App::new();
            app.add_plugins(Trailing);
            trace("first add_plugins(Trailing) returned");
            app.add_plugins(Trailing);
            trace("second add_plugins(Trailing) returned");
        }
        "1-group-duplicate" => {
            let mut app = App::new();
            app.add_plugins(GroupA);
            trace("add_plugins(GroupA) returned");
            app.add_plugins(DemoGroup);
            trace("add_plugins(DemoGroup) returned");
        }
        "1-name-collision" => {
            let mut app = App::new();
            app.add_plugins(NameClashA);
            trace("add_plugins(NameClashA) returned");
            app.add_plugins(NameClashB);
            trace("add_plugins(NameClashB) returned");
        }
        "1-duplicate-fn" => {
            let mut app = App::new();
            app.add_plugins(fn_plugin);
            trace("first add_plugins(fn_plugin) returned");
            app.add_plugins(fn_plugin);
            trace("second add_plugins(fn_plugin) returned");
        }
        _ => return false,
    }
    true
}

fn position(events: &[String], needle: &str) -> Option<usize> {
    events.iter().position(|e| e == needle)
}

fn count(events: &[String], needle: &str) -> usize {
    events.iter().filter(|e| *e == needle).count()
}

fn lifecycle_order() {
    let mut app = App::new();
    // The default runner ticks the global task pools while any plugin is not ready, and
    // only TaskPoolPlugin creates them (see 1.1f for what happens without it).
    app.add_plugins(TaskPoolPlugin::default());
    app.add_plugins(Outer);
    app.add_plugins((SlowReady::default(), Trailing));
    app.add_systems(Startup, || trace("system in Startup"));
    app.add_systems(Update, || trace("system in Update"));
    trace("-- App::run()");
    let _exit = app.run();
    let events = take_trace();
    print_trace(
        "App::new().add_plugins((TaskPoolPlugin, Outer)).add_plugins((SlowReady, Trailing)).run()",
        &events,
    );

    let run_at = position(&events, "-- App::run()").unwrap();
    let builds = [
        "build Outer: enter",
        "build Inner",
        "build Outer: exit",
        "build SlowReady",
        "build Trailing",
    ];
    let build_positions: Vec<Option<usize>> = builds.iter().map(|b| position(&events, b)).collect();
    let builds_ok = build_positions.iter().all(|p| p.is_some_and(|p| p < run_at))
        && build_positions.windows(2).all(|w| w[0] < w[1]);
    check(
        "1.1a build",
        builds_ok,
        "build runs inside add_plugins, before App::run; a plugin added from build is built \
         depth-first inside its parent's build",
    );

    // App::add_plugins starts with a plugins_state() call, which polls ready() of every
    // plugin registered so far, so ready() also runs while the app is being assembled.
    let polled_during_assembly = position(&events, "ready Outer")
        .is_some_and(|p| p < position(&events, "build SlowReady").unwrap_or(0));
    check(
        "1.1b ready during assembly",
        polled_during_assembly,
        "every add_plugins call first polls ready() of all plugins already registered (to \
         reject adds after finish): Outer and Inner were polled before SlowReady was built",
    );

    let after_run = &events[run_at..];
    let ready_ok = count(after_run, "ready Outer") == 3
        && count(after_run, "ready Trailing") == 1
        && position(after_run, "ready SlowReady -> true (poll 3)")
            < position(after_run, "ready Trailing");
    check(
        "1.1c ready in the runner",
        ready_ok,
        "the default runner polls ready() in registry order until all return true; a round \
         stops at the first false, so after run() Trailing was polled once and Outer three times",
    );

    let finishes = ["finish Outer", "finish Inner", "finish SlowReady", "finish Trailing"];
    let cleanups = ["cleanup Outer", "cleanup Inner", "cleanup SlowReady", "cleanup Trailing"];
    let finish_pos: Vec<usize> = finishes.iter().filter_map(|f| position(&events, f)).collect();
    let cleanup_pos: Vec<usize> = cleanups.iter().filter_map(|c| position(&events, c)).collect();
    let last_ready = events.iter().rposition(|e| e.starts_with("ready ")).unwrap();
    let order_ok = finish_pos.len() == 4
        && cleanup_pos.len() == 4
        && finish_pos.windows(2).all(|w| w[0] < w[1])
        && cleanup_pos.windows(2).all(|w| w[0] < w[1])
        && finish_pos[0] > last_ready
        && cleanup_pos[0] > finish_pos[3];
    check(
        "1.1d finish/cleanup",
        order_ok,
        "after all are ready: finish() for every plugin, then cleanup() for every plugin, both \
         in registry order (Outer before Inner: the parent reserves its slot before building)",
    );

    let startup = position(&events, "system in Startup").unwrap_or(0);
    let update = position(&events, "system in Update").unwrap_or(0);
    check(
        "1.1e first update",
        startup > cleanup_pos[3] && update > startup,
        "schedules run only after cleanup: Startup, then Update, all in the single update of the \
         default runner",
    );

    let child = run_scenario("1-ready-without-taskpool", SCENARIO_TIMEOUT);
    child.print("App::new().add_plugins(SlowReady).run() without TaskPoolPlugin");
    let message = child.panic_headline().unwrap_or_default();
    let location = child
        .stderr
        .lines()
        .find(|l| l.contains(" panicked at "))
        .unwrap_or_default()
        .to_string();
    let file = location
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .trim_end_matches(':')
        .to_string();
    check(
        "1.1f ready() without TaskPoolPlugin",
        child.exit_code == Some(101) && location.contains("bevy_tasks"),
        format!(
            "the first ready() == false makes the default runner tick global task pools that \
             only TaskPoolPlugin creates: {message:?} in bevy_tasks {file}"
        ),
    );
}

fn update_without_finish() {
    let mut app = App::new();
    app.add_plugins(Trailing);
    app.add_systems(Update, || trace("system in Update"));
    app.update();
    let events = take_trace();
    print_trace("App::new().add_plugins(Trailing); app.update()", &events);
    check(
        "1.2 update without finish",
        events == ["build Trailing", "system in Update"],
        "App::update() runs schedules without ever calling ready/finish/cleanup; tests that \
         drive an app with update() must call app.finish() and app.cleanup() themselves",
    );
}

fn plugin_added_in_finish() {
    let mut app = App::new();
    app.add_plugins(LateAdder);
    trace("-- App::run()");
    let _exit = app.run();
    let events = take_trace();
    print_trace("a plugin added from another plugin's finish()", &events);
    let ok = position(&events, "build Late").is_some()
        && position(&events, "finish Late").is_none()
        && position(&events, "ready Late").is_none()
        && position(&events, "cleanup Late").is_some();
    check(
        "1.3 plugin added during finish",
        ok,
        "it is built immediately, its ready() and finish() are never called (the finish loop \
         bound was fixed before it was added), but its cleanup() is called",
    );
}

fn add_after_finish() {
    let child = run_scenario("1-add-after-finish", SCENARIO_TIMEOUT);
    child.print("app.finish(); app.add_plugins(Trailing)");
    let message = child.panic_headline().unwrap_or_default();
    check(
        "1.4 add_plugins after finish",
        child.exit_code == Some(101) && message.contains("Plugins cannot be added after"),
        format!("panics: {message:?}"),
    );
}

fn plugin_group_builder() {
    let mut app = App::new();
    app.add_plugins(
        DemoGroup
            .build()
            .disable::<GroupB>()
            .add_before::<GroupA>(InsertedBefore)
            .add_after::<GroupB>(InsertedAfter)
            .set(GroupC { setting: 42 }),
    );
    let events = take_trace();
    print_trace(
        "DemoGroup [GroupA, GroupB, GroupC] .disable::<GroupB>() .add_before::<GroupA>(InsertedBefore) \
         .add_after::<GroupB>(InsertedAfter) .set(GroupC { setting: 42 })",
        &events,
    );
    let expected = [
        "build InsertedBefore",
        "build GroupA",
        "build InsertedAfter",
        "build GroupC(setting=42)",
    ];
    check(
        "1.5 PluginGroupBuilder",
        events == expected && !app.is_plugin_added::<GroupB>(),
        "set replaces the configured instance, disable skips the plugin but keeps its slot \
         (add_after::<GroupB> still works), add_before/add_after insert relative to a member",
    );

    let mut app = App::new();
    app.add_plugins(DemoGroup.build().add(GroupA));
    let events = take_trace();
    let logs = take_logs();
    print_trace("DemoGroup.build().add(GroupA) (GroupA is already a member)", &events);
    let replaced_warning = logs.iter().any(|l| l.contains("You are replacing plugin"));
    check(
        "1.6 re-adding a member",
        events == ["build GroupB", "build GroupC(setting=1)", "build GroupA"] && replaced_warning,
        "the group is keyed by TypeId: the new instance replaces the old one, moves to the end, \
         and a warning is logged (it is not an error)",
    );

    let child = run_scenario("1-group-set-missing", SCENARIO_TIMEOUT);
    child.print("DemoGroup.set(NotInGroup)");
    let message = child.panic_headline().unwrap_or_default();
    check(
        "1.7 set on a missing member",
        child.exit_code == Some(101) && message.contains("does not exist in this PluginGroup"),
        format!("panics while the app is being assembled: {message:?}"),
    );
}

fn uniqueness() {
    let child = run_scenario("1-duplicate-unique", SCENARIO_TIMEOUT);
    child.print("add_plugins(Trailing) twice");
    let message = child.panic_headline().unwrap_or_default();
    let traces = child.trace_lines();
    check(
        "1.8a duplicate unique plugin",
        child.exit_code == Some(101)
            && message.contains("plugin was already added in application")
            && traces.iter().filter(|t| **t == "build Trailing").count() == 1
            && !traces.contains(&"second add_plugins(Trailing) returned"),
        format!(
            "the second add_plugins panics before calling build (checked by name at add time, \
             not at run): {message:?}"
        ),
    );

    let child = run_scenario("1-duplicate-fn", SCENARIO_TIMEOUT);
    let message = child.panic_headline().unwrap_or_default();
    check(
        "1.8b duplicate fn plugin",
        child.exit_code == Some(101) && message.contains("plugin was already added"),
        format!("a fn(&mut App) plugin is unique by its fn item type name: {message:?}"),
    );

    let mut app = App::new();
    app.add_plugins((Repeatable(1), Repeatable(2)));
    let events = take_trace();
    let added: Vec<u32> = app.get_added_plugins::<Repeatable>().iter().map(|p| p.0).collect();
    check(
        "1.8c is_unique() == false",
        events == ["build Repeatable(1)", "build Repeatable(2)"] && added == [1, 2],
        format!(
            "both instances are built; get_added_plugins returns them in insertion order: {added:?}"
        ),
    );

    let mut app = App::new();
    app.add_plugins((Generic::<u8>(PhantomData), Generic::<u16>(PhantomData)));
    let events = take_trace();
    check(
        "1.8d generic plugin",
        events.len() == 2
            && app.is_plugin_added::<Generic<u8>>()
            && app.is_plugin_added::<Generic<u16>>(),
        "Generic<u8> and Generic<u16> are different names, so both are accepted while unique",
    );

    let mut app = App::new();
    app.add_plugins((Named("named-a"), Named("named-b")));
    let events = take_trace();
    let added = app.get_added_plugins::<Named>().len();
    let is_added = app.is_plugin_added::<Named>();
    check(
        "1.8e name() override",
        events.len() == 2 && added == 2 && !is_added,
        format!(
            "two instances accepted (names differ), get_added_plugins::<Named>() finds {added}, \
             but is_plugin_added::<Named>() = {is_added}: it looks up type_name, not name()"
        ),
    );

    let child = run_scenario("1-name-collision", SCENARIO_TIMEOUT);
    let message = child.panic_headline().unwrap_or_default();
    check(
        "1.8f name collision",
        child.exit_code == Some(101) && message.contains("shared-name"),
        format!(
            "two different types whose name() is equal are rejected as duplicates: {message:?}"
        ),
    );

    let child = run_scenario("1-group-duplicate", SCENARIO_TIMEOUT);
    child.print("add_plugins(GroupA) then add_plugins(DemoGroup)");
    let message = child.panic_headline().unwrap_or_default();
    check(
        "1.8g group member already in app",
        child.exit_code == Some(101) && message.contains("in group"),
        format!("panics while adding the group: {message:?}"),
    );

    let mut app = App::new();
    app.add_plugins(
        PluginGroupBuilder::start::<DemoGroup>()
            .add(Repeatable(1))
            .add(Repeatable(2)),
    );
    let events = take_trace();
    let logs = take_logs();
    let instances = app.get_added_plugins::<Repeatable>().len();
    check(
        "1.8h non-unique plugin twice in one group",
        events == ["build Repeatable(2)"] && instances == 1 && !logs.is_empty(),
        "a group holds one instance per type regardless of is_unique(): the second replaces \
         the first with a warning",
    );
    result(
        "1.8 summary",
        "uniqueness is a name check (type_name by default) at add time and a duplicate panics \
         during app assembly; a group keeps one instance per TypeId and only logs a warning \
         when a member is replaced",
    );
}

pub fn run() {
    header("Check 1: plugin lifecycle, plugin groups, uniqueness");
    lifecycle_order();
    update_without_finish();
    plugin_added_in_finish();
    add_after_finish();
    plugin_group_builder();
    uniqueness();
}

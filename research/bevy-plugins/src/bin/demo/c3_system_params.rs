//! Check 3: dependency injection into systems. Systems declare what they need in their
//! signature (`Res`, `ResMut`, `Option<Res>`, `If<..>`, `Single`); presence is validated
//! each time the system is about to run, and the outcome of a failed validation depends on
//! the parameter kind and on the app's error handler.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_plugins::support::{
    ChildRun, SCENARIO_TIMEOUT, check, header, print_trace, result, run_scenario, take_logs,
    take_trace, trace,
};

#[derive(Resource)]
struct Config {
    factor: u32,
}

#[derive(Resource, Default)]
struct Counter(u32);

/// A resource no plugin provides.
#[derive(Resource)]
struct Missing;

/// A second resource no plugin provides.
#[derive(Resource)]
struct AlsoMissing;

/// Inserted by a Startup system through `Commands`, i.e. after the app is assembled.
#[derive(Resource)]
struct InsertedAtStartup(u32);

#[derive(Component)]
struct Player(&'static str);

#[derive(Event)]
struct Ping;

/// An app whose plugins are finished, so `update()` behaves like a running app.
fn started_app() -> App {
    let mut app = App::new();
    app.finish();
    app.cleanup();
    app
}

pub fn scenario(name: &str) -> bool {
    match name {
        "3-res-missing" => {
            let mut app = started_app();
            app.add_systems(Update, |_missing: Res<Missing>| trace("system with Res<Missing> ran"));
            trace("add_systems returned");
            trace("calling app.update()");
            app.update();
            trace("app.update() returned");
        }
        "3-condition-missing" => {
            let mut app = started_app();
            app.add_systems(
                Update,
                (|| trace("guarded system ran")).run_if(|_missing: Res<Missing>| true),
            );
            trace("calling app.update()");
            app.update();
            trace("app.update() returned");
        }
        "3-observer-missing" => {
            let mut app = started_app();
            app.add_observer(|_ping: On<Ping>, _missing: Res<Missing>| trace("observer ran"));
            trace("calling trigger(Ping)");
            app.world_mut().trigger(Ping);
            trace("trigger(Ping) returned");
        }
        "3-error-handler-twice" => {
            let mut app = App::new();
            app.set_error_handler(bevy_ecs::error::warn);
            trace("first set_error_handler returned");
            app.set_error_handler(bevy_ecs::error::ignore);
            trace("second set_error_handler returned");
        }
        _ => return false,
    }
    true
}

fn reached(child: &ChildRun, marker: &str) -> bool {
    child.trace_lines().contains(&marker)
}

fn present_resources() {
    let mut app = started_app();
    app.insert_resource(Config { factor: 3 });
    app.init_resource::<Counter>();
    app.add_systems(Update, |config: Res<Config>, mut counter: ResMut<Counter>| {
        counter.0 += config.factor;
    });
    app.update();
    app.update();
    let value = app.world().resource::<Counter>().0;
    check(
        "3.1 Res and ResMut",
        value == 6,
        format!("Res<Config> read and ResMut<Counter> written on each update: counter = {value}"),
    );
}

fn optional_resource() {
    let mut app = started_app();
    app.add_systems(Update, |missing: Option<Res<Missing>>| {
        trace(format!("system ran, Option<Res<Missing>>::is_some() = {}", missing.is_some()));
    });
    app.update();
    app.insert_resource(Missing);
    app.update();
    let events = take_trace();
    print_trace("Option<Res<Missing>>: update, insert Missing, update", &events);
    check(
        "3.2 Option<Res<T>>",
        events
            == [
                "system ran, Option<Res<Missing>>::is_some() = false",
                "system ran, Option<Res<Missing>>::is_some() = true",
            ],
        "the system always runs and receives None while the resource is absent",
    );
}

fn if_wrapper() {
    let mut app = started_app();
    app.add_systems(Update, |_missing: If<Res<Missing>>| trace("system with If<Res<Missing>> ran"));
    app.update();
    let logs_while_missing = take_logs();
    app.insert_resource(Missing);
    app.update();
    let events = take_trace();
    print_trace("If<Res<Missing>>: update, insert Missing, update", &events);
    check(
        "3.3 If<Res<T>>",
        events == ["system with If<Res<Missing>> ran"] && logs_while_missing.is_empty(),
        "the system is skipped while the resource is absent, with no error and no log line",
    );
}

fn single_param() {
    let mut app = started_app();
    app.add_systems(Update, |player: Single<&Player>| {
        trace(format!("system with Single<&Player> ran for {}", player.0));
    });
    trace("update with 0 players");
    app.update();
    app.world_mut().spawn(Player("one"));
    trace("update with 1 player");
    app.update();
    app.world_mut().spawn(Player("two"));
    trace("update with 2 players");
    app.update();
    let events = take_trace();
    let logs = take_logs();
    print_trace("Single<&Player>", &events);
    check(
        "3.4 Single<D>",
        events
            == [
                "update with 0 players",
                "update with 1 player",
                "system with Single<&Player> ran for one",
                "update with 2 players",
            ]
            && logs.is_empty(),
        "runs only when exactly one entity matches; zero or several matches skip it silently",
    );
}

fn missing_resource_default_handler() {
    let child = run_scenario("3-res-missing", SCENARIO_TIMEOUT);
    child.print("Res<Missing> with the default error handler");
    let message = child.panic_headline().unwrap_or_default();
    check(
        "3.5 Res<T> missing, default handler",
        child.exit_code == Some(101)
            && message.contains("Resource does not exist")
            && reached(&child, "calling app.update()")
            && !reached(&child, "app.update() returned"),
        format!(
            "add_systems accepts it; the first app.update() that reaches the system panics \
             (BevyError severity Panic -> default match_severity handler -> panic): {message:?}"
        ),
    );
}

fn resource_provided_at_runtime() {
    let mut app = started_app();
    app.add_systems(Startup, |mut commands: Commands| {
        commands.insert_resource(InsertedAtStartup(7));
    });
    app.add_systems(Update, |late: Res<InsertedAtStartup>| {
        trace(format!("Update system reads InsertedAtStartup({})", late.0));
    });
    app.update();
    let events = take_trace();
    check(
        "3.6 resolution is at run time",
        events == ["Update system reads InsertedAtStartup(7)"],
        "a resource that does not exist when the system is added, but is inserted by a Startup \
         system before Update runs, satisfies Res<T>: nothing is resolved at registration",
    );
}

fn missing_resource_warn_handler() {
    let mut app = App::new();
    app.set_error_handler(bevy_ecs::error::warn);
    app.finish();
    app.cleanup();
    app.add_systems(
        Update,
        (
            |_missing: Res<Missing>| trace("system with Res<Missing> ran"),
            |_missing: ResMut<AlsoMissing>| trace("system with ResMut<AlsoMissing> ran"),
            || trace("unrelated system ran"),
        ),
    );
    app.update();
    app.update();
    let events = take_trace();
    let logs = take_logs();
    let warnings = logs
        .iter()
        .filter(|l| l.contains("Resource does not exist"))
        .count();
    check(
        "3.7 Res<T> missing, warn handler",
        events == ["unrelated system ran", "unrelated system ran"] && warnings == 4,
        format!(
            "with App::set_error_handler(warn) the failing systems are not run, one warning is \
             logged per failing system per update ({warnings} over 2 updates), the app continues"
        ),
    );
}

fn run_condition_params() {
    let mut app = started_app();
    app.add_systems(
        Update,
        (|| trace("guarded system ran")).run_if(resource_exists::<Missing>),
    );
    app.update();
    app.insert_resource(Missing);
    app.update();
    let events = take_trace();
    let guarded = events == ["guarded system ran"];

    let child = run_scenario("3-condition-missing", SCENARIO_TIMEOUT);
    child.print("run_if(|_: Res<Missing>| true) with the default error handler");
    let message = child.panic_headline().unwrap_or_default();
    check(
        "3.8 run conditions",
        guarded && child.exit_code == Some(101) && message.contains("run condition"),
        format!(
            "run_if(resource_exists::<T>) skips quietly; a condition that itself takes Res<T> \
             is validated like a system and panics: {message:?}"
        ),
    );
}

fn observer_params() {
    let child = run_scenario("3-observer-missing", SCENARIO_TIMEOUT);
    child.print("observer On<Ping> with Res<Missing>; trigger(Ping)");
    let message = child.panic_headline().unwrap_or_default();
    check(
        "3.9 observers",
        child.exit_code == Some(101)
            && message.contains("observer")
            && reached(&child, "calling trigger(Ping)")
            && !reached(&child, "trigger(Ping) returned"),
        format!("observer parameters are validated when the event fires: {message:?}"),
    );
}

fn error_handler_is_app_global() {
    let child = run_scenario("3-error-handler-twice", SCENARIO_TIMEOUT);
    let message = child.panic_headline().unwrap_or_default();
    check(
        "3.10 one error handler per app",
        child.exit_code == Some(101) && message.contains("set_error_handler"),
        format!(
            "the policy is app-wide and can be set once, so a plugin cannot choose its own: \
             {message:?}"
        ),
    );
}

pub fn run() {
    header("Check 3: dependency injection into systems");
    let executor = if cfg!(feature = "multi_threaded") {
        "multi-threaded"
    } else {
        "single-threaded"
    };
    let names = if cfg!(feature = "debug") {
        "type names kept (debug feature)"
    } else {
        "type names stripped (no debug feature)"
    };
    result("3.0 build", format!("{executor} executor, {names}"));
    present_resources();
    optional_resource();
    if_wrapper();
    single_param();
    missing_resource_default_handler();
    resource_provided_at_runtime();
    missing_resource_warn_handler();
    run_condition_params();
    observer_params();
    error_handler_is_app_global();
}

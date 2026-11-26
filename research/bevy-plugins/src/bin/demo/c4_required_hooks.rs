//! Check 4: required components as the analog of `di`'s `attach` (inserting a parent
//! component constructs its dependents on the same entity), and component hooks plus
//! lifecycle observers as the analogs of `when_ready` and teardown.

use bevy_app::prelude::*;
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use bevy_plugins::support::{
    SCENARIO_TIMEOUT, check, header, print_trace, result, run_scenario, take_trace, trace,
};

/// Builds a hook that records `hook <event> <component>`. The `#[component(on_* = ...)]`
/// attribute accepts a call that yields a closure and wraps it in a plain `fn`.
fn traced(event: &'static str, component: &'static str) -> impl Fn(DeferredWorld, HookContext) {
    move |_world, _context| trace(format!("hook {event} {component}"))
}

/// The "parent": inserting it inserts `Logger` and `Cache` (and through `Cache`, `Storage`),
/// like `attach::<Service, Logger>` and `attach::<Service, Cache>` in `di`.
#[derive(Component)]
#[require(Logger, Cache = Cache { capacity: 16 })]
#[component(
    on_add = traced("on_add", "Service"),
    on_insert = traced("on_insert", "Service"),
    on_discard = traced("on_discard", "Service"),
    on_remove = traced("on_remove", "Service"),
    on_despawn = traced("on_despawn", "Service")
)]
struct Service(u32);

#[derive(Component, Default)]
#[component(
    on_add = traced("on_add", "Logger"),
    on_insert = traced("on_insert", "Logger"),
    on_discard = traced("on_discard", "Logger"),
    on_remove = traced("on_remove", "Logger"),
    on_despawn = traced("on_despawn", "Logger")
)]
struct Logger;

#[derive(Component)]
#[require(Storage)]
#[component(
    on_add = traced("on_add", "Cache"),
    on_insert = traced("on_insert", "Cache"),
    on_discard = traced("on_discard", "Cache"),
    on_remove = traced("on_remove", "Cache"),
    on_despawn = traced("on_despawn", "Cache")
)]
struct Cache {
    capacity: u32,
}

#[derive(Component, Default)]
#[component(
    on_add = traced("on_add", "Storage"),
    on_insert = traced("on_insert", "Storage"),
    on_discard = traced("on_discard", "Storage"),
    on_remove = traced("on_remove", "Storage"),
    on_despawn = traced("on_despawn", "Storage")
)]
struct Storage;

// Drop records when a component value is actually destroyed, to compare with the hooks.
impl Drop for Service {
    fn drop(&mut self) {
        trace(format!("drop Service({})", self.0));
    }
}
impl Drop for Logger {
    fn drop(&mut self) {
        trace("drop Logger");
    }
}
impl Drop for Cache {
    fn drop(&mut self) {
        trace(format!("drop Cache(capacity={})", self.capacity));
    }
}
impl Drop for Storage {
    fn drop(&mut self) {
        trace("drop Storage");
    }
}

/// Added to `Service` at run time by another plugin, not by `Service`'s own derive.
#[derive(Component, Default)]
struct Metrics;

/// Registers `Metrics` as a requirement of a component it does not own.
struct MetricsPlugin;

impl Plugin for MetricsPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<Service, Metrics>();
    }
}

#[derive(Component, Default)]
#[require(CycleB)]
struct CycleA;

#[derive(Component, Default)]
#[require(CycleA)]
struct CycleB;

#[derive(Resource)]
struct Settings {
    label: &'static str,
}

/// Observers for all five lifecycle events of `Service`.
fn observe_service(world: &mut World) {
    world.add_observer(|_: On<Add<Service>>| trace("observer Add<Service>"));
    world.add_observer(|_: On<Insert<Service>>| trace("observer Insert<Service>"));
    world.add_observer(|_: On<Discard<Service>>| trace("observer Discard<Service>"));
    world.add_observer(|_: On<Remove<Service>>| trace("observer Remove<Service>"));
    world.add_observer(|_: On<Despawn<Service>>| trace("observer Despawn<Service>"));
}

pub fn scenario(name: &str) -> bool {
    match name {
        "4-require-cycle" => {
            let mut world = World::new();
            trace("calling spawn(CycleA)");
            world.spawn(CycleA);
            trace("spawn(CycleA) returned");
        }
        _ => return false,
    }
    true
}

fn has<C: Component>(world: &World, entity: Entity) -> bool {
    world.entity(entity).contains::<C>()
}

fn spawn_order() -> (World, Entity) {
    let mut world = World::new();
    observe_service(&mut world);
    trace("-- world.spawn(Service(1))");
    let entity = world.spawn(Service(1)).id();
    let events = take_trace();
    print_trace("spawn(Service(1)): Service requires Logger and Cache, Cache requires Storage", &events);
    let all_present = has::<Logger>(&world, entity)
        && world.entity(entity).get::<Cache>().is_some_and(|c| c.capacity == 16)
        && has::<Storage>(&world, entity);
    check(
        "4.1a required components",
        all_present,
        "spawning Service alone also inserted Logger (Default), Cache (value from #[require]) \
         and Storage (required by Cache, recursively)",
    );

    let hooks_added: Vec<&String> = events.iter().filter(|e| e.starts_with("hook on_add")).collect();
    let first_insert_hook = events.iter().position(|e| e.starts_with("hook on_insert"));
    let last_add_hook = events.iter().rposition(|e| e.starts_with("hook on_add"));
    let add_observer = events.iter().position(|e| e == "observer Add<Service>");
    let insert_observer = events.iter().position(|e| e == "observer Insert<Service>");
    let phases_ok = hooks_added.len() == 4
        && last_add_hook < add_observer
        && add_observer < first_insert_hook
        && first_insert_hook < insert_observer;
    check(
        "4.1b spawn order",
        phases_ok,
        "phase by phase for the whole bundle: on_add hooks of all four components, then Add \
         observers, then on_insert hooks of all four, then Insert observers",
    );
    let add_order: Vec<&str> = events
        .iter()
        .filter_map(|e| e.strip_prefix("hook on_add "))
        .collect();
    result(
        "4.1c order within a phase",
        format!(
            "{add_order:?}: the spawned component first, then the required ones; Storage \
             (required by Cache) ran before Cache, so there is no parent-before-child guarantee \
             among required components"
        ),
    );
    (world, entity)
}

fn explicit_value_wins() {
    let mut world = World::new();
    observe_service(&mut world);
    let entity = world.spawn((Service(2), Cache { capacity: 99 })).id();
    take_trace();
    let capacity = world.entity(entity).get::<Cache>().map(|c| c.capacity);
    check(
        "4.2 explicit value wins",
        capacity == Some(99) && has::<Storage>(&world, entity),
        "spawn((Service, Cache { capacity: 99 })) keeps the given Cache; only missing \
         requirements are constructed",
    );

    // Dropping the World tears the entity down without despawning it.
    drop(world);
    let events = take_trace();
    print_trace("drop(world) while the entity is alive", &events);
    check(
        "4.2b dropping the World",
        events.len() == 4 && events.iter().all(|e| e.starts_with("drop ")),
        "only the components' Drop impls run; no on_despawn/on_discard/on_remove hooks and no \
         observers, so lifecycle hooks are not a guaranteed teardown path at shutdown",
    );
}

fn replace_remove_despawn(mut world: World, entity: Entity) {
    trace("-- insert(Service(3)) on an entity that has Service(1)");
    world.entity_mut(entity).insert(Service(3));
    let events = take_trace();
    print_trace("insert(Service(3)) replaces Service(1)", &events);
    check(
        "4.3 replace",
        events
            == [
                "-- insert(Service(3)) on an entity that has Service(1)",
                "observer Discard<Service>",
                "hook on_discard Service",
                "drop Service(1)",
                "hook on_insert Service",
                "observer Insert<Service>",
            ],
        "re-inserting runs the Discard observer, then the on_discard hook (old value still \
         readable), drops the old value, then on_insert and the Insert observer; no Add, and \
         the required components are left untouched",
    );

    trace("-- remove::<Service>()");
    world.entity_mut(entity).remove::<Service>();
    let events = take_trace();
    print_trace("remove::<Service>()", &events);
    let kept = has::<Logger>(&world, entity) && has::<Cache>(&world, entity) && has::<Storage>(&world, entity);
    check(
        "4.4 remove keeps requirements",
        kept && events.last().is_some_and(|e| e == "drop Service(3)"),
        "removing Service runs Discard, on_discard, Remove, on_remove and drops it, but Logger, \
         Cache and Storage stay: required components are inserted with the parent, not owned \
         by it",
    );

    world.entity_mut(entity).insert(Service(4));
    take_trace();
    trace("-- despawn()");
    world.entity_mut(entity).despawn();
    let events = take_trace();
    print_trace("despawn() of an entity with Service, Logger, Cache, Storage", &events);
    let first = |prefix: &str| events.iter().position(|e| e.starts_with(prefix));
    let last = |prefix: &str| events.iter().rposition(|e| e.starts_with(prefix));
    let order_ok = first("observer Despawn") < first("hook on_despawn")
        && last("hook on_despawn") < first("observer Discard")
        && first("observer Discard") < first("hook on_discard")
        && last("hook on_discard") < first("observer Remove")
        && first("observer Remove") < first("hook on_remove")
        && last("hook on_remove") < first("drop ")
        && events.iter().filter(|e| e.starts_with("drop ")).count() == 4;
    check(
        "4.5 despawn order",
        order_ok,
        "despawn runs three phases over all components: Despawn, Discard, Remove; in each phase \
         the observers run before the hooks (mirror image of Add/Insert, where hooks run \
         first); the values are dropped after all phases",
    );
}

fn remove_with_requires() {
    let mut world = World::new();
    let entity = world.spawn(Service(5)).id();
    take_trace();
    world.entity_mut(entity).remove_with_requires::<Service>();
    take_trace();
    let left: Vec<&str> = [
        ("Service", has::<Service>(&world, entity)),
        ("Logger", has::<Logger>(&world, entity)),
        ("Cache", has::<Cache>(&world, entity)),
        ("Storage", has::<Storage>(&world, entity)),
    ]
    .into_iter()
    .filter(|(_, present)| *present)
    .map(|(name, _)| name)
    .collect();
    check(
        "4.6 remove_with_requires",
        left.is_empty(),
        format!(
            "remove_with_requires::<Service>() removes Service and its whole requirement tree; \
             left on the entity: {left:?}"
        ),
    );
}

fn hooks_and_observers_with_injection() {
    let mut world = World::new();
    world.insert_resource(Settings { label: "from Settings" });
    world.add_observer(
        |event: On<Add<Service>>, caches: Query<&Cache>, settings: Res<Settings>| {
            let capacity = caches.get(event.entity).map(|c| c.capacity).ok();
            trace(format!(
                "observer Add<Service>: Cache on the same entity = {capacity:?}, Res<Settings> = {}",
                settings.label
            ));
        },
    );
    world.spawn(Service(6));
    let events = take_trace();
    print_trace("observer On<Add<Service>> with Query<&Cache> and Res<Settings>", &events);
    check(
        "4.7 when_ready analog",
        events
            .iter()
            .any(|e| e == "observer Add<Service>: Cache on the same entity = Some(16), Res<Settings> = from Settings"),
        "an Add observer is a system: it gets resources and queries injected, and the required \
         components already exist when it runs",
    );
}

fn requirement_added_by_another_plugin() {
    let mut app = App::new();
    app.add_plugins(MetricsPlugin);
    let entity = app.world_mut().spawn(Service(7)).id();
    take_trace();
    let has_metrics = has::<Metrics>(app.world(), entity);

    let mut world = World::new();
    world.spawn(Service(8));
    take_trace();
    let late = world.try_register_required_components::<Service, Metrics>();
    let late_error = late.map_err(|e| e.to_string()).err().unwrap_or_default();
    check(
        "4.8 requirement registered by another plugin",
        has_metrics && late_error.contains("already exists"),
        format!(
            "MetricsPlugin's register_required_components::<Service, Metrics>() makes every new \
             Service carry Metrics; registering after Service was first inserted fails: \
             {late_error:?}"
        ),
    );
}

fn require_cycle() {
    let child = run_scenario("4-require-cycle", SCENARIO_TIMEOUT);
    child.print("#[require(CycleB)] CycleA, #[require(CycleA)] CycleB; spawn(CycleA)");
    let message = child.panic_headline().unwrap_or_default();
    check(
        "4.9 requirement cycle",
        child.exit_code == Some(101) && message.contains("Recursive required components"),
        format!("detected when the component is first registered (here: spawn): {message:?}"),
    );
}

pub fn run() {
    header("Check 4: required components, hooks and lifecycle observers");
    let (world, entity) = spawn_order();
    explicit_value_wins();
    replace_remove_despawn(world, entity);
    remove_with_requires();
    hooks_and_observers_with_injection();
    requirement_added_by_another_plugin();
    require_cycle();
    result(
        "4 summary",
        "#[require] gives attach-like construction (recursive, overridable, extendable by other \
         plugins before first use) but no attach-like lifetime: dependents outlive a removed \
         parent unless removed with remove_with_requires or the entity is despawned",
    );
}

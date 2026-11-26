//! Check 6: bridge analogs. In `di`, `bridge::<P1, P2, C>` creates a `C` whenever a `P1`
//! and a `P2` both exist. Here two plugins contribute resources (`ResA`, `ResB`) and
//! components (`CompA`, `CompB`, `Left`, `Right`), and several Bevy mechanisms make work
//! happen only while both sides coexist: run conditions and `If` (polling, per update), a
//! bridge plugin that decides in `finish` (once, at startup), resource and component
//! observers (push, immediate), and bridge entities owned by both sides through two
//! `linked_spawn` relationships (lifetime tied to both).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_plugins::support::{check, header, print_trace, result, take_trace, trace};

#[derive(Resource)]
struct ResA(u32);

#[derive(Resource)]
struct ResB(u32);

/// Built from `ResA` and `ResB` while both exist.
#[derive(Resource)]
struct ResBridge(u32);

#[derive(Component)]
struct CompA(u32);

#[derive(Component)]
struct CompB(u32);

/// Built from `CompA` and `CompB` while one entity has both.
#[derive(Component)]
struct PairBridge(u32);

struct PluginA;

impl Plugin for PluginA {
    fn build(&self, app: &mut App) {
        app.insert_resource(ResA(1));
    }
}

struct PluginB;

impl Plugin for PluginB {
    fn build(&self, app: &mut App) {
        app.insert_resource(ResB(2));
    }
}

/// Marks that `BridgePlugin` found both sides.
#[derive(Resource)]
struct BridgeActive;

/// Registers its bridge system only when both `PluginA` and `PluginB` are in the app.
/// Deciding in `finish` makes the decision independent of plugin add order.
struct BridgePlugin;

impl Plugin for BridgePlugin {
    fn build(&self, _app: &mut App) {}

    fn finish(&self, app: &mut App) {
        if app.is_plugin_added::<PluginA>() && app.is_plugin_added::<PluginB>() {
            app.insert_resource(BridgeActive);
            app.add_systems(Update, |a: Res<ResA>, b: Res<ResB>| {
                trace(format!("BridgePlugin system ran with A={} B={}", a.0, b.0));
            });
        }
    }
}

/// A `P1` instance in the cross-entity bridge.
#[derive(Component)]
struct Left(&'static str);

/// A `P2` instance in the cross-entity bridge.
#[derive(Component)]
struct Right(&'static str);

/// One bridge entity per coexisting (`Left`, `Right`) pair.
#[derive(Component)]
struct Bridge(String);

impl Drop for Bridge {
    fn drop(&mut self) {
        trace(format!("drop Bridge({})", self.0));
    }
}

// The bridge entity is owned by both sides: two relationships, both with linked_spawn,
// so despawning either side despawns the bridge.
#[derive(Component)]
#[relationship(relationship_target = LeftBridges)]
struct BridgeLeft(Entity);

#[derive(Component)]
#[relationship_target(relationship = BridgeLeft, linked_spawn)]
struct LeftBridges(Vec<Entity>);

#[derive(Component)]
#[relationship(relationship_target = RightBridges)]
struct BridgeRight(Entity);

#[derive(Component)]
#[relationship_target(relationship = BridgeRight, linked_spawn)]
struct RightBridges(Vec<Entity>);

fn started_app() -> App {
    let mut app = App::new();
    app.finish();
    app.cleanup();
    app
}

/// Records a label, applies a change to the world, and runs one update.
fn step(app: &mut App, label: &str, change: impl FnOnce(&mut World)) {
    trace(format!("-- {label}"));
    change(app.world_mut());
    app.update();
}

fn drive_resources(app: &mut App) {
    step(app, "update with ResA only", |w| w.insert_resource(ResA(1)));
    step(app, "update with ResA and ResB", |w| w.insert_resource(ResB(2)));
    step(app, "update with ResB only", |w| {
        w.remove_resource::<ResA>();
    });
}

fn run_condition_bridge() {
    let mut app = started_app();
    app.add_systems(
        Update,
        (|a: Res<ResA>, b: Res<ResB>| trace(format!("bridge system ran with A={} B={}", a.0, b.0)))
            .run_if(resource_exists::<ResA>.and_then(resource_exists::<ResB>)),
    );
    drive_resources(&mut app);
    let events = take_trace();
    print_trace("run_if(resource_exists::<ResA>.and_then(resource_exists::<ResB>))", &events);
    check(
        "6.1 run condition",
        events
            == [
                "-- update with ResA only",
                "-- update with ResA and ResB",
                "bridge system ran with A=1 B=2",
                "-- update with ResB only",
            ],
        "the system runs on exactly the updates where both resources exist (polled every \
         update; .and() does not exist in 0.20.1, the combinator is .and_then())",
    );
}

fn if_bridge() {
    let mut app = started_app();
    app.add_systems(Update, |If((a, b)): If<(Res<ResA>, Res<ResB>)>| {
        trace(format!("If<(Res<ResA>, Res<ResB>)> system ran with A={} B={}", a.0, b.0));
    });
    drive_resources(&mut app);
    let events = take_trace();
    check(
        "6.2 If<(Res<A>, Res<B>)>",
        events
            == [
                "-- update with ResA only",
                "-- update with ResA and ResB",
                "If<(Res<ResA>, Res<ResB>)> system ran with A=1 B=2",
                "-- update with ResB only",
            ],
        "wrapping a tuple of both dependencies in If skips the system unless both exist, with \
         no separate condition",
    );
}

/// Adds one combination of plugins to an app.
type AddPlugins = fn(&mut App);

fn plugin_level_bridge() {
    let combos: [(&str, AddPlugins); 3] = [
        ("PluginA, PluginB, BridgePlugin", |app| {
            app.add_plugins((PluginA, PluginB, BridgePlugin));
        }),
        ("BridgePlugin, PluginB, PluginA", |app| {
            app.add_plugins((BridgePlugin, PluginB, PluginA));
        }),
        ("PluginA, BridgePlugin", |app| {
            app.add_plugins((PluginA, BridgePlugin));
        }),
    ];
    let mut outcomes = Vec::new();
    for (label, add) in combos {
        let mut app = App::new();
        add(&mut app);
        app.finish();
        app.cleanup();
        app.update();
        let ran = take_trace().iter().any(|e| e.starts_with("BridgePlugin system ran"));
        let active = app.world().contains_resource::<BridgeActive>();
        println!("  [{label}] BridgeActive={active}, bridge system ran={ran}");
        outcomes.push(active && ran);
    }
    check(
        "6.3 bridge plugin decides in finish",
        outcomes == [true, true, false],
        "BridgePlugin registers its systems only when both plugins are present, whatever the \
         add order; with one side missing nothing is registered (decided once, at startup)",
    );
}

fn resource_observers() {
    let mut world = World::new();
    world.add_observer(|_: On<Add<ResA>>, a: Option<Res<ResA>>| {
        trace(format!("observer Add<ResA>: Res<ResA> visible = {}", a.is_some()));
    });
    world.add_observer(|_: On<Insert<ResA>>, a: Option<Res<ResA>>| {
        trace(format!("observer Insert<ResA>: Res<ResA> visible = {}", a.is_some()));
    });
    world.insert_resource(ResA(1));
    let events = take_trace();
    print_trace("observers on a resource type (resources are components in 0.20)", &events);
    check(
        "6.4a resource lifecycle observers",
        events
            == [
                "observer Add<ResA>: Res<ResA> visible = false",
                "observer Insert<ResA>: Res<ResA> visible = true",
            ],
        "lifecycle observers fire for resources, but inside Add<R> the resource is not yet \
         reachable through Res<R> (the resource index is updated by IsResource's on_insert \
         hook, which runs after the Add phase); Insert<R> observers see it",
    );

    let mut world = World::new();
    world.add_observer(
        |_: On<Insert<(ResA, ResB)>>,
         a: Option<Res<ResA>>,
         b: Option<Res<ResB>>,
         mut commands: Commands| match (a, b) {
            (Some(a), Some(b)) => {
                trace(format!("bridge observer: both present, ResBridge({})", a.0 + b.0));
                commands.insert_resource(ResBridge(a.0 + b.0));
            }
            _ => trace("bridge observer: other side missing"),
        },
    );
    world.add_observer(|_: On<Remove<(ResA, ResB)>>, mut commands: Commands| {
        trace("bridge observer: a side is being removed, removing ResBridge");
        commands.remove_resource::<ResBridge>();
    });
    let bridge = |world: &World| world.get_resource::<ResBridge>().map(|r| r.0);
    trace("-- insert ResA(1)");
    world.insert_resource(ResA(1));
    let after_a = bridge(&world);
    trace("-- insert ResB(2)");
    world.insert_resource(ResB(2));
    let after_b = bridge(&world);
    trace("-- insert ResA(10) (replace)");
    world.insert_resource(ResA(10));
    let after_replace = bridge(&world);
    trace("-- remove ResA");
    world.remove_resource::<ResA>();
    let after_remove = bridge(&world);
    let events = take_trace();
    print_trace("Insert<(ResA, ResB)> / Remove<(ResA, ResB)> observers maintain ResBridge", &events);
    check(
        "6.4b resource bridge by observers",
        after_a.is_none()
            && after_b == Some(3)
            && after_replace == Some(12)
            && after_remove.is_none(),
        format!(
            "ResBridge after insert A: {after_a:?}, after insert B: {after_b:?}, after replacing \
             A: {after_replace:?}, after removing A: {after_remove:?}; it exists exactly while \
             both do, updated immediately inside insert_resource/remove_resource (Insert, not \
             Add, because of 6.4a)"
        ),
    );
}

fn pair_inserted(
    event: On<Insert<(CompA, CompB)>>,
    pairs: Query<(&CompA, &CompB)>,
    mut commands: Commands,
) {
    match pairs.get(event.entity) {
        Ok((a, b)) => {
            trace(format!("pair observer: A={} B={}, inserting PairBridge", a.0, b.0));
            commands.entity(event.entity).insert(PairBridge(a.0 + b.0));
        }
        Err(_) => trace("pair observer: only one side present"),
    }
}

fn pair_removed(event: On<Remove<(CompA, CompB)>>, mut commands: Commands) {
    trace("pair observer: a side is being removed, removing PairBridge");
    commands.entity(event.entity).try_remove::<PairBridge>();
}

fn component_pair_observers() {
    let mut world = World::new();
    world.add_observer(pair_inserted);
    world.add_observer(pair_removed);
    let bridge = |world: &World, entity: Entity| world.entity(entity).get::<PairBridge>().map(|p| p.0);

    trace("-- spawn(CompA(1))");
    let entity = world.spawn(CompA(1)).id();
    let after_a = bridge(&world, entity);
    trace("-- insert(CompB(2))");
    world.entity_mut(entity).insert(CompB(2));
    let after_b = bridge(&world, entity);
    trace("-- remove::<CompA>()");
    world.entity_mut(entity).remove::<CompA>();
    let after_remove = bridge(&world, entity);
    trace("-- spawn((CompA(10), CompB(20))) in one bundle");
    let both = world.spawn((CompA(10), CompB(20))).id();
    let bundle_bridge = bridge(&world, both);
    let events = take_trace();
    print_trace("Insert<(CompA, CompB)> / Remove<(CompA, CompB)> observers", &events);
    let bundle_runs = events
        .iter()
        .skip_while(|e| !e.starts_with("-- spawn((CompA(10)"))
        .filter(|e| e.starts_with("pair observer"))
        .count();
    check(
        "6.5 component pair by observers",
        after_a.is_none() && after_b == Some(3) && after_remove.is_none() && bundle_bridge == Some(30),
        format!(
            "Insert<(CompA, CompB)> fires when either is inserted (OR, not AND), so the observer \
             checks for the other side itself; PairBridge appears and disappears immediately; \
             spawning both in one bundle ran the observer {bundle_runs} time(s)"
        ),
    );
}

/// Entities that still carry `PairBridge` but lost one side of the pair.
type BrokenPair = (With<PairBridge>, Or<(Without<CompA>, Without<CompB>)>);

fn component_pair_query() {
    let mut app = started_app();
    app.add_systems(
        Update,
        (
            |pairs: Query<(Entity, &CompA, &CompB), Without<PairBridge>>, mut commands: Commands| {
                for (entity, a, b) in &pairs {
                    commands.entity(entity).insert(PairBridge(a.0 + b.0));
                }
            },
            |broken: Query<Entity, BrokenPair>, mut commands: Commands| {
                for entity in &broken {
                    commands.entity(entity).remove::<PairBridge>();
                }
            },
        ),
    );
    let entity = app.world_mut().spawn((CompA(1), CompB(2))).id();
    let before_update = app.world().entity(entity).contains::<PairBridge>();
    app.update();
    let after_update = app.world().entity(entity).contains::<PairBridge>();
    app.world_mut().entity_mut(entity).remove::<CompB>();
    let after_remove = app.world().entity(entity).contains::<PairBridge>();
    app.update();
    let after_second_update = app.world().entity(entity).contains::<PairBridge>();
    check(
        "6.6 component pair by query",
        !before_update && after_update && after_remove && !after_second_update,
        "a Query<(&CompA, &CompB)> system only sees entities with both; the bridge component \
         lags by up to one update in each direction (stale between remove and next update)",
    );
}

fn on_left_added(
    event: On<Add<Left>>,
    lefts: Query<&Left>,
    rights: Query<(Entity, &Right)>,
    mut commands: Commands,
) {
    let left = lefts.get(event.entity).map_or("?", |l| l.0);
    for (right_entity, right) in &rights {
        commands.spawn((
            Bridge(format!("{left}+{}", right.0)),
            BridgeLeft(event.entity),
            BridgeRight(right_entity),
        ));
    }
}

fn on_right_added(
    event: On<Add<Right>>,
    rights: Query<&Right>,
    lefts: Query<(Entity, &Left)>,
    mut commands: Commands,
) {
    let right = rights.get(event.entity).map_or("?", |r| r.0);
    for (left_entity, left) in &lefts {
        commands.spawn((
            Bridge(format!("{}+{right}", left.0)),
            BridgeLeft(left_entity),
            BridgeRight(event.entity),
        ));
    }
}

fn bridges(world: &mut World) -> Vec<String> {
    let mut names: Vec<String> = world.query::<&Bridge>().iter(world).map(|b| b.0.clone()).collect();
    names.sort();
    names
}

fn bridge_entities_owned_by_both() {
    let mut world = World::new();
    world.add_observer(on_left_added);
    world.add_observer(on_right_added);
    let a1 = world.spawn(Left("a1")).id();
    world.spawn(Left("a2"));
    let b1 = world.spawn(Right("b1")).id();
    let after_b1 = bridges(&mut world);
    world.spawn(Right("b2"));
    let after_b2 = bridges(&mut world);
    trace("-- despawn(a1)");
    world.entity_mut(a1).despawn();
    let after_a1 = bridges(&mut world);
    trace("-- despawn(b1)");
    world.entity_mut(b1).despawn();
    let after_despawn_b1 = bridges(&mut world);
    let events = take_trace();
    print_trace("one Bridge entity per (Left, Right) pair, owned by both through linked_spawn", &events);
    println!("  bridges after spawning a1, a2, b1: {after_b1:?}");
    println!("  bridges after spawning b2:         {after_b2:?}");
    println!("  bridges after despawn(a1):         {after_a1:?}");
    println!("  bridges after despawn(b1):         {after_despawn_b1:?}");
    check(
        "6.7 bridge entities with two owners",
        after_b1 == ["a1+b1", "a2+b1"]
            && after_b2 == ["a1+b1", "a1+b2", "a2+b1", "a2+b2"]
            && after_a1 == ["a2+b1", "a2+b2"]
            && after_despawn_b1 == ["a2+b2"],
        "Add observers create one bridge per coexisting pair; despawning either side despawns \
         exactly the bridges it took part in: the di bridge lifetime (C lives while both P1 \
         and P2 live) at entity level",
    );
}

fn gated_observer() {
    let mut world = World::new();
    world.add_observer(pair_inserted.run_if(resource_exists::<BridgeActive>));
    let first = world.spawn((CompA(1), CompB(2))).id();
    let without_marker = world.entity(first).contains::<PairBridge>();
    world.insert_resource(BridgeActive);
    let second = world.spawn((CompA(3), CompB(4))).id();
    let with_marker = world.entity(second).contains::<PairBridge>();
    take_trace();
    check(
        "6.8 observer with a run condition",
        !without_marker && with_marker,
        "observers accept run_if in 0.20: the pair observer gated on resource_exists::<BridgeActive> \
         ignores pairs until the plugin-level bridge marker exists",
    );
}

pub fn run() {
    header("Check 6: bridges between plugins");
    run_condition_bridge();
    if_bridge();
    plugin_level_bridge();
    resource_observers();
    component_pair_observers();
    component_pair_query();
    bridge_entities_owned_by_both();
    gated_observer();
    result(
        "6 summary",
        "no built-in bridge primitive, but coexistence is expressible at three levels: \
         plugin presence in finish (once), resource/component presence per update (run_if, \
         If, queries) or immediately (Insert/Remove observers), and bridge lifetime through \
         two linked_spawn relationships",
    );
}

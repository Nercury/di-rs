//! Where a scope can sit in a Bevy app besides `NonSend` storage, and what the
//! take-out-and-lend-the-world pattern of the level events does to observers. Components,
//! resources and `Local` cannot hold a scope at all; the `compile_fail` examples in the
//! documentation of `game_core` pin that.

mod common;

use std::cell::RefCell;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::NonSendMarker;
use common::start;
use game_core::creatures::Spawn;
use game_core::level::{CurrentLevel, Level, TurnEnded};
use game_core::{AddMods, CorePlugin};

fn one_level() -> Vec<Level> {
    vec![Level {
        name: "Hall".to_string(),
        depth: 1,
        par_turns: 1,
        spawns: vec![Spawn::hostile("golem", 1000, None)],
    }]
}

fn core_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        CorePlugin {
            campaign: one_level(),
        },
    ));
    app
}

thread_local! {
    static HELD: RefCell<Option<di::Scope<Level>>> = const { RefCell::new(None) };
}

#[derive(Resource, Default)]
struct Seen(Vec<bool>);

/// A scope in a `thread_local` of the main thread, outside the `World`, is reachable from a
/// system that takes `NonSendMarker`, which pins it to the main thread as `NonSend` access
/// does. Without the marker the multi-threaded executor runs the system on a worker thread,
/// where the `thread_local` is empty: in the runs made for this example it never saw the scope.
#[test]
fn a_scope_outside_the_world_needs_a_system_pinned_to_its_thread() {
    let mut app = start(core_app());
    let mods = app.world().resource::<game_core::Mods>().clone();
    HELD.with(|held| *held.borrow_mut() = Some(mods.cx().create(one_level().remove(0))));
    app.init_resource::<Seen>()
        .add_systems(Update, |_: NonSendMarker, mut seen: ResMut<Seen>| {
            seen.0.push(HELD.with(|held| held.borrow().is_some()));
        });
    for _ in 0..20 {
        app.update();
    }
    assert_eq!(app.world().resource::<Seen>().0, [true; 20]);
    HELD.with(|held| held.borrow_mut().take());
}

#[derive(Component)]
struct Summoned;

/// A `di` plugin of this test: summons a `Summoned` entity at the end of every turn.
struct Summoner;

impl di::Plugin for Summoner {
    fn register(self, mods: &mut di::Builder) {
        mods.on_mut::<TurnEnded>(|_, _, args| {
            args.world.spawn(Summoned);
        });
    }
}

/// A `di` plugin that registers nothing.
struct Nothing;

impl di::Plugin for Nothing {
    fn register(self, _: &mut di::Builder) {}
}

/// The level events take the level's scope out of `NonSend` storage to lend the `World` to
/// their hooks. An observer that a hook triggers then finds no `CurrentLevel`: with
/// `NonSend<CurrentLevel>` as its parameter, Bevy's default error handler panics ("Non-send
/// data not found"); with `Option` it sees `None`.
#[test]
fn an_observer_triggered_by_a_level_hook_does_not_see_the_level() {
    let mut app = core_app();
    app.add_mods(Summoner);
    app.init_resource::<Seen>().add_observer(
        |_: On<Add<Summoned>>, level: Option<NonSend<CurrentLevel>>, mut seen: ResMut<Seen>| {
            seen.0.push(level.is_some());
        },
    );
    let mut app = start(app);
    app.update();
    app.update();
    assert_eq!(app.world().resource::<Seen>().0, [false, false]);
    assert!(app.world().contains_non_send::<CurrentLevel>());
}

/// The builder is a resource while plugins are built, so the lock that `di` checks at compile
/// time becomes a check at run time here.
#[test]
#[should_panic(expected = "the di registry is locked")]
fn registering_after_the_lock_panics() {
    let mut app = start(core_app());
    app.add_mods(Nothing);
}

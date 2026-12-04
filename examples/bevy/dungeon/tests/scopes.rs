//! What the scopes hold between updates, read from the `World` the way systems read them.

mod common;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use common::{run_to_exit, start};
use di::Scope;
use game_core::CorePlugin;
use game_core::creatures::{Creature, Sheets};
use game_core::items::{ItemId, Items, describe};
use game_core::level::{CurrentLevel, Level};
use game_core::{Journal, Mods};
use mod_achievements::{KillCount, Tracker};
use mod_community::{Grudge, Script};

fn current_level(app: &App) -> &CurrentLevel {
    app.world().non_send::<CurrentLevel>()
}

/// The tracker is created with each level and dropped with it, so the second level starts at
/// zero kills without a reset anywhere. The Bevy way, a component of the level's entity, does
/// the same, because that entity is despawned with the level.
#[test]
fn per_level_state_starts_fresh_on_every_level() {
    let mut app = start(dungeon::game(dungeon::SCRIPT));
    while !app.world().contains_non_send::<CurrentLevel>()
        || current_level(&app).scope.name == "Cellar"
    {
        app.update();
    }
    let level = current_level(&app);
    assert_eq!(level.scope.name, "Crypt");
    let tracker = Scope::child::<Tracker>(&level.scope).expect("mod_achievements is added");
    assert!(tracker.kills.is_empty());
    assert_eq!(tracker.turns, 0);
    let root = level.root;
    assert_eq!(app.world().get::<KillCount>(root).map(|k| k.0), Some(0));

    app.update();
    app.update();
    let level = current_level(&app);
    let tracker = Scope::child::<Tracker>(&level.scope).unwrap();
    assert_eq!(tracker.turns, 2);
    assert_eq!(
        tracker.kills.len() as u32,
        app.world().get::<KillCount>(root).unwrap().0
    );
}

/// The script of a level holds an `Rc`, which no component or resource could. Its mod may fail,
/// and the child is the `Script` itself: the Cellar has no section, which is a script without
/// rats.
#[test]
fn a_child_may_be_bound_to_its_thread() {
    let mut app = start(dungeon::game(dungeon::SCRIPT));
    app.update();
    let level = current_level(&app);
    let script = Scope::child::<Script>(&level.scope).expect("mod_community is added");
    assert_eq!(std::rc::Rc::strong_count(&script.interpreter), 1);
    assert_eq!(script.every, 0);
}

/// Every creature has a sheet while it lives, the hero across levels; the observers that
/// create and drop the sheets keep the side table in step with the entities.
#[test]
fn creature_sheets_follow_their_entities() {
    let mut app = start(dungeon::game(dungeon::SCRIPT));
    for _ in 0..12 {
        app.update();
        let mut creatures = app.world_mut().query::<(Entity, &Creature)>();
        let living: Vec<Entity> = creatures.iter(app.world()).map(|(e, _)| e).collect();
        let sheets = app.world().non_send::<Sheets>();
        assert_eq!(sheets.len(), living.len());
        for entity in living {
            let sheet = sheets.get(entity).expect("every creature has a sheet");
            assert_eq!(sheet.entity, entity);
            assert!(Scope::child::<Grudge>(sheet).is_some());
        }
    }
}

/// The base crate runs without any mod: the same plugin, an empty registry.
#[test]
fn the_base_game_runs_without_mods() {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        CorePlugin {
            campaign: dungeon::campaign(),
        },
    ));
    let mut app = start(app);
    run_to_exit(&mut app, 100);
    let journal = app.world().resource::<Journal>().take();
    assert_eq!(
        journal[..3],
        [
            "item dagger: Dagger dmg 2",
            "item club: Club dmg 2",
            "item fang: Fang dmg 1"
        ]
    );
    assert_eq!(
        journal.last().map(String::as_str),
        Some("campaign complete")
    );
}

/// `Hit` hooks run in registration order: the crit of `mod_weapons` doubles the damage of every
/// third hit, and the venom of `mod_status` adds a `Poisoned` component through the commands
/// that the event lends.
#[test]
fn hooks_of_two_mods_take_part_in_one_hit() {
    let mut app = start(dungeon::game(dungeon::SCRIPT));
    app.update();
    let mods = app.world().resource::<Mods>().clone();
    let items = app.world().non_send::<Items>();
    let dagger = items.get(ItemId("dagger")).unwrap();
    assert_eq!(dagger.damage, 3);
    assert_eq!(dagger.tags, ["weapon", "blade", "venom"]);
    // The hero and one goblin wield daggers, and a crit counts per item definition.
    assert_eq!(mod_weapons::crit_of(dagger).map(|c| c.hits), Some(2));
    assert_eq!(
        describe(dagger, mods.cx()),
        "dagger: Dagger dmg 3, crit every 3, poisons 2x1"
    );
    let mut poisoned = app
        .world_mut()
        .query_filtered::<&Creature, With<mod_status::Poisoned>>();
    assert_eq!(poisoned.iter(app.world()).count(), 2);
}

/// A scope keeps the parent as its mods left it. Playing a level again from that parent runs
/// every patch again: the rat king of `mod_community` is added twice. A restart has to start
/// from the level as the campaign wrote it.
///
/// Without a data file every level has a script without rats, so the Pit can be created. A
/// mod of `Level` may fail, so levels are created with `try_create`.
#[test]
fn restarting_from_a_patched_level_patches_it_twice() {
    let app = start(dungeon::game(""));
    let mods = app.world().resource::<Mods>().clone();
    let pit = dungeon::campaign().remove(2);
    let first = mods.cx().try_create(pit.clone()).unwrap();
    let kings = |level: &Level| level.spawns.iter().filter(|s| s.name == "rat king").count();
    assert_eq!(kings(&first), 1);
    let again = mods.cx().try_create(Scope::into_parent(first)).unwrap();
    assert_eq!(kings(&again), 2);
    assert_eq!(kings(&mods.cx().try_create(pit).unwrap()), 1);
}

//! Levels: plain data that mods patch when a level is entered, with state of mods that lives
//! exactly as long as the level is played.

use std::collections::VecDeque;

use bevy_app::AppExit;
use bevy_ecs::prelude::*;
use di::{EventMut, Scope};

use crate::creatures::{Creature, Spawn, spawn_creature};
use crate::{Journal, Mods};

/// A level as it is written down. Not an entity: a value that mods patch when it is entered.
#[derive(Clone, Debug)]
pub struct Level {
    pub name: String,
    /// 1 for the first level of a campaign.
    pub depth: u32,
    /// The number of turns a good player needs.
    pub par_turns: u32,
    pub spawns: Vec<Spawn>,
}

/// The levels still to play, in order.
#[derive(Resource)]
pub struct Campaign(pub VecDeque<Level>);

/// The level being played, with the children its mods attached. `NonSend` storage: the only
/// place in a `World` that takes a `!Send` value.
pub struct CurrentLevel {
    pub scope: Scope<Level>,
    pub turn: u32,
    /// The entity that stands for the level in the ECS: its creatures are `ChildOf` it, so
    /// despawning it despawns them.
    pub root: Entity,
}

/// The level as an entity, next to its scope: Bevy's own place for per-level state of mods,
/// as components on this entity.
#[derive(Component)]
pub struct LevelEntity {
    pub name: String,
}

/// What every level event lends its hooks: the whole `World`. The scope is outside the world
/// while the hooks run, so they can change anything in it, and spawn and despawn.
#[non_exhaustive]
pub struct LevelArgs<'a> {
    pub world: &'a mut World,
    /// Turns played on this level, the current one included.
    pub turn: u32,
    /// The level's entity, see [`CurrentLevel::root`].
    pub root: Entity,
}

/// Emitted once the level's creatures are spawned.
pub enum Entered {}

impl EventMut for Entered {
    type Parent = Level;
    type Args<'a> = LevelArgs<'a>;
}

/// Emitted at the end of every turn, before the game checks whether the level is cleared.
pub enum TurnEnded {}

impl EventMut for TurnEnded {
    type Parent = Level;
    type Args<'a> = LevelArgs<'a>;
}

/// Emitted when a cleared level is left, while its entities still exist. The level's scope
/// is dropped right after: a child's `Drop` gets neither the level nor the `World`, so what a
/// mod has to do with either when the level ends it does here.
pub enum Exiting {}

impl EventMut for Exiting {
    type Parent = Level;
    type Args<'a> = LevelArgs<'a>;
}

/// Creates the next level of the campaign through the registry, spawns its creatures under a
/// fresh level entity, emits [`Entered`] and makes it the [`CurrentLevel`]. Returns `false`
/// when the campaign is over.
///
/// A mod of `Level` may fail. Then the level cannot be entered: what the mods before the
/// failing one attached is dropped again, the error goes to the journal, and the campaign
/// goes on with the level after it.
pub fn enter_next_level(world: &mut World) -> bool {
    let mods = world.resource::<Mods>().clone();
    let cx = mods.cx();
    let mut scope = loop {
        let Some(level) = world.resource_mut::<Campaign>().0.pop_front() else {
            return false;
        };
        let name = level.name.clone();
        match cx.try_create(level) {
            Ok(scope) => break scope,
            Err(error) => world
                .resource::<Journal>()
                .push(format!("cannot enter {name}: {error}")),
        }
    };
    let root = world
        .spawn(LevelEntity {
            name: scope.name.clone(),
        })
        .id();
    for spawn in &scope.spawns {
        spawn_creature(world, spawn, Some(root));
    }
    world.resource::<Journal>().push(format!(
        "entered {} with {} creatures",
        scope.name,
        scope.spawns.len()
    ));
    cx.emit_mut::<Entered>(
        &mut scope,
        &mut LevelArgs {
            world,
            turn: 0,
            root,
        },
    );
    world.insert_non_send(CurrentLevel {
        scope,
        turn: 0,
        root,
    });
    true
}

/// Leaves the current level: emits [`Exiting`], despawns the level's entities, then drops the
/// scope, which drops the mods' children newest first and the level last.
pub fn exit_level(world: &mut World) {
    let Some(mut level) = world.remove_non_send::<CurrentLevel>() else {
        return;
    };
    let mods = world.resource::<Mods>().clone();
    mods.cx().emit_mut::<Exiting>(
        &mut level.scope,
        &mut LevelArgs {
            world,
            turn: level.turn,
            root: level.root,
        },
    );
    world.despawn(level.root);
    let name = level.scope.name.clone();
    let journal = world.resource::<Journal>().clone();
    journal.push(format!("dropping the scope of {name}"));
    drop(level);
    journal.push(format!("left {name}"));
}

/// The last system of a turn: emits [`TurnEnded`], and moves on to the next level once no
/// hostile creature of this one is alive. Writes `AppExit` after the last level.
pub fn end_turn(world: &mut World) {
    let Some(mut level) = world.remove_non_send::<CurrentLevel>() else {
        return;
    };
    level.turn += 1;
    let mods = world.resource::<Mods>().clone();
    mods.cx().emit_mut::<TurnEnded>(
        &mut level.scope,
        &mut LevelArgs {
            world,
            turn: level.turn,
            root: level.root,
        },
    );
    let mut creatures = world.query::<(&Creature, &ChildOf)>();
    let root = level.root;
    let cleared = !creatures
        .iter(world)
        .any(|(creature, parent)| parent.parent() == root && creature.hostile && creature.hp > 0);
    world.insert_non_send(level);
    if cleared {
        exit_level(world);
        if !enter_next_level(world) {
            world.resource::<Journal>().push("campaign complete");
            world.write_message(AppExit::Success);
        }
    }
}

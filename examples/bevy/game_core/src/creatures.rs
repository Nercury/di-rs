//! Creatures are entities. Combat runs as ordinary Bevy systems, with the item definitions'
//! scopes and the creatures' sheets taken from `NonSend` storage.
//!
//! A [`CreatureSheet`] is the attempt to give every creature a `di` parent, so that mods
//! attach per-creature state that need not be `Send + Sync`. Observers create a sheet when a
//! `Creature` is added and drop it when the entity is despawned.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use di::{EventMut, Scope};

use crate::items::{Hit, HitArgs, ItemId, Items};
use crate::{Journal, Mods};

#[derive(Component, Debug)]
pub struct Creature {
    pub name: String,
    pub hp: i32,
    pub hostile: bool,
    /// Added to the damage of every attack.
    pub bonus: i32,
}

#[derive(Component)]
pub struct Player;

#[derive(Component, Clone, Copy)]
pub struct Wielding(pub ItemId);

/// A creature as a level describes it.
#[derive(Clone, Debug)]
pub struct Spawn {
    pub name: String,
    pub hp: i32,
    pub hostile: bool,
    pub wields: Option<ItemId>,
}

impl Spawn {
    pub fn hostile(name: &str, hp: i32, wields: Option<&'static str>) -> Spawn {
        Spawn {
            name: name.to_string(),
            hp,
            hostile: true,
            wields: wields.map(ItemId),
        }
    }

    pub fn hero() -> Spawn {
        Spawn {
            name: "hero".to_string(),
            hp: 200,
            hostile: false,
            wields: Some(ItemId("dagger")),
        }
    }
}

/// Spawns a creature; a hostile one is a child of `level`, so it is despawned with the level.
pub fn spawn_creature(world: &mut World, spawn: &Spawn, level: Option<Entity>) -> Entity {
    let mut entity = world.spawn(Creature {
        name: spawn.name.clone(),
        hp: spawn.hp,
        hostile: spawn.hostile,
        bonus: 0,
    });
    if let Some(item) = spawn.wields {
        entity.insert(Wielding(item));
    }
    if spawn.hostile {
        if let Some(level) = level {
            entity.insert(ChildOf(level));
        }
    } else {
        entity.insert(Player);
    }
    entity.id()
}

#[derive(Message, Clone, Copy)]
pub struct Attack {
    pub attacker: Entity,
    pub target: Entity,
}

#[derive(Message, Clone)]
pub struct Died {
    pub name: String,
    pub hostile: bool,
}

/// The hero attacks the oldest living hostile; every living hostile attacks the hero.
pub fn choose_attacks(
    hero: Query<Entity, With<Player>>,
    creatures: Query<(Entity, &Creature)>,
    mut attacks: MessageWriter<Attack>,
) {
    let Ok(hero) = hero.single() else {
        return;
    };
    let mut hostiles: Vec<Entity> = creatures
        .iter()
        .filter(|(_, creature)| creature.hostile && creature.hp > 0)
        .map(|(entity, _)| entity)
        .collect();
    hostiles.sort();
    if let Some(&target) = hostiles.first() {
        attacks.write(Attack {
            attacker: hero,
            target,
        });
    }
    for attacker in hostiles {
        attacks.write(Attack {
            attacker,
            target: hero,
        });
    }
}

/// Lands every attack: emits [`Hit`] on the wielded item's scope, deals the damage and emits
/// [`Struck`] on the target's sheet. Takes two `NonSendMut`, so it runs on the main thread.
pub fn resolve_attacks(
    mods: Res<Mods>,
    mut items: NonSendMut<Items>,
    mut sheets: NonSendMut<Sheets>,
    mut attacks: MessageReader<Attack>,
    mut creatures: Query<(&mut Creature, Option<&Wielding>)>,
    mut commands: Commands,
) {
    let cx = mods.cx();
    for attack in attacks.read() {
        let Ok((attacker, wielding)) = creatures.get(attack.attacker) else {
            continue;
        };
        if attacker.hp <= 0 {
            continue;
        }
        let bonus = attacker.bonus;
        let wielding = wielding.copied();
        let mut damage = 1 + bonus;
        if let Some(item) = wielding.and_then(|Wielding(id)| items.get_mut(id)) {
            let mut commands = commands.reborrow();
            let mut hit = HitArgs {
                attacker: attack.attacker,
                target: attack.target,
                damage: item.damage + bonus,
                commands: &mut commands,
            };
            cx.emit_mut::<Hit>(item, &mut hit);
            damage = hit.damage;
        }
        let Ok((mut target, _)) = creatures.get_mut(attack.target) else {
            continue;
        };
        if target.hp <= 0 {
            continue;
        }
        target.hp -= damage;
        if let Some(sheet) = sheets.0.get_mut(&attack.target) {
            cx.emit_mut::<Struck>(
                sheet,
                &mut StruckArgs {
                    creature: &mut target,
                    damage,
                },
            );
        }
    }
}

/// Despawns dead creatures other than the hero and writes [`Died`] for each.
pub fn reap(
    creatures: Query<(Entity, &Creature), Without<Player>>,
    mut died: MessageWriter<Died>,
    mut commands: Commands,
    journal: Res<Journal>,
) {
    for (entity, creature) in &creatures {
        if creature.hp <= 0 {
            journal.push(format!("{} dies", creature.name));
            died.write(Died {
                name: creature.name.clone(),
                hostile: creature.hostile,
            });
            commands.entity(entity).despawn();
        }
    }
}

/// A creature as a `di` parent: created when a `Creature` is added to an entity, dropped when
/// that entity is despawned.
pub struct CreatureSheet {
    pub entity: Entity,
    pub name: String,
}

/// The sheets of all living creatures. A side table in `NonSend` storage, because a scope
/// cannot be a component.
#[derive(Default)]
pub struct Sheets(HashMap<Entity, Scope<CreatureSheet>>);

impl Sheets {
    pub fn get(&self, entity: Entity) -> Option<&Scope<CreatureSheet>> {
        self.0.get(&entity)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Emitted on a creature's sheet when the creature took damage.
pub enum Struck {}

impl EventMut for Struck {
    type Parent = CreatureSheet;
    type Args<'a> = StruckArgs<'a>;
}

/// Lends the creature's component, so that hooks change it without a query of their own.
#[non_exhaustive]
pub struct StruckArgs<'a> {
    pub creature: &'a mut Creature,
    pub damage: i32,
}

/// Creates the sheet of a creature as soon as it is added. The registry is reached through a
/// resource, so the `Cx` here starts at depth zero, even when the creature was spawned by a
/// hook that runs inside an emit.
pub fn open_sheet(
    add: On<Add<Creature>>,
    creatures: Query<&Creature>,
    mods: Res<Mods>,
    mut sheets: NonSendMut<Sheets>,
) {
    let entity = add.entity;
    let Ok(creature) = creatures.get(entity) else {
        return;
    };
    let sheet = mods.cx().create(CreatureSheet {
        entity,
        name: creature.name.clone(),
    });
    sheets.0.insert(entity, sheet);
}

/// Drops the sheet of a despawned creature, and with it what mods attached to it.
pub fn close_sheet(despawn: On<Despawn<Creature>>, mut sheets: NonSendMut<Sheets>) {
    sheets.0.remove(&despawn.entity);
}

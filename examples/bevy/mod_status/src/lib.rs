//! A mod crate for status effects. It shows both sides:
//!
//! - **`di` for item definitions:** daggers become venomous (a patch of `ItemDef` that writes
//!   a tag), and every venomous item gets a [`Venom`] child whose `Hit` hook poisons the target.
//! - **Bevy for per-creature state:** being poisoned is the component [`Poisoned`], inserted
//!   through the commands that `Hit` lends and ticked by an ordinary system. It runs in
//!   parallel with other systems, shows in queries and is removed with its entity: nothing
//!   about it needs `di`.

use std::fmt::Write;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use game_core::creatures::Creature;
use game_core::items::{Describe, Hit, ItemDef};
use game_core::{AddMods, TurnSet};

/// What a venomous item does to the creature it hits.
#[derive(Debug, Clone, Copy)]
pub struct Venom {
    pub turns: u32,
    pub per_turn: i32,
}

/// A creature that takes damage at the end of each of the next `turns` turns.
#[derive(Component, Debug)]
pub struct Poisoned {
    pub turns: u32,
    pub per_turn: i32,
}

pub struct StatusPlugin;

impl Plugin for StatusPlugin {
    fn build(&self, app: &mut App) {
        app.add_mods(StatusMods);
        app.add_systems(Update, tick_poison.in_set(TurnSet::Effects));
    }
}

/// The `di` mods of this crate.
pub struct StatusMods;

impl di::Plugin for StatusMods {
    fn register(self, mods: &mut di::Builder) {
        mods.attach(|_, item: &mut ItemDef| {
            if item.id.0 == "dagger" {
                item.tags.push("venom");
            }
        });
        mods.attach(|_, item: &mut ItemDef| {
            item.has_tag("venom").then_some(Venom {
                turns: 2,
                per_turn: 1,
            })
        })
        .on_mut::<Hit>(|_, _, venom, hit| {
            if let Some(venom) = venom {
                hit.commands.entity(hit.target).insert(Poisoned {
                    turns: venom.turns,
                    per_turn: venom.per_turn,
                });
            }
        })
        .on::<Describe>(|_, _, venom, out| {
            if let Some(venom) = venom {
                let _ = write!(out, ", poisons {}x{}", venom.turns, venom.per_turn);
            }
        });
    }
}

fn tick_poison(
    mut poisoned: Query<(Entity, &mut Creature, &mut Poisoned)>,
    mut commands: Commands,
) {
    for (entity, mut creature, mut poison) in &mut poisoned {
        creature.hp -= poison.per_turn;
        poison.turns -= 1;
        if poison.turns == 0 {
            commands.entity(entity).remove::<Poisoned>();
        }
    }
}

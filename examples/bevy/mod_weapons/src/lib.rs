//! A mod crate that works on item definitions and levels, none of which are entities.
//!
//! - adds an axe to the catalog (a patch of `Catalog`);
//! - sharpens every blade by one (a patch of `ItemDef`);
//! - gives every weapon a [`Crit`] that doubles every third hit made with it (a child of
//!   `ItemDef` with two hooks);
//! - arms unarmed hostiles on deeper levels (a patch of `Level`).

use std::fmt::Write;

use bevy_app::prelude::*;
use game_core::AddMods;
use game_core::items::{Catalog, Describe, Hit, ItemDef, ItemId};
use game_core::level::Level;

/// Counts the hits made with one weapon definition and doubles every `every`-th.
#[derive(Debug)]
pub struct Crit {
    pub every: u32,
    pub hits: u32,
}

/// The crit of an item, if it is a weapon.
///
/// The mod attaches a child to every item, because a constructor cannot decline to attach:
/// for an item that is no weapon the child is `None`, and it still takes an allocation.
pub fn crit_of(item: &di::Scope<ItemDef>) -> Option<&Crit> {
    di::Scope::child::<Option<Crit>>(item)?.as_ref()
}

pub struct WeaponsPlugin;

impl Plugin for WeaponsPlugin {
    fn build(&self, app: &mut App) {
        app.add_mods(WeaponMods);
    }
}

/// The `di` mods of this crate.
pub struct WeaponMods;

impl di::Plugin for WeaponMods {
    fn register(self, mods: &mut di::Builder) {
        mods.attach(|_, catalog: &mut Catalog| {
            catalog
                .items
                .push(ItemDef::new("axe", "Axe", 4, &["weapon"]));
        });
        mods.attach(|_, item: &mut ItemDef| {
            if item.has_tag("blade") {
                item.damage += 1;
            }
        });
        mods.attach(|_, item: &mut ItemDef| {
            item.has_tag("weapon").then_some(Crit { every: 3, hits: 0 })
        })
        .on_mut::<Hit>(|_, _, crit, hit| {
            if let Some(crit) = crit {
                crit.hits += 1;
                if crit.hits % crit.every == 0 {
                    hit.damage *= 2;
                }
            }
        })
        .on::<Describe>(|_, _, crit, out| {
            if let Some(crit) = crit {
                let _ = write!(out, ", crit every {}", crit.every);
            }
        });
        mods.attach(|_, level: &mut Level| {
            if level.depth >= 2 {
                for spawn in &mut level.spawns {
                    if spawn.hostile && spawn.wields.is_none() {
                        spawn.wields = Some(ItemId("club"));
                    }
                }
            }
        });
    }
}

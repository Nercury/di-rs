//! Item definitions: data, not entities. Many creatures wield one definition. Mods add items
//! by patching the [`Catalog`], change items by patching every [`ItemDef`], and attach state
//! to an item that takes part in its hits and descriptions.

use std::fmt::Write;

use bevy_ecs::prelude::*;
use di::{Cx, Event, EventMut, Scope};

/// The key of an item definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ItemId(pub &'static str);

#[derive(Clone, Debug)]
pub struct ItemDef {
    pub id: ItemId,
    pub name: String,
    pub damage: i32,
    /// Free-form tags that mods read and write: `weapon`, `blade`, `venom`.
    pub tags: Vec<&'static str>,
}

impl ItemDef {
    pub fn new(id: &'static str, name: &str, damage: i32, tags: &[&'static str]) -> ItemDef {
        ItemDef {
            id: ItemId(id),
            name: name.to_string(),
            damage,
            tags: tags.to_vec(),
        }
    }

    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.contains(&tag)
    }
}

/// Every item definition of the game, as one value created through the registry, so that mods
/// add items with a patch.
pub struct Catalog {
    pub items: Vec<ItemDef>,
}

impl Catalog {
    /// What the base game ships.
    pub fn base() -> Catalog {
        Catalog {
            items: vec![
                ItemDef::new("dagger", "Dagger", 2, &["weapon", "blade"]),
                ItemDef::new("club", "Club", 2, &["weapon"]),
                ItemDef::new("fang", "Fang", 1, &["venom"]),
            ],
        }
    }
}

/// The item definitions in play, each with the children of its mods. `NonSend` storage, as
/// any scope in a `World`.
pub struct Items(Vec<Scope<ItemDef>>);

impl Items {
    /// Creates the catalog through the registry, so that mods add their items, then every item
    /// definition, so that mods patch it and attach to it.
    pub fn build(cx: Cx<'_>, catalog: Catalog) -> Items {
        let catalog = Scope::into_parent(cx.create(catalog));
        Items(
            catalog
                .items
                .into_iter()
                .map(|item| cx.create(item))
                .collect(),
        )
    }

    pub fn get(&self, id: ItemId) -> Option<&Scope<ItemDef>> {
        self.0.iter().find(|item| item.id == id)
    }

    pub fn get_mut(&mut self, id: ItemId) -> Option<&mut Scope<ItemDef>> {
        self.0.iter_mut().find(|item| item.id == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Scope<ItemDef>> {
        self.0.iter()
    }
}

/// Emitted while an item is described. Hooks append to the text.
pub enum Describe {}

impl Event for Describe {
    type Parent = ItemDef;
    type Args<'a> = &'a mut String;
}

/// `<id>: <name> dmg <damage>` and what the mods add.
pub fn describe(item: &Scope<ItemDef>, cx: Cx<'_>) -> String {
    let mut out = String::new();
    let _ = write!(out, "{}: {} dmg {}", item.id.0, item.name, item.damage);
    cx.emit::<Describe>(item, &mut &mut out);
    out
}

/// Emitted when a creature hits another with this item, before the damage is dealt.
pub enum Hit {}

impl EventMut for Hit {
    type Parent = ItemDef;
    type Args<'a> = HitArgs<'a>;
}

#[non_exhaustive]
pub struct HitArgs<'a> {
    pub attacker: Entity,
    pub target: Entity,
    /// The damage that will be dealt; hooks may change it.
    pub damage: i32,
    /// The commands of the system that resolves the attack, for hooks that change entities.
    pub commands: &'a mut Commands<'a, 'a>,
}

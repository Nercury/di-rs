//! The base crate of a small turn-based dungeon game: plain types, the events of the values that
//! mods extend through `di`, the turn loop as Bevy systems, and the glue that runs `di`'s two
//! phases on Bevy's plugin lifecycle.
//!
//! It knows no mod. Mods are Bevy plugins in other crates. Each keeps its `di` mods in a type
//! that implements `di::Plugin`, adds a value of it in its `build` through
//! [`AddMods::add_mods`], and adds Bevy systems, components and observers as any Bevy plugin
//! does.
//!
//! What lives where:
//!
//! - **Values that are not entities** are `di` parents: a [`Level`](level::Level) while it is
//!   played, every [`ItemDef`](items::ItemDef), the [`Catalog`](items::Catalog) that mods add
//!   items to. Their scopes are `!Send`, so they sit in Bevy's `NonSend` storage
//!   ([`CurrentLevel`](level::CurrentLevel), [`Items`](items::Items)), and the systems that use
//!   them run on the main thread.
//! - **Entities** are creatures. Per-creature state of mods is a Bevy component where it can
//!   be. [`Sheets`](creatures::Sheets) tries the other way: a `di` parent per creature, kept in a
//!   `NonSend` map that observers fill and empty.
//! - **The registry** is a Bevy resource, [`Mods`]: it is `Send + Sync`.
//!
//! # Lifecycle
//!
//! `di` registers on a `Builder`, then locks it into a `Registry`. Here the builder is a
//! resource while plugins are built, and [`CorePlugin`] locks it in `cleanup`, which Bevy runs
//! after every plugin's `build` and `finish`. An app that drives itself with `App::update`
//! calls `finish` and `cleanup` itself first, as Bevy requires for its own plugins.
//!
//! # Where a scope can live
//!
//! A `Scope` is neither `Send` nor `Sync`. Bevy requires `Send + Sync` of components and
//! resources, and `Send` of a system's `Local`, so none of them can hold one:
//!
//! ```compile_fail,E0277
//! # use bevy_ecs::prelude::*;
//! # use game_core::level::Level;
//! #[derive(Component)]
//! struct LevelScope(di::Scope<Level>);
//! ```
//!
//! ```compile_fail,E0277
//! # use bevy_ecs::prelude::*;
//! # use game_core::level::Level;
//! #[derive(Resource)]
//! struct LevelScope(di::Scope<Level>);
//! ```
//!
//! ```compile_fail,E0277
//! # use bevy_ecs::prelude::*;
//! # use game_core::level::Level;
//! #[derive(Default)]
//! struct Held(Option<di::Scope<Level>>);
//! fn system(_held: Local<Held>) {}
//! # bevy_ecs::system::assert_is_system(system);
//! ```
//!
//! What remains is `NonSend` storage, one value per type per `World`; the stack of an
//! exclusive system, which takes a scope out of `NonSend` storage, lends the `World` to the
//! hooks and puts the scope back; and storage outside the `World` on the main thread, which
//! only systems pinned to that thread may touch (the tests of the `dungeon` crate show one).

use std::sync::{Arc, Mutex, PoisonError};

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use di::{Builder, Cx, Registry};

pub mod creatures;
pub mod items;
pub mod level;

/// The `di` builder while plugins are built. Private: mods reach it through
/// [`AddMods::add_mods`].
#[derive(Resource, Default)]
struct PendingMods(Builder);

/// The locked `di` registry. A resource like any other: a `Registry` is `Send + Sync`.
///
/// Kept in an `Arc`, because a `Cx` borrows the registry, and an exclusive system that lends
/// `&mut World` to hooks cannot also hold a borrow of a resource in that world. It clones the
/// handle out first.
#[derive(Resource, Clone)]
pub struct Mods(Arc<Registry>);

impl Mods {
    /// A context at depth zero.
    pub fn cx(&self) -> Cx<'_> {
        self.0.cx()
    }
}

/// Registration of `di` mods from a Bevy plugin.
pub trait AddMods {
    /// Adds the `di` plugin `mods` to the app's `di` builder, which runs its registration
    /// unless a `di` plugin of its type was added already. Mods run in the order of these
    /// calls, which is the order in which their Bevy plugins were added.
    ///
    /// # Panics
    ///
    /// If the registry is already locked, which [`CorePlugin`] does in `cleanup`; and as
    /// `di::Builder::add`.
    fn add_mods(&mut self, mods: impl di::Plugin) -> &mut Self;
}

impl AddMods for App {
    #[track_caller]
    fn add_mods(&mut self, mods: impl di::Plugin) -> &mut Self {
        assert!(
            !self.world().contains_resource::<Mods>(),
            "the di registry is locked: add mods in Plugin::build or Plugin::finish"
        );
        let mut pending = self.world_mut().get_resource_or_init::<PendingMods>();
        pending.0.add(mods);
        self
    }
}

/// Lines that the game and its mods write as things happen, the drops of mods' children among
/// them. A `Drop` impl gets no `World`, so what a child writes when it dies goes through a
/// handle it captured: an `Arc`, because registered closures are `Send + Sync`.
#[derive(Resource, Clone, Default, Debug)]
pub struct Journal(Arc<Mutex<Vec<String>>>);

impl Journal {
    pub fn push(&self, line: impl Into<String>) {
        self.lines().push(line.into());
    }

    /// Removes and returns the lines written so far.
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.lines())
    }

    fn lines(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The phases of a turn, in order. Mods put their systems into these sets.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum TurnSet {
    /// Creatures choose whom to attack.
    Act,
    /// Attacks land; `Hit` and `Struck` are emitted.
    Resolve,
    /// Effects that last over turns.
    Effects,
    /// Dead creatures are despawned and `Died` is written.
    Reap,
    /// Mods record what happened this turn.
    Record,
    /// `TurnEnded`; a cleared level is left and the next one entered.
    End,
}

/// The game itself. `campaign` is the list of levels, played in order.
pub struct CorePlugin {
    pub campaign: Vec<level::Level>,
}

impl Plugin for CorePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Journal>()
            .init_resource::<PendingMods>()
            .add_message::<creatures::Attack>()
            .add_message::<creatures::Died>()
            .insert_resource(level::Campaign(self.campaign.iter().cloned().collect()))
            .insert_non_send(creatures::Sheets::default())
            .configure_sets(
                Update,
                (
                    TurnSet::Act,
                    TurnSet::Resolve,
                    TurnSet::Effects,
                    TurnSet::Reap,
                    TurnSet::Record,
                    TurnSet::End,
                )
                    .chain(),
            )
            .add_systems(Startup, start_campaign)
            .add_systems(
                Update,
                (
                    creatures::choose_attacks.in_set(TurnSet::Act),
                    creatures::resolve_attacks.in_set(TurnSet::Resolve),
                    creatures::reap.in_set(TurnSet::Reap),
                    level::end_turn.in_set(TurnSet::End),
                ),
            )
            .add_observer(creatures::open_sheet)
            .add_observer(creatures::close_sheet);
    }

    fn cleanup(&self, app: &mut App) {
        let pending = app
            .world_mut()
            .remove_resource::<PendingMods>()
            .unwrap_or_default();
        app.insert_resource(Mods(Arc::new(pending.0.build())));
    }
}

/// Builds the item definitions, spawns the hero and enters the first level.
fn start_campaign(world: &mut World) {
    let mods = world.resource::<Mods>().clone();
    let cx = mods.cx();
    let items = items::Items::build(cx, items::Catalog::base());
    let journal = world.resource::<Journal>().clone();
    for item in items.iter() {
        journal.push(format!("item {}", items::describe(item, cx)));
    }
    world.insert_non_send(items);
    creatures::spawn_creature(world, &creatures::Spawn::hero(), None);
    level::enter_next_level(world);
}

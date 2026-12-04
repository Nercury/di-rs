//! A mod crate that keeps state per level and judges achievements when a level is left.
//!
//! The state is a [`Tracker`], a child of `Level`: it exists while the level is played and is
//! dropped with it, so it never has to be reset. A Bevy system of this crate fills it from
//! `Died` messages, reaching it by its type in the level's scope. The `Exiting` hook judges.
//!
//! The judging is open to other mods: the tracker holds an [`AchievementBook`], created
//! through the registry, so that other crates attach their own achievements to it and judge
//! them in a hook of [`Judge`]. The book's scope sits inside the tracker, and the tracker
//! forwards the event to it.
//!
//! Next to it, the same kill count kept the Bevy way: [`KillCount`] is required by the
//! level's entity and counted by another system. `Exiting` compares the two.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use di::{EventMut, Scope};
use game_core::creatures::Died;
use game_core::level::{CurrentLevel, Exiting, Level, LevelEntity, TurnEnded};
use game_core::{AddMods, Journal, TurnSet};

/// The achievements that can be won on a level. A parent: other mods add their entries with
/// a patch and judge them in a hook of [`Judge`].
pub struct AchievementBook {
    pub entries: Vec<&'static str>,
}

/// Emitted on the book when a level is left.
pub enum Judge {}

impl EventMut for Judge {
    type Parent = AchievementBook;
    type Args<'a> = JudgeArgs<'a>;
}

#[non_exhaustive]
pub struct JudgeArgs<'a> {
    pub level: &'a Level,
    pub turns: u32,
    /// The names of the hostiles killed on the level, in order.
    pub kills: &'a [String],
    /// Hooks push what was won.
    pub unlocked: &'a mut Vec<String>,
}

/// What this mod keeps per level.
pub struct Tracker {
    pub level: String,
    pub turns: u32,
    pub kills: Vec<String>,
    pub book: Scope<AchievementBook>,
    journal: Journal,
}

impl Drop for Tracker {
    fn drop(&mut self) {
        self.journal
            .push(format!("achievements: tracker of {} dropped", self.level));
    }
}

/// Every achievement won so far, in order.
#[derive(Resource, Default, Debug)]
pub struct Unlocked(pub Vec<String>);

/// The Bevy way to keep the kill count of a level: a component that the level's entity
/// requires, removed when that entity is despawned.
#[derive(Component, Default, Debug)]
pub struct KillCount(pub u32);

pub struct AchievementsPlugin;

impl Plugin for AchievementsPlugin {
    fn build(&self, app: &mut App) {
        let journal = app.world_mut().get_resource_or_init::<Journal>().clone();
        app.init_resource::<Unlocked>()
            .register_required_components::<LevelEntity, KillCount>()
            .add_systems(
                Update,
                (count_kills, count_kills_the_bevy_way).in_set(TurnSet::Record),
            )
            .add_mods(AchievementMods { journal });
    }
}

/// The `di` mods of this crate. `journal` receives what the trackers write when they drop.
pub struct AchievementMods {
    pub journal: Journal,
}

impl di::Plugin for AchievementMods {
    fn register(self, mods: &mut di::Builder) {
        let AchievementMods { journal } = self;
        mods.attach(|_, book: &mut AchievementBook| book.entries.push("Swift"));
        mods.attach(move |cx, level: &mut Level| Tracker {
                level: level.name.clone(),
                turns: 0,
                kills: Vec::new(),
                book: cx.create(AchievementBook {
                    entries: Vec::new(),
                }),
                journal: journal.clone(),
            })
            .on_mut::<TurnEnded>(|_, _, tracker, args| tracker.turns = args.turn)
            .on_mut::<Exiting>(|cx, level, tracker, args| {
                let mut unlocked = Vec::new();
                if tracker.turns <= level.par_turns {
                    unlocked.push(format!("Swift ({})", level.name));
                }
                cx.emit_mut::<Judge>(
                    &mut tracker.book,
                    &mut JudgeArgs {
                        level,
                        turns: tracker.turns,
                        kills: &tracker.kills,
                        unlocked: &mut unlocked,
                    },
                );
                let bevy_kills = args.world.get::<KillCount>(args.root).map_or(0, |k| k.0);
                let journal = args.world.resource::<Journal>();
                journal.push(format!(
                    "achievements: {} kills in {} turns on {} (the Bevy way counted {bevy_kills}), book {:?}",
                    tracker.kills.len(),
                    tracker.turns,
                    level.name,
                    tracker.book.entries,
                ));
                for won in &unlocked {
                    journal.push(format!("achievement unlocked: {won}"));
                }
                args.world.resource_mut::<Unlocked>().0.extend(unlocked);
            });
    }
}

/// The `di` way: the tracker is found by its type in the current level's scope. `NonSendMut`,
/// so this system runs on the main thread.
fn count_kills(mut died: MessageReader<Died>, level: Option<NonSendMut<CurrentLevel>>) {
    let Some(mut level) = level else {
        return;
    };
    let Some(tracker) = Scope::child_mut::<Tracker>(&mut level.scope) else {
        return;
    };
    for death in died.read().filter(|death| death.hostile) {
        tracker.kills.push(death.name.clone());
    }
}

/// The Bevy way: the count is a component of the level's entity.
fn count_kills_the_bevy_way(mut died: MessageReader<Died>, mut count: Query<&mut KillCount>) {
    let kills = died.read().filter(|death| death.hostile).count() as u32;
    if let Ok(mut count) = count.single_mut() {
        count.0 += kills;
    }
}

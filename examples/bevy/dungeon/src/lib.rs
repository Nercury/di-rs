//! A turn-based dungeon game whose content lives in separate crates, put together from Bevy
//! plugins that extend the game through `di`.
//!
//! - `game_core` is the base crate: levels, item definitions and creatures as plain types, the
//!   events of the values mods extend, the turn loop, and the glue that runs `di`'s
//!   registration in Bevy's plugin `build` and locks the registry in `cleanup`.
//! - `mod_weapons` patches item definitions and levels and attaches a crit counter to every
//!   weapon.
//! - `mod_status` makes daggers venomous through `di` and keeps the poisoning itself as a Bevy
//!   component, which is the better tool for per-entity state.
//! - `mod_achievements` keeps a tracker per level, a `di` child that dies with the level, next
//!   to the same count kept the Bevy way on the level's entity; it judges achievements in an
//!   achievement book that other mods extend.
//! - `mod_community` stands for a third-party mod: it reads a data file at run time, scripts
//!   rat arrivals per level with `!Send` interpreter state, gives creatures a grudge and adds
//!   an achievement to the book of `mod_achievements`.
//!
//! This crate is the main crate: the only one that names every plugin. [`game`] builds the
//! app; the binary runs it to the end of the campaign and prints the journal, which shows the
//! item definitions as the mods left them, every level, the achievements, and the order in
//! which each level's mods are dropped.
//!
//! ```text
//! cargo +stable run -p dungeon
//! cargo +stable test
//! ```

use bevy_app::prelude::*;
use game_core::CorePlugin;
use game_core::creatures::Spawn;
use game_core::level::Level;
use mod_achievements::AchievementsPlugin;
use mod_community::CommunityPlugin;
use mod_status::StatusPlugin;
use mod_weapons::WeaponsPlugin;

/// The data file of `mod_community`. The section of the Pit does not parse.
pub const SCRIPT: &str = "\
Crypt: rat every 1 up to 3
Pit: rat every three up to 2
";

/// The levels of the campaign as the base game writes them, before any mod patches them.
pub fn campaign() -> Vec<Level> {
    vec![
        Level {
            name: "Cellar".to_string(),
            depth: 1,
            par_turns: 4,
            spawns: vec![
                Spawn::hostile("goblin", 6, None),
                Spawn::hostile("goblin", 6, Some("dagger")),
            ],
        },
        Level {
            name: "Crypt".to_string(),
            depth: 2,
            par_turns: 6,
            spawns: vec![
                Spawn::hostile("skeleton", 10, None),
                Spawn::hostile("spider", 5, Some("fang")),
            ],
        },
        Level {
            name: "Pit".to_string(),
            depth: 3,
            par_turns: 8,
            spawns: vec![Spawn::hostile("ogre", 15, Some("axe"))],
        },
    ]
}

/// The game with every mod, in the order in which their mods run. `script` is the data file
/// of `mod_community`.
pub fn game(script: &str) -> App {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        CorePlugin {
            campaign: campaign(),
        },
        WeaponsPlugin,
        StatusPlugin,
        AchievementsPlugin,
        CommunityPlugin {
            script: script.to_string(),
        },
    ));
    app
}

//! A mod written by a third party against the base crate and against another mod,
//! `mod_achievements`. Its content comes from a data file that is read at run time.
//!
//! - **A script per level** (a child of `Level`): the data file says how often rats arrive on
//!   which level. The script spawns them in a `TurnEnded` hook, through the `World` that the
//!   event lends. Its state sits in an [`Interpreter`] behind an `Rc`, the way embedded script
//!   runtimes are usually bound to their thread: a child may be `!Send`.
//! - **A rat king** on deep levels (a patch of `Level`).
//! - **A grudge per creature** (a child of `CreatureSheet`): a creature struck three times
//!   gets angry and hits harder.
//! - **An achievement of its own** (a patch and a child of `AchievementBook`, the parent that
//!   `mod_achievements` defines).
//!
//! The script's constructor may fail: a level whose section of the data file does not parse
//! fails to be created, with a [`ScriptError`] inside the `di::Error`, and the base game
//! decides what that means for the campaign.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;

use bevy_app::prelude::*;
use game_core::creatures::{CreatureSheet, Spawn, Struck, spawn_creature};
use game_core::level::{Level, TurnEnded};
use game_core::{AddMods, Journal};
use mod_achievements::{AchievementBook, Judge};

/// The data file. Lines of `<level>: rat every <n> up to <m>`.
pub struct CommunityPlugin {
    pub script: String,
}

/// Stands for an embedded interpreter, which keeps its state behind `Rc` and `RefCell`.
#[derive(Debug, Default)]
pub struct Interpreter {
    pub globals: RefCell<Vec<(String, i64)>>,
}

/// The script of one level.
#[derive(Debug)]
pub struct Script {
    pub every: u32,
    pub up_to: u32,
    pub spawned: Cell<u32>,
    pub interpreter: Rc<Interpreter>,
    level: String,
    journal: Journal,
}

impl Drop for Script {
    fn drop(&mut self) {
        self.journal.push(format!(
            "community: script of {} dropped after {} rats",
            self.level,
            self.spawned.get()
        ));
    }
}

/// Why the script of a level cannot be read: the level and what is wrong with its section.
#[derive(Debug)]
pub struct ScriptError {
    pub level: String,
    pub problem: String,
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "no script on {}: {}", self.level, self.problem)
    }
}

impl std::error::Error for ScriptError {}

/// Parses the section of `level` from the data file. No section is no rats.
fn parse(script: &str, level: &str) -> Result<(u32, u32), String> {
    let Some(rule) = script
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.trim() == level)
        .map(|(_, rule)| rule.trim())
    else {
        return Ok((0, 0));
    };
    let words: Vec<&str> = rule.split_whitespace().collect();
    match words.as_slice() {
        ["rat", "every", every, "up", "to", up_to] => {
            let every = every.parse().map_err(|_| format!("bad number {every:?}"))?;
            let up_to = up_to.parse().map_err(|_| format!("bad number {up_to:?}"))?;
            if every == 0 {
                return Err("every 0".to_string());
            }
            Ok((every, up_to))
        }
        _ => Err(format!("cannot read {rule:?}")),
    }
}

/// Counts what a creature suffered. Plain state, kept on the creature's sheet.
#[derive(Debug, Default)]
pub struct Grudge {
    pub strikes: u32,
}

/// The rule of this mod's achievement, a child of the book that lives inside the tracker of
/// `mod_achievements`.
#[derive(Debug)]
pub struct Exterminator {
    pub rats: usize,
    journal: Journal,
}

impl Drop for Exterminator {
    fn drop(&mut self) {
        self.journal.push("community: exterminator rule dropped");
    }
}

impl Plugin for CommunityPlugin {
    fn build(&self, app: &mut App) {
        let journal = app.world_mut().get_resource_or_init::<Journal>().clone();
        app.add_mods(CommunityMods {
            script: self.script.clone(),
            journal,
        });
    }
}

/// The `di` mods of this crate. `script` is the data file; `journal` receives what the
/// children write when they drop.
pub struct CommunityMods {
    pub script: String,
    pub journal: Journal,
}

impl di::Plugin for CommunityMods {
    fn register(self, mods: &mut di::Builder) {
        let CommunityMods { script, journal } = self;
        mods.attach(|_, level: &mut Level| {
            if level.depth >= 3 {
                level
                    .spawns
                    .push(Spawn::hostile("rat king", 12, Some("fang")));
            }
        });
        let script_journal = journal.clone();
        mods.try_attach(move |_, level: &mut Level| {
            let (every, up_to) = parse(&script, &level.name).map_err(|problem| ScriptError {
                level: level.name.clone(),
                problem,
            })?;
            Ok::<_, ScriptError>(Script {
                every,
                up_to,
                spawned: Cell::new(0),
                interpreter: Rc::default(),
                level: level.name.clone(),
                journal: script_journal.clone(),
            })
        })
        .on_mut::<TurnEnded>(|_, _, script, args| {
            if script.every == 0 || script.spawned.get() >= script.up_to {
                return;
            }
            if args.turn % script.every == 0 {
                script.spawned.set(script.spawned.get() + 1);
                script
                    .interpreter
                    .globals
                    .borrow_mut()
                    .push(("turn".to_string(), i64::from(args.turn)));
                spawn_creature(
                    args.world,
                    &Spawn::hostile("rat", 2, Some("fang")),
                    Some(args.root),
                );
                args.world
                    .resource::<Journal>()
                    .push(format!("community: a rat arrives on turn {}", args.turn));
            }
        });
        let grudge_journal = journal.clone();
        mods.attach(|_, _: &mut CreatureSheet| Grudge::default())
            .on_mut::<Struck>(move |_, sheet, grudge, struck| {
                grudge.strikes += 1;
                if grudge.strikes == 3 && struck.creature.hp > 0 {
                    struck.creature.bonus += 1;
                    grudge_journal.push(format!("community: {} is enraged", sheet.name));
                }
            });
        mods.attach(move |_, book: &mut AchievementBook| {
            book.entries.push("Exterminator");
            Exterminator {
                rats: 3,
                journal: journal.clone(),
            }
        })
        .on_mut::<Judge>(|_, _, rule, judge| {
            let rats = judge.kills.iter().filter(|name| *name == "rat").count();
            if rats >= rule.rats {
                judge
                    .unlocked
                    .push(format!("Exterminator ({})", judge.level.name));
            }
        });
    }
}

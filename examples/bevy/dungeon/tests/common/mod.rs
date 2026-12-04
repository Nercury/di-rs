//! What the tests share: starting an app the way `App::run` would, and turning the crank.

#![allow(dead_code)]

use bevy_app::prelude::*;
use game_core::Journal;

/// Runs the lifecycle steps that `App::run` runs before the first update. `cleanup` is where
/// `CorePlugin` locks the `di` registry.
pub fn start(mut app: App) -> App {
    app.finish();
    app.cleanup();
    app
}

/// Updates until the app asks to exit, at most `turns` times. Returns how many updates ran.
pub fn run_to_exit(app: &mut App, turns: u32) -> u32 {
    for turn in 1..=turns {
        app.update();
        if app.should_exit().is_some() {
            return turn;
        }
    }
    panic!("the campaign did not end within {turns} turns");
}

pub fn journal(app: &App) -> Journal {
    app.world().resource::<Journal>().clone()
}

/// The position of the first line equal to `line`.
pub fn position(lines: &[String], line: &str) -> usize {
    lines
        .iter()
        .position(|l| l == line)
        .unwrap_or_else(|| panic!("no line {line:?} in {lines:#?}"))
}

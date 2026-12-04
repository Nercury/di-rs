//! Runs the campaign to its end and prints the journal. See the crate documentation of the
//! `dungeon` library.

use std::time::Duration;

use bevy_app::{AppExit, ScheduleRunnerPlugin};
use game_core::Journal;

fn main() -> AppExit {
    let mut app = dungeon::game(dungeon::SCRIPT);
    app.add_plugins(ScheduleRunnerPlugin::run_loop(Duration::ZERO));
    let journal = app.world_mut().get_resource_or_init::<Journal>().clone();
    let exit = app.run();
    for line in journal.take() {
        println!("{line}");
    }
    exit
}

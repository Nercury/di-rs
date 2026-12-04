//! The whole game, driven turn by turn.

mod common;

use common::{journal, position, run_to_exit, start};
use mod_achievements::Unlocked;

#[test]
fn the_campaign_ends_with_the_achievements_of_every_mod() {
    let mut app = start(dungeon::game(dungeon::SCRIPT));
    run_to_exit(&mut app, 100);
    assert_eq!(
        app.world().resource::<Unlocked>().0,
        ["Swift (Cellar)", "Swift (Crypt)", "Exterminator (Crypt)",]
    );
}

#[test]
fn the_item_definitions_are_described_as_the_mods_left_them() {
    let mut app = start(dungeon::game(dungeon::SCRIPT));
    app.update();
    let lines = journal(&app).take();
    assert_eq!(
        lines[..4],
        [
            "item dagger: Dagger dmg 3, crit every 3, poisons 2x1",
            "item club: Club dmg 2, crit every 3",
            "item fang: Fang dmg 1, poisons 2x1",
            "item axe: Axe dmg 4, crit every 3",
        ]
    );
}

/// When a level is left, its mods see it through `Exiting` while its entities exist; then its
/// scope drops the children newest first: the script of `mod_community`, then the tracker of
/// `mod_achievements`, and with the tracker the book it holds and the book's child, which
/// `mod_community` attached.
#[test]
fn a_level_is_torn_down_in_reverse_order_of_its_mods() {
    let mut app = start(dungeon::game(dungeon::SCRIPT));
    run_to_exit(&mut app, 100);
    let lines = journal(&app).take();
    let start = position(&lines, "dropping the scope of Crypt");
    assert_eq!(
        lines[start - 2..start + 5],
        [
            // Written by the `Exiting` hook of `mod_achievements`.
            "achievement unlocked: Swift (Crypt)",
            "achievement unlocked: Exterminator (Crypt)",
            // Written by `exit_level` after it despawned the level's entities.
            "dropping the scope of Crypt",
            "community: script of Crypt dropped after 3 rats",
            "achievements: tracker of Crypt dropped",
            "community: exterminator rule dropped",
            "left Crypt",
        ]
    );
}

/// The Pit's section of the data file does not parse, so the script's constructor fails and
/// the Pit cannot be created: the tracker of `mod_achievements`, attached before the script, is
/// dropped again with the book it holds, the error names the mod and its plugin, and the
/// campaign ends without the Pit.
#[test]
fn a_mod_whose_data_does_not_parse_keeps_its_level_from_being_entered() {
    let mut app = start(dungeon::game(dungeon::SCRIPT));
    run_to_exit(&mut app, 100);
    let lines = journal(&app).take();
    let left = position(&lines, "left Crypt");
    assert_eq!(
        lines[left + 1..left + 3],
        [
            "achievements: tracker of Pit dropped",
            "community: exterminator rule dropped",
        ]
    );
    let error = &lines[left + 3];
    assert!(
        error.starts_with("cannot enter Pit: creating `game_core::level::Level`: the mod that attaches `mod_community::Script` registered at "),
        "{error}"
    );
    assert!(
        error.ends_with(
            " by `mod_community::CommunityMods` failed: no script on Pit: bad number \"three\""
        ),
        "{error}"
    );
    assert_eq!(lines[left + 4..], ["campaign complete"]);
    assert!(!lines.iter().any(|l| l.starts_with("entered Pit")));
}

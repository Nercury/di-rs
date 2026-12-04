//! judge probe: what the two judge binaries share: the expected output and the verdict lines.
#![forbid(unsafe_code)]

use std::process::ExitCode;

pub const RENDERS: [&str; 3] = [
    "main 800x600 dark resizes=0 status[clock] autosave+backup:clean",
    "main 1024x768 dark resizes=1 status[clock] autosave+backup:dirty",
    "main 1024x768 dark resizes=1 status[clock] autosave+backup:clean",
];
pub const BY_TYPE: &str = "renders=3 dirty=false backup flushes=Some(1)";
pub const DROPS: [&str; 6] = [
    "backup: closed after 1 flushes",
    "autosave: closed after 3 renders",
    "clock dropped",
    "statusbar dropped",
    "logger: closed after 1 resizes",
    "window dropped",
];
/// What `into_parent` drops on a window that was neither resized nor rendered. The window itself
/// stays.
pub const INTO_PARENT: [&str; 5] = [
    "backup: closed after 0 flushes",
    "autosave: closed after 0 renders",
    "clock dropped",
    "statusbar dropped",
    "logger: closed after 0 resizes",
];

/// Prints what the earlier judge apps printed for the four candidates, then one `PASS` or `FAIL`
/// line per expectation.
pub fn report(renders: &[String; 3], by_type: &str, drops: &[String], into_parent: &[String]) -> ExitCode {
    for (index, render) in renders.iter().enumerate() {
        println!("render {}: {render}", index + 1);
    }
    println!("by type: {by_type}");
    for line in drops {
        println!("drop: {line}");
    }
    let mut failures = 0;
    let mut expect = |name: &str, got: &str, wanted: &str| {
        if got == wanted {
            println!("PASS {name}");
        } else {
            failures += 1;
            println!("FAIL {name}: got `{got}`, wanted `{wanted}`");
        }
    };
    for (index, render) in renders.iter().enumerate() {
        expect(&format!("render {}", index + 1), render, RENDERS[index]);
    }
    expect("by type", by_type, BY_TYPE);
    expect("drop order", &drops.join(" | "), &DROPS.join(" | "));
    expect("into_parent", &into_parent.join(" | "), &INTO_PARENT.join(" | "));
    if failures == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

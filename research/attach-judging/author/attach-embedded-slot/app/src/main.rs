//! The main crate of the editor scenario, and the checks of the embedded-slot build.
//!
//! Run: `cargo +stable run -p app`
//!
//! The app is the only crate that names every other crate. It runs each crate's registration in
//! the order theme, logger, status bar, clock, opens the window "main", renders it, resizes it
//! twice, renders again and drops it. Then it runs the checks and prints one line for each,
//! `PASS <id> <name>` or `FAIL <id> <name>: <why>`. It exits with 0 only if all of them pass.
//!
//! - `c1` to `c11` (`checks.rs`) are the checks every candidate build of this step has to pass:
//!   decoupling, a patch without a value, live state, a mod of a mod, dying with the parent, a
//!   parent nobody mods, a panicking constructor, a constructor that builds other parents, what
//!   the holder of a window can do, no `unsafe`, and order.
//! - `x1` to `x5` (`extras.rs`) check what is particular to this direction: a parent type that
//!   was not designed for mods, a parent with its own `Drop`, what a constructor sees while its
//!   parent is being built, lending the whole parent to a mod, and behaviour hooks on a parent
//!   that declares no contract.
//!
//! `c1` asks `cargo tree`, with the cargo that built the app, and prints three of its trees.
//!
//! Two kinds of claim are checked elsewhere. This crate forbids `unsafe` and so cannot count
//! allocations: that the theme mod (`c2`) and a parent without mods (`c6`) allocate nothing is
//! counted by `measure`, which exits with 1 if they do. What must not compile is in `fixtures`.

#![forbid(unsafe_code)]

mod checks;
mod extras;
mod support;

use std::process::ExitCode;

use di::Registry;
use editor_core::probe::Sink;
use support::{Outcome, cargo_tree, lines};

/// What the scenario showed while it ran.
pub struct Scenario {
    pub first: String,
    pub second: String,
    pub after_drop: Vec<String>,
}

/// Registers the four mods, opens the window "main", uses it and drops it.
fn scenario() -> Scenario {
    let sink = Sink::default();

    // The app is the one place that names every crate. Each crate adds its own mods.
    let mut registry = Registry::new();
    mod_theme::register(&mut registry);
    mod_logger::register(&mut registry, Some(sink.clone()));
    mod_statusbar::register(&mut registry, Some(sink.clone()));
    mod_clock::register(&mut registry, Some(sink.clone()));

    let mut window = editor_core::open_window(&registry, "main");
    window.observe_drop(&sink);
    let first = window.render();
    window.resize(1024, 768);
    window.resize(640, 480);
    let second = window.render();
    drop(window);

    Scenario { first, second, after_drop: lines(&sink) }
}

fn main() -> ExitCode {
    let scenario = scenario();
    println!("scenario: theme, logger, statusbar and clock registered, window \"main\"");
    println!("  first render : {}", scenario.first);
    println!("  second render: {}", scenario.second);
    println!("  after drop   : {}", scenario.after_drop.join(" | "));

    for package in ["core", "mod-clock", "app"] {
        println!("cargo tree --package {package} --edges normal");
        match cargo_tree(&["--package", package, "--edges", "normal"]) {
            Ok(tree) => tree.lines().for_each(|line| println!("  {line}")),
            Err(why) => println!("  {why}"),
        }
    }

    let checks: [(&str, &str, &dyn Fn() -> Outcome); 16] = [
        ("c1", "decoupling", &checks::c1_decoupling),
        ("c2", "patch", &|| checks::c2_patch(&scenario)),
        ("c3", "live state", &|| checks::c3_live_state(&scenario)),
        ("c4", "nested", &|| checks::c4_nested(&scenario)),
        ("c5", "dying", &|| checks::c5_dying(&scenario)),
        ("c6", "unused costs nothing", &checks::c6_unused),
        ("c7", "panic safety", &checks::c7_panic_safety),
        ("c8", "re-entrancy", &checks::c8_reentrancy),
        ("c9", "access", &checks::c9_access),
        ("c10", "no unsafe", &checks::c10_no_unsafe),
        ("c11", "order", &checks::c11_order),
        ("x1", "foreign parent", &extras::x1_foreign_parent),
        ("x2", "parent with drop", &extras::x2_parent_with_drop),
        ("x3", "during build", &extras::x3_during_build),
        ("x4", "lend", &extras::x4_lend),
        ("x5", "hooks without contract", &extras::x5_hooks_without_contract),
    ];
    let mut failed = false;
    for (id, name, check) in checks {
        match check() {
            Ok(()) => println!("PASS {id} {name}"),
            Err(why) => {
                failed = true;
                println!("FAIL {id} {name}: {why}");
            }
        }
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

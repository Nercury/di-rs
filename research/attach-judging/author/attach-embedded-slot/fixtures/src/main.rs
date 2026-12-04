//! Runs the must-not-compile fixtures of `src/lib.rs` and prints what the compiler says.
//!
//! Run: `cargo +stable run -p fixtures`
//!
//! The control is `cargo check -p fixtures --lib`, which has to succeed. Then each case is
//! checked with its feature, which has to fail with the expected error code and message. Stable
//! rustdoc ignores the error code of a `compile_fail` doctest, so the cases are checked here.

#![forbid(unsafe_code)]

use std::process::{Command, ExitCode};

struct Case {
    feature: &'static str,
    code: &'static str,
    /// Text the compiler's message has to contain.
    says: &'static str,
}

const CASES: [Case; 6] = [
    Case {
        feature: "not_a_mod",
        code: "E0277",
        says: "the trait bound `not_a_mod::Gadget: WindowMod` is not satisfied",
    },
    Case {
        feature: "undeclared_contract",
        code: "E0277",
        says: "`(dyn Plugin + 'static)` is not a contract that admits a `undeclared_contract::Gadget`",
    },
    Case { feature: "whole_parent", code: "E0499", says: "cannot borrow `*self` as mutable more than once at a time" },
    Case { feature: "forged_slot", code: "E0624", says: "associated function `new` is private" },
    Case { feature: "slotless_parent", code: "E0277", says: "`String` has no slot for mods" },
    Case { feature: "not_send", code: "E0277", says: "`(dyn Chore + 'static)` cannot be sent between threads safely" },
];

/// Runs `cargo check` on the fixture library and returns whether it succeeded, and its stderr.
fn check(feature: Option<&str>) -> (bool, String) {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let manifest = concat!(env!("CARGO_MANIFEST_DIR"), "/../Cargo.toml");
    let mut command = Command::new(cargo);
    command.args([
        "check",
        "--offline",
        "--color",
        "never",
        "--manifest-path",
        manifest,
        "--package",
        "fixtures",
        "--lib",
    ]);
    if let Some(feature) = feature {
        command.args(["--features", feature]);
    }
    match command.output() {
        Ok(output) => (output.status.success(), String::from_utf8_lossy(&output.stderr).into_owned()),
        Err(error) => (false, format!("cannot run cargo: {error}")),
    }
}

/// The compiler's errors without cargo's progress lines around them.
fn errors(stderr: &str) -> impl Iterator<Item = &str> {
    stderr
        .lines()
        .skip_while(|line| !line.starts_with("error"))
        .take_while(|line| !line.starts_with("error: could not compile") && !line.starts_with("For more information"))
}

fn main() -> ExitCode {
    let mut failed = false;

    let (compiled, stderr) = check(None);
    if compiled {
        println!("PASS control: without a feature every fixture compiles");
    } else {
        failed = true;
        println!("FAIL control: the fixtures do not compile without a feature");
        stderr.lines().for_each(|line| println!("    {line}"));
    }

    for Case { feature, code, says } in CASES {
        let (compiled, stderr) = check(Some(feature));
        let expected = !compiled && stderr.contains(&format!("error[{code}]")) && stderr.contains(says);
        if expected {
            println!("PASS {feature}: rejected with {code}");
        } else {
            failed = true;
            println!("FAIL {feature}: expected {code} saying \"{says}\"");
        }
        errors(&stderr).for_each(|line| println!("    {line}"));
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

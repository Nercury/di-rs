//! Runs the must-not-compile fixtures of this package's library.
//!
//! Run: `cargo +stable run -p compile-checks`.
//!
//! For each fixture, `cargo check` builds the library twice with the toolchain that built this
//! program: once without features (the control forms, which must compile) and once with the
//! fixture's feature (which must fail with the expected error code). A fixture passes only if
//! both happen, so a mistake elsewhere in a fixture cannot pass as the rejection. The compiler
//! output of the rejected build is printed in full.

#![forbid(unsafe_code)]

use std::process::Command;

/// Fixture name (also its feature) and the error code its rejected form must produce.
const FIXTURES: [(&str, &str); 5] = [
    ("scope_is_not_send", "E0277"),
    ("component_outlives_scope", "E0505"),
    ("emit_while_borrowed", "E0499"),
    ("borrowed_parent", "E0597"),
    ("foreign_emit", "E0639"),
];

/// Type-checks the fixture library with the given features. Returns success and the diagnostics.
fn check(features: &str) -> (bool, String) {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let output = Command::new(cargo)
        .args(["check", "--quiet", "--color", "never", "--lib", "--manifest-path"])
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .args(["--features", features])
        .output()
        .expect("cargo runs");
    (output.status.success(), String::from_utf8_lossy(&output.stderr).into_owned())
}

fn main() {
    let (control, diagnostics) = check("");
    if !control {
        println!(
            "FAIL control: the fixtures do not compile in their control forms
{diagnostics}"
        );
        std::process::exit(1);
    }
    println!("PASS control: every fixture compiles in its control form");

    let mut failed = false;
    for (fixture, code) in FIXTURES {
        let (compiled, diagnostics) = check(fixture);
        let rejected = !compiled && diagnostics.contains(&format!("error[{code}]"));
        failed |= !rejected;
        let verdict = if rejected { "PASS" } else { "FAIL" };
        println!(
            "{verdict} {fixture}: expected {code}, the build {}",
            if compiled { "compiled" } else { "was rejected" }
        );
        for line in diagnostics.lines() {
            println!("    {line}");
        }
    }
    if failed {
        std::process::exit(1);
    }
}

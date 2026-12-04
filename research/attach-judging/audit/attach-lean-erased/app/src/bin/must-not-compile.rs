//! Uses of `di` that must not compile. Run: `cargo +stable run -p app --bin must-not-compile`.
//!
//! Each check compiles one single-file crate from `app/fixtures/` twice with `rustc`: as written,
//! which must be rejected with the expected error, and with `--cfg control`, a minimally different
//! form that must compile. Requiring both keeps an unrelated mistake in a fixture from passing as
//! the expected rejection. The fixtures include `di/src/lib.rs` as a module with `#[path]` (the
//! last one includes the thread-mode sketch instead), so they need no build of the workspace. The
//! compiler's output for the rejected form is printed.
//!
//! `rustc` is taken from `PATH`; under `cargo +stable run` rustup resolves it to the same stable
//! toolchain. The version in use is printed with each check.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

struct Check {
    name: &'static str,
    /// File name inside `app/fixtures/`.
    fixture: &'static str,
    /// Texts the output of the rejected build must contain.
    expect: &'static [&'static str],
}

const CHECKS: [Check; 4] = [
    Check {
        name: "a scope and a registry are not Send",
        fixture: "scope_is_not_send.rs",
        expect: &[
            "error[E0277]: `(dyn Any + 'static)` cannot be sent between threads safely",
            "within the type `di::Scope<String>`",
            "within the type `Registry`",
        ],
    },
    Check {
        name: "no registration after build",
        fixture: "no_attach_after_build.rs",
        expect: &["error[E0599]: no method named `attach` found for struct `Registry`"],
    },
    Check {
        name: "a child cannot borrow from its parent",
        fixture: "child_cannot_borrow_parent.rs",
        expect: &["error: lifetime may not live long enough"],
    },
    Check {
        name: "sketch: the cross-thread mode rejects an Rc child",
        fixture: "shared_mode_rejects_rc_child.rs",
        expect: &[
            "error[E0277]: the trait bound `Rc<u32>: ChildOf<Shared>` is not satisfied",
            "the trait `Send` is not implemented for `Rc<u32>`",
        ],
    },
];

/// Compiles a fixture to metadata only; returns whether it compiled, and the compiler's stderr.
fn compile(fixture: &str, out_dir: &Path, control: bool) -> (bool, String) {
    let stem = fixture.trim_end_matches(".rs");
    let out = out_dir.join(format!("{stem}-{}.rmeta", if control { "control" } else { "rejected" }));
    let mut command = Command::new("rustc");
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.args(["--edition", "2024", "--crate-type", "lib", "--emit", "metadata", "--color", "never"]);
    if control {
        command.args(["--cfg", "control"]);
    }
    command.arg("-o").arg(out).arg(Path::new("fixtures").join(fixture));
    match command.output() {
        Ok(output) => (output.status.success(), String::from_utf8_lossy(&output.stderr).into_owned()),
        Err(error) => (false, format!("rustc did not start: {error}")),
    }
}

fn main() -> ExitCode {
    let out_dir: PathBuf = std::env::current_exe().expect("path of this binary").with_file_name("must-not-compile-out");
    std::fs::create_dir_all(&out_dir).expect("create the output directory");
    let version = Command::new("rustc")
        .arg("-V")
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string());
    let version = version.unwrap_or_else(|error| format!("rustc did not start: {error}"));

    let mut failures = 0;
    for check in &CHECKS {
        let (rejected_compiled, rejected_output) = compile(check.fixture, &out_dir, false);
        let (control_compiled, control_output) = compile(check.fixture, &out_dir, true);
        let missing: Vec<&str> = check.expect.iter().copied().filter(|text| !rejected_output.contains(text)).collect();
        let verdict = if rejected_compiled {
            Err("the form that must be rejected compiled".to_string())
        } else if !missing.is_empty() {
            Err(format!("rejected, but the compiler output lacks {missing:?}"))
        } else if !control_compiled {
            Err("rejected as expected, but the control did not compile".to_string())
        } else {
            Ok(())
        };
        match &verdict {
            Ok(()) => println!("PASS {}: rejected with the expected error; the control compiles", check.name),
            Err(why) => {
                failures += 1;
                println!("FAIL {}: {why}", check.name);
            }
        }
        println!("    fixture: app/fixtures/{} ({version}, --edition 2024; control adds --cfg control)", check.fixture);
        println!("    compiler output of the rejected form:");
        for line in rejected_output.lines() {
            println!("    | {line}");
        }
        if !control_compiled {
            println!("    compiler output of the control:");
            for line in control_output.lines() {
                println!("    | {line}");
            }
        }
    }
    if failures == 0 {
        ExitCode::SUCCESS
    } else {
        println!("{failures} check(s) failed");
        ExitCode::FAILURE
    }
}

//! Runs the must-not-compile cases of the `fixtures` package and prints what the compiler says.
//!
//! Run: `cargo +stable run -p diagnostics` and `cargo +nightly run -p diagnostics` (nightly 1.102
//! uses the next trait solver). `-- <name>` runs one case, `-- --brief` omits the compiler output.
//!
//! Every binary of `fixtures` is one case in two forms, selected by the package's `control`
//! feature: without the feature it is the code the claim says is rejected, with it a minimal
//! variation that compiles. A case passes only if the rejected form fails with the expected error
//! text and the control compiles, so a typo in a fixture cannot pass as a rejection. Both forms
//! are checked with the cargo that runs this binary (`$CARGO`), so the toolchain is the one given
//! to the outer `cargo +<toolchain> run`. The workspace path in the output is shown as `$WS`.

#![forbid(unsafe_code)]

use std::path::Path;
use std::process::Command;

struct Case {
    /// Binary name in `fixtures/src/bin`.
    name: &'static str,
    /// What the rejected form does.
    claim: &'static str,
    /// Text the rejected form's output must contain on stable.
    stable: &'static str,
    /// The same for nightly, when it differs.
    nightly: Option<&'static str>,
}

const CASES: &[Case] = &[
    Case {
        name: "missing_parent",
        claim: "creating a parent type that no registration declared",
        stable: "error[E0277]: `Window` is not a parent type of this registry",
        nightly: None,
    },
    Case {
        name: "missing_nested_parent",
        claim: "a mod creates a parent type that no registration declared",
        stable: "error[E0277]: `Gadget` is not a parent type of this registry",
        nightly: None,
    },
    Case {
        name: "mod_before_parent",
        claim: "a mod registered before the crate that declares its parent (mis-ordered)",
        stable: "error[E0277]: `AttachClock` is registered as a mod of `StatusBar`, which is not a parent type of this registry",
        nightly: None,
    },
    Case {
        name: "duplicate_parent",
        claim: "a parent type declared twice (a crate's registration run twice)",
        stable: "error[E0283]: type annotations needed",
        nightly: Some("error[E0282]: type annotations needed"),
    },
    Case {
        name: "not_a_mod",
        claim: "a mod registered for a parent type it does not mod",
        stable: "error[E0277]: `Tick` is registered as a mod of `Window` but is not one in this registry",
        nightly: None,
    },
    Case {
        name: "child_without_contract",
        claim: "a mod of Window whose child does not implement core::WindowMod",
        stable: "error[E0277]: `ProbeChild` is attached to a `Window` but does not implement `WindowMod`",
        nightly: None,
    },
    Case {
        name: "missing_child",
        claim: "reaching the child of a mod whose registration was left out (a missing mod)",
        stable: "error[E0277]: no mod attached a `ResizeLog` to this parent",
        nightly: None,
    },
    Case {
        name: "missing_child_inferred",
        claim: "the same with the child's type taken from a `let` annotation",
        stable: "error[E0308]: mismatched types",
        nightly: None,
    },
    Case {
        name: "duplicate_child_lookup",
        claim: "reaching a child by type after its mod was registered twice",
        stable: "error[E0283]: type annotations needed",
        nightly: None,
    },
    Case {
        name: "cycle",
        claim: "a constructor cycle: a mod of Node that creates a Node",
        stable: "error[E0275]: overflow evaluating the requirement",
        nightly: None,
    },
    Case {
        name: "cycle_erased",
        claim: "the same cycle with a run-time end and the inner scope behind Box<dyn Any>",
        stable: "error[E0275]: overflow evaluating the requirement",
        nightly: None,
    },
    Case {
        name: "conditional",
        claim: "registering in one branch of an `if`",
        stable: "error[E0308]: `if` and `else` have incompatible types",
        nightly: None,
    },
    Case {
        name: "opaque_registry",
        claim: "returning the registry from a function without spelling its type",
        stable: "error[E0277]: `impl Sized` cannot create `Window` with its mods",
        nightly: None,
    },
    Case {
        name: "flat_list_filter",
        claim: "asking one flat list of mods for every mod of a parent (why slots exist)",
        stable: "error[E0283]: type annotations needed",
        nightly: None,
    },
    Case {
        name: "rc_scope_not_send",
        claim: "sending a scope with an `Rc` child to another thread",
        stable: "error[E0277]: `Rc<u32>` cannot be sent between threads safely",
        nightly: None,
    },
    Case {
        name: "declared_missing_parent",
        claim: "variant `declared`: a mod of a parent type the app's registry does not list",
        stable: "error[E0277]: `Border` is registered as a mod of `Panel`, which is not a parent type of this registry",
        nightly: None,
    },
    Case {
        name: "declared_duplicate_parent",
        claim: "variant `declared`: a parent type listed twice",
        stable: "error[E0119]: conflicting implementations of trait `Push<Window, _>` for type `App<_, _>`",
        nightly: None,
    },
];

struct Build {
    success: bool,
    output: String,
}

fn workspace() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the package is inside the workspace")
}

fn cargo() -> Command {
    // Started directly, without the outer cargo, the toolchain would be whatever is the default.
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| {
        eprintln!("run this through cargo: cargo +stable run -p diagnostics");
        std::process::exit(2);
    });
    let mut command = Command::new(cargo);
    command.current_dir(workspace());
    command
}

fn check(case: &Case, control: bool) -> Build {
    let mut command = cargo();
    command.args(["check", "--quiet", "--color", "never", "-p", "fixtures", "--bin", case.name]);
    if !control {
        command.arg("--no-default-features");
    }
    match command.output() {
        Ok(output) => {
            let text = String::from_utf8_lossy(&output.stderr);
            let root = workspace().display().to_string();
            let text = text.replace(&root, "$WS").replace(&root.replace('\\', "/"), "$WS");
            Build { success: output.status.success(), output: text }
        }
        Err(error) => Build { success: false, output: format!("<cargo did not run: {error}>") },
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let brief = args.iter().any(|arg| arg == "--brief");
    let only: Vec<&String> = args.iter().filter(|arg| !arg.starts_with("--")).collect();

    // `rustc` on the PATH is the one of the outer `cargo +<toolchain>`: rustup puts it there.
    let version = Command::new("rustc").arg("--version").output();
    let version = version.map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string()).unwrap_or_default();
    let nightly = version.contains("nightly");
    println!("toolchain: {version}");

    let mut failures = 0;
    for (number, case) in CASES.iter().enumerate() {
        if !only.is_empty() && !only.iter().any(|name| *name == case.name) {
            continue;
        }
        let expected = if nightly { case.nightly.unwrap_or(case.stable) } else { case.stable };
        let rejected = check(case, false);
        let control = check(case, true);
        let verdict = match (rejected.success, rejected.output.contains(expected), control.success) {
            (false, true, true) => Ok(()),
            (true, _, _) => Err("the form that must be rejected compiled".to_string()),
            (false, false, _) => Err(format!("rejected, but the output lacks {expected:?}")),
            (false, true, false) => Err("rejected as expected, but the control did not compile".to_string()),
        };
        let id = format!("d{} {}", number + 1, case.name);
        match &verdict {
            Ok(()) => println!("PASS {id}: {}; control compiles", case.claim),
            Err(why) => {
                failures += 1;
                println!("FAIL {id}: {why}");
            }
        }
        if !brief || verdict.is_err() {
            println!("     expected: {expected}");
            for line in rejected.output.lines() {
                println!("     | {line}");
            }
        }
        if !control.success {
            println!("     output of the control:");
            for line in control.output.lines() {
                println!("     | {line}");
            }
        }
    }
    if failures > 0 {
        println!("{failures} case(s) failed");
        std::process::exit(1);
    }
}

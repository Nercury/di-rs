//! Reporting helpers for the check binaries, and the runner for must-not-compile checks.
//!
//! A compile check compiles one fixture from `compile-checks/` twice with `rustc`: once in the form
//! that must be rejected, and once as a control that differs only by `--cfg control`, the edition, or
//! the toolchain, and must compile. It passes only when the rejected build fails with the expected
//! error text AND the control compiles, so an unrelated mistake in a fixture cannot make it pass
//! (rustdoc's `compile_fail,E0277` gives no such guarantee on stable: it ignores the error code there).
//! The full compiler output of the rejected build is printed; that is the recorded error text.
//! Toolchain and output paths in it are replaced by `$SYSROOT` and `$OUT`.

use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Counts failures and turns them into the process exit code.
#[derive(Default)]
pub struct Report {
    failures: usize,
}

impl Report {
    pub fn check(&mut self, id: &str, pass: bool, detail: impl Display) {
        if !pass {
            self.failures += 1;
        }
        println!("{} {id}: {detail}", if pass { "PASS" } else { "FAIL" });
    }

    pub fn result(&mut self, id: &str, detail: impl Display) {
        println!("RESULT {id}: {detail}");
    }

    /// Runs a compile check; returns the control binary's stdout when `run_control` is set.
    pub fn compile(&mut self, check: &CompileCheck) -> String {
        let (pass, stdout) = run_compile_check(check);
        if !pass {
            self.failures += 1;
        }
        stdout
    }

    pub fn finish(self) {
        if self.failures > 0 {
            println!("{} check(s) failed", self.failures);
            std::process::exit(1);
        }
    }
}

/// One `rustc` invocation of a fixture.
pub struct Build {
    /// `Some("nightly")` runs `rustc +nightly` through rustup; `None` runs plain `rustc`, which is
    /// the toolchain of the `cargo +<toolchain> run` that started the check (rustup passes it on in
    /// `RUSTUP_TOOLCHAIN`).
    pub toolchain: Option<&'static str>,
    pub args: &'static [&'static str],
}

pub const EDITION_2024: Build = Build { toolchain: None, args: &["--edition", "2024"] };
pub const CONTROL_2024: Build = Build { toolchain: None, args: &["--edition", "2024", "--cfg", "control"] };

pub struct CompileCheck {
    pub id: &'static str,
    /// File name inside `compile-checks/`.
    pub fixture: &'static str,
    /// `lib` or `bin`.
    pub crate_type: &'static str,
    pub rejected: Build,
    pub control: Build,
    /// Substrings the rejected build's output must contain, e.g. `error[E0277]`.
    pub expect: &'static [&'static str],
    /// Link and run the control build and print its stdout.
    pub run_control: bool,
}

impl CompileCheck {
    /// Rejected in edition 2024, control with `--cfg control`, metadata only.
    pub const fn new(id: &'static str, fixture: &'static str, expect: &'static [&'static str]) -> Self {
        CompileCheck { id, fixture, crate_type: "lib", rejected: EDITION_2024, control: CONTROL_2024, expect, run_control: false }
    }
}

struct Outcome {
    success: bool,
    stderr: String,
    stdout: String,
    rustc: String,
}

fn package_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn out_dir() -> PathBuf {
    let exe = std::env::current_exe().expect("current_exe");
    let dir = exe.parent().expect("exe dir").join("compile-checks");
    std::fs::create_dir_all(&dir).expect("create compile-checks output dir");
    dir
}

fn rustc(toolchain: Option<&str>) -> Command {
    let mut cmd = Command::new("rustc");
    if let Some(toolchain) = toolchain {
        cmd.arg(format!("+{toolchain}"));
    }
    cmd.current_dir(package_dir());
    cmd
}

fn rustc_print(toolchain: Option<&str>, arg: &str) -> Option<String> {
    let out = rustc(toolchain).arg(arg).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Replaces machine-specific paths in compiler output, in both slash styles.
fn normalize(text: &str, toolchain: Option<&str>, out_dir: &Path) -> String {
    let mut text = text.to_string();
    let mut replace = |path: &str, with: &str| {
        for variant in [path.to_string(), path.replace('\\', "/")] {
            if !variant.is_empty() {
                text = text.replace(&variant, with);
            }
        }
    };
    replace(&out_dir.display().to_string(), "$OUT");
    if let Some(sysroot) = rustc_print(toolchain, "--print=sysroot") {
        replace(&sysroot, "$SYSROOT");
    }
    text
}

fn compile(check: &CompileCheck, build: &Build, role: &str, link_and_run: bool) -> Outcome {
    let stem = check.fixture.trim_end_matches(".rs");
    let out_dir = out_dir();
    let out = out_dir.join(format!("{stem}-{role}{}", if link_and_run { std::env::consts::EXE_SUFFIX } else { ".rmeta" }));
    let mut cmd = rustc(build.toolchain);
    cmd.args(build.args)
        .args(["--crate-type", check.crate_type, "--crate-name", stem, "--color", "never"])
        .arg(format!("compile-checks/{}", check.fixture))
        .arg("-o")
        .arg(&out);
    if !link_and_run {
        cmd.args(["--emit", "metadata"]);
    }
    let version = rustc_print(build.toolchain, "-V").unwrap_or_else(|| "<rustc -V failed>".to_string());
    let output = match cmd.output() {
        Ok(output) => output,
        Err(e) => return Outcome { success: false, stderr: format!("<rustc not runnable: {e}>"), stdout: String::new(), rustc: version },
    };
    let mut outcome = Outcome {
        success: output.status.success(),
        stderr: normalize(&String::from_utf8_lossy(&output.stderr), build.toolchain, &out_dir),
        stdout: String::new(),
        rustc: version,
    };
    if outcome.success && link_and_run {
        match Command::new(&out).output() {
            Ok(run) => {
                outcome.stdout = String::from_utf8_lossy(&run.stdout).into_owned();
                outcome.success = run.status.success();
            }
            Err(e) => {
                outcome.stdout = format!("<run failed: {e}>");
                outcome.success = false;
            }
        }
    }
    outcome
}

fn describe(build: &Build, outcome: &Outcome) -> String {
    format!("{} | rustc {}", outcome.rustc, build.args.join(" "))
}

fn run_compile_check(check: &CompileCheck) -> (bool, String) {
    let rejected = compile(check, &check.rejected, "rejected", false);
    let control = compile(check, &check.control, "control", check.run_control);
    let missing: Vec<&str> = check.expect.iter().copied().filter(|text| !rejected.stderr.contains(text)).collect();
    let pass = !rejected.success && missing.is_empty() && control.success;

    let verdict = match (rejected.success, missing.is_empty(), control.success) {
        (false, true, true) => "rejected with the expected error; control compiles".to_string(),
        (true, _, _) => "the build that must be rejected COMPILED".to_string(),
        (false, false, _) => format!("rejected, but the output lacks {missing:?}"),
        (false, true, false) => "rejected as expected, but the CONTROL FAILED".to_string(),
    };
    println!("{} {}: {verdict}", if pass { "PASS" } else { "FAIL" }, check.id);
    println!("    fixture:  compile-checks/{}", check.fixture);
    println!("    rejected: {} (output must contain {:?})", describe(&check.rejected, &rejected), check.expect);
    println!("    control:  {} -> {}", describe(&check.control, &control), if control.success { "ok" } else { "FAILED" });
    println!("    compiler output of the rejected build:");
    for line in rejected.stderr.lines() {
        println!("    | {line}");
    }
    if !control.success {
        println!("    compiler output of the control build:");
        for line in control.stderr.lines() {
            println!("    | {line}");
        }
    } else {
        let warnings: Vec<&str> = control.stderr.lines().filter(|l| l.starts_with("warning")).collect();
        if !warnings.is_empty() {
            println!("    warnings of the control build:");
            for line in warnings {
                println!("    | {line}");
            }
        }
    }
    if check.run_control && control.success {
        println!("    stdout of the control binary:");
        for line in control.stdout.lines() {
            println!("    | {line}");
        }
    }
    (pass, control.stdout)
}

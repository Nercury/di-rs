//! Probes that need whole builds, some expected to fail, so they live in the separate `probes`
//! workspace (own Cargo.lock and target dir, `probes/target`) and this test drives cargo there:
//!
//! - Cargo feature unification decides bridge approach A per cargo invocation, not per app
//!   (check 4): the same app binary gets `users/audit` or not depending on which other packages
//!   are built with it, and an app written for "audit off" stops compiling.
//! - Two semver-incompatible versions of a shared crate split its types (check 3): a pool from
//!   db 0.1 cannot be passed to a feature built against db 0.2.
//!
//! Run with `cargo +stable test -p app --test probes -- --nocapture` to see the result lines.
//! The stable steps use the cargo that runs this test; the per-package unification step needs
//! `cargo +nightly` (`-Zfeature-unification` is unstable in cargo 1.100).

use std::path::PathBuf;
use std::process::Command;

fn probes_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("probes")
}

fn cargo(args: &[&str]) -> Command {
    let mut command = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    command.args(args);
    command
}

fn nightly_cargo(args: &[&str]) -> Command {
    let mut command = Command::new("cargo");
    command.arg("+nightly").args(args);
    command
}

struct Run {
    ok: bool,
    stdout: String,
    stderr: String,
}

fn run(mut command: Command) -> Run {
    let output = command
        .current_dir(probes_dir())
        .output()
        .expect("spawn cargo");
    Run {
        ok: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

fn run_binary(name: &str) -> String {
    let exe = probes_dir()
        .join("target")
        .join("debug")
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    match Command::new(&exe).output() {
        Ok(output) => String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        Err(err) => format!("cannot run {}: {err}", exe.display()),
    }
}

/// The `error[...]` and `note:` lines of a failed build, without source snippets.
fn diagnostics(stderr: &str) -> String {
    stderr
        .lines()
        .filter(|line| line.starts_with("error[") || line.starts_with("note: there are"))
        .collect::<Vec<_>>()
        .join(" | ")
}

#[test]
fn probes() {
    let mut failures = Vec::new();
    let mut check = |id: &str, ok: bool, detail: String| {
        println!("{} probes.{id}: {detail}", if ok { "PASS" } else { "FAIL" });
        if !ok {
            failures.push(id.to_owned());
        }
    };

    let version = run(cargo(&["--version"]));
    println!("RESULT probes.cargo: {}", version.stdout);

    let alone = run(cargo(&["run", "-q", "-p", "app-plain-additive"]));
    check(
        "A_feature_off_when_app_built_alone",
        alone.ok && alone.stdout.contains("compiled in = false"),
        format!("cargo run -p app-plain-additive -> {:?}", alone.stdout),
    );

    let together = run(cargo(&[
        "build",
        "-q",
        "-p",
        "app-plain-additive",
        "-p",
        "app-audited",
    ]));
    let flipped = run_binary("app-plain-additive");
    check(
        "A_feature_on_when_built_with_another_app",
        together.ok && flipped.contains("compiled in = true"),
        format!(
            "cargo build -p app-plain-additive -p app-audited, then the same binary -> {flipped:?}"
        ),
    );

    let plain = run(cargo(&["build", "-q", "-p", "app-plain"]));
    check(
        "A_plain_app_builds_alone",
        plain.ok,
        format!("cargo build -p app-plain -> ok={}", plain.ok),
    );

    let unified = run(cargo(&[
        "build",
        "-q",
        "-p",
        "app-plain",
        "-p",
        "app-audited",
    ]));
    check(
        "A_plain_app_breaks_under_feature_unification",
        !unified.ok
            && unified.stderr.contains("E0277")
            && unified
                .stderr
                .contains("`audit::AuditLog: FromRef<PlainState>` is not satisfied"),
        format!(
            "cargo build -p app-plain -p app-audited -> {}",
            diagnostics(&unified.stderr)
        ),
    );

    let per_package = run(nightly_cargo(&[
        "build",
        "-q",
        "-Zfeature-unification",
        "--config",
        "resolver.feature-unification='package'",
        "-p",
        "app-plain",
        "-p",
        "app-audited",
    ]));
    let plain_out = run_binary("app-plain");
    let audited_out = run_binary("app-audited");
    check(
        "A_nightly_per_package_unification_builds_both",
        per_package.ok
            && plain_out.contains("compiled in = false")
            && audited_out.contains("compiled in = true"),
        format!(
            "cargo +nightly build -Zfeature-unification --config resolver.feature-unification='package' -p app-plain -p app-audited -> ok={}; {plain_out:?}; {audited_out:?}{}",
            per_package.ok,
            if per_package.ok {
                String::new()
            } else {
                format!("; stderr: {}", per_package.stderr.trim())
            }
        ),
    );

    let split = run(cargo(&["build", "-q", "-p", "app-db-split"]));
    check(
        "shared_pool_breaks_across_crate_versions",
        !split.ok
            && split.stderr.contains("E0308")
            && split
                .stderr
                .contains("multiple different versions of crate `db`"),
        format!(
            "cargo build -p app-db-split -> {}",
            diagnostics(&split.stderr)
        ),
    );

    assert!(failures.is_empty(), "failed probes: {failures:?}");
}

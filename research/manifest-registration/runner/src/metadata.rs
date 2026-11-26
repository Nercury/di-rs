//! Route (a), Cargo.toml parsing against a nested `cargo metadata`: what each costs per
//! manifest change and to compile, and how the nested cargo behaves with locks and offline.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::{
    Runner, cargo, dev_exe, excerpt, exe, exec, field, json_messages, line_with, median, remove_dir, root, run_exe,
    touch,
};

pub fn run(r: &mut Runner) {
    rerun_cost(r);
    compile_cost(r);
    offline(r);
}

/// Cost of one manifest change: touch Cargo.toml, rebuild (build script re-runs, the binary
/// recompiles), read what the generator measured inside the build script.
fn rerun_cost(r: &mut Runner) {
    const ROUNDS: usize = 5;
    for app in ["app-toml", "app-metadata"] {
        let (mut walls, mut scans, mut nested) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..ROUNDS {
            touch(&root().join(app).join("Cargo.toml"));
            let out = exec(cargo().args(["build", "-p", app]));
            if !r.require(&format!("metadata {app} rebuild"), &out) {
                return;
            }
            walls.push(out.millis);
            let stdout = run_exe(&dev_exe(app)).stdout;
            let line = line_with(&stdout, "RESULT", "scan-micros=").unwrap_or("");
            scans.push(field(line, "scan-micros").and_then(|v| v.parse().ok()).unwrap_or(0));
            if let Some(ms) = field(line, "nested-millis").and_then(|v| v.parse().ok()) {
                nested.push(ms);
            }
        }
        let nested_text = if nested.is_empty() {
            String::new()
        } else {
            format!(" nested-cargo-metadata-median-ms={}", median(&mut nested))
        };
        r.result(format!(
            "metadata cost {app}: median of {ROUNDS} Cargo.toml touches: scan-in-build-script-us={}{nested_text} incremental-rebuild-ms={}",
            median(&mut scans),
            median(&mut walls)
        ));
    }
}

/// Cold compile of each generator (and its dependencies) in a fresh target dir.
fn compile_cost(r: &mut Runner) {
    for pkg in ["scan-toml", "scan-metadata", "b-wiring"] {
        let target_dir = root().join("target/cost").join(pkg);
        remove_dir(&target_dir);
        let mut cmd = cargo();
        cmd.args(["build", "-p", pkg, "--message-format=json", "--target-dir"]).arg(&target_dir);
        let out = exec(&mut cmd);
        if !r.require(&format!("metadata cold build of {pkg}"), &out) {
            continue;
        }
        let (messages, _) = json_messages(&out.stdout);
        let artifacts: Vec<&serde_json::Value> =
            messages.iter().filter(|m| m["reason"] == "compiler-artifact").collect();
        let packages: BTreeSet<&str> = artifacts.iter().filter_map(|m| m["package_id"].as_str()).collect();
        let scripts = messages.iter().filter(|m| m["reason"] == "build-script-executed").count();
        r.result(format!(
            "metadata cold build of the app's build-dependency {pkg}: {} packages, {} compile units (build scripts included), {scripts} build-script runs, {} ms wall (24 cores)",
            packages.len(),
            artifacts.len(),
            out.millis
        ));
    }
}

/// The nested `cargo metadata` against an isolated CARGO_HOME, so the downloaded set is
/// known: `cargo build` fetches only what the build needs.
fn offline(r: &mut Runner) {
    let home = root().join("target/offline-home");
    let target_dir = root().join("target/fixtures/offline");
    let manifest = root().join("fixtures/offline/Cargo.toml");
    remove_dir(&home);
    remove_dir(&target_dir);
    let build = |mode: &str, extra: &[&str]| {
        let mut cmd = cargo();
        cmd.arg("build").arg("--manifest-path").arg(&manifest).arg("--target-dir").arg(&target_dir).args(extra);
        cmd.env("CARGO_HOME", &home).env("SCAN_METADATA_MODE", mode);
        exec(&mut cmd)
    };
    let app = exe(&target_dir, "debug", "offline-app");

    let out = build("no-deps", &[]);
    if !r.require("metadata offline: online build with SCAN_METADATA_MODE=no-deps (network needed)", &out) {
        return;
    }
    let downloaded = cached_crates(&home);
    let line = run_exe(&app).stdout;
    r.check(
        !downloaded.iter().any(|c| c.starts_with("hex-literal-") || c.starts_with("xml-")) && line.contains("entries=0"),
        format!(
            "metadata offline: `cargo build` downloaded {} crates and neither the dev-dependency hex-literal nor the cfg(unix) dependency xml; `cargo metadata --no-deps --offline` works but has no resolve, so it names nothing ({})",
            downloaded.len(),
            field(line.trim(), "nested-millis").map(|ms| format!("{ms} ms")).unwrap_or_default()
        ),
    );

    let out = build("filtered-offline", &[]);
    r.check(
        !out.ok && out.stderr.contains("failed to download `hex-literal v1.1.0`") && out.stderr.contains("--offline was specified"),
        format!(
            "metadata offline: nested `cargo metadata --filter-platform --offline` fails the build: it needs the dev-dependency hex-literal that `cargo build` never downloaded ({})",
            download_error(&out.stderr)
        ),
    );

    let out = build("filtered-online", &["--offline"]);
    let line = if out.ok { run_exe(&app).stdout } else { String::new() };
    r.check(
        out.ok && line.contains("Downloaded hex-literal") && !line.contains("Blocking"),
        format!(
            "metadata offline: under `cargo build --offline` a nested `cargo metadata` without --offline still downloads (nothing tells a build script the outer build is offline), and does not wait for a lock held by the outer cargo: {}",
            if out.ok {
                format!(
                    "nested stderr \"{}\" in {} ms",
                    field(line.trim(), "stderr").unwrap_or(""),
                    field(line.trim(), "nested-millis").unwrap_or("?")
                )
            } else {
                excerpt(&out.stderr)
            }
        ),
    );

    let out = build("filtered-offline", &[]);
    r.check(
        out.ok,
        "metadata offline: nested `cargo metadata --filter-platform --offline` works once the dev-dependency is cached",
    );

    let out = build("unfiltered-offline", &[]);
    r.check(
        !out.ok && out.stderr.contains("failed to download `xml v1.4.0`"),
        format!(
            "metadata offline: without --filter-platform the nested cargo also wants the cfg(unix) dependency xml ({})",
            download_error(&out.stderr)
        ),
    );
}

/// The nested cargo's own error lines from a failed build script.
fn download_error(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("error: failed to download") || l.starts_with("attempting to make an HTTP request"))
        .collect();
    if lines.is_empty() { excerpt(stderr) } else { lines.join(": ") }
}

/// `.crate` files in CARGO_HOME's registry cache.
fn cached_crates(home: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let Ok(registries) = fs::read_dir(home.join("registry/cache")) else {
        return names;
    };
    for registry in registries.flatten() {
        for file in fs::read_dir(registry.path()).into_iter().flatten().flatten() {
            names.push(file.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    names
}

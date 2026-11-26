//! Can a proc macro in a feature crate be the descriptor source for the app's build script?
//! Builds a fresh copy of fixtures/proc-macro step by step and records what the app's build
//! script saw each time.

use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::route_a::first_error;
use crate::route_b::run_deps;
use crate::{
    Runner, cargo, cargo_nightly, copy_dir, exe, exec, field, json_messages, remove_dir, root, run_exe, strings, touch,
    unused_dependency_warnings,
};

pub fn run(r: &mut Runner) {
    let dir = root().join("target/proc-macro");
    remove_dir(&dir);
    copy_dir(&root().join("fixtures/proc-macro"), &dir);
    let descriptors = dir.join("descriptors");
    let app = exe(&dir.join("target"), "debug", "pm-app");
    let build = || {
        let mut cmd = cargo();
        // Cargo reads .cargo/config.toml ([env] DI_DESCRIPTOR_DIR) from the current directory.
        cmd.current_dir(&dir).args(["build", "--message-format=json"]);
        exec(&mut cmd)
    };
    let state = || -> Option<State> {
        let line = run_exe(&app).stdout;
        Some(State {
            started_us: field(&line, "build-script-started-us")?.parse().ok()?,
            seen: field(&line, "seen")?.parse().ok()?,
            wired: field(&line, "wired")?.to_owned(),
            dep_vars: field(&line, "dep-vars")?.to_owned(),
        })
    };

    // 1. Clean build.
    let out = build();
    if !r.require("proc-macro clean build", &out) {
        return;
    }
    let (_, plain) = json_messages(&out.stdout);
    let Some(first) = state() else {
        r.check(false, "proc-macro pm-app prints its RESULT line");
        return;
    };
    let written_us = written_us(&descriptors.join("pm_feature.txt"));
    r.check(
        first.seen == 0 && first.wired.is_empty() && written_us > first.started_us,
        format!(
            "proc-macro clean build: pm-app's build script started {} ms before the proc macro wrote its descriptor, saw {} descriptors and wired [{}]",
            (written_us.saturating_sub(first.started_us)) / 1000,
            first.seen,
            first.wired
        ),
    );
    r.check(
        plain.iter().any(|l| l == "cargo::metadata=source=proc-macro") && first.dep_vars == "DEP_DI_PM_FEATURE_SOURCE=build-script",
        format!(
            "proc-macro: the macro's printed `cargo::metadata=source=proc-macro` came out of cargo as plain text; pm-app's build script received only [{}] from pm-feature's build script",
            first.dep_vars
        ),
    );
    r.check(
        unused_dependency_warnings(&out.stderr) == strings(&["pm-feature"]),
        "proc-macro clean build: with nothing wired, cargo warns that pm-feature is an unused dependency",
    );

    // 2. Rebuild without changes: the build script re-runs (its watched directory was missing).
    let out = build();
    let second = if r.require("proc-macro second build", &out) { state() } else { None };
    r.check(
        second.as_ref().is_some_and(|s| s.seen == 1 && s.wired == "pm_feature::ConsoleLog"),
        format!(
            "proc-macro second build (no change): the build script re-ran and wired [{}]",
            second.as_ref().map(|s| s.wired.as_str()).unwrap_or("?")
        ),
    );

    // 3. Rebuild again: fresh.
    let out = build();
    let third = if r.require("proc-macro third build", &out) { state() } else { None };
    r.check(
        third.as_ref().zip(second.as_ref()).is_some_and(|(t, s)| t.started_us == s.started_us && t.seen == 1),
        "proc-macro third build: nothing re-ran; the wiring stays",
    );

    // Structural view of the same ordering (nightly).
    let mut cmd = cargo_nightly();
    cmd.current_dir(&dir).args(["build", "--unit-graph", "-Z", "unstable-options"]);
    let out = exec(&mut cmd);
    if r.require("proc-macro nightly unit graph", &out) {
        match serde_json::from_str::<Value>(&out.stdout) {
            Ok(graph) => {
                let deps = run_deps(&graph, "pm-app");
                r.check(
                    deps == strings(&["pm-app:build", "pm-feature:run-custom-build"]),
                    format!("proc-macro unit graph (nightly): pm-app's run-custom-build depends on {deps:?}, never on compiling pm-feature, where the macro runs"),
                );
            }
            Err(e) => r.check(false, format!("proc-macro unit graph parses: {e}")),
        }
    }

    // 4. The descriptor directory disappears (fresh checkout of the directory, cleaned cache).
    remove_dir(&descriptors);
    let out = build();
    let fourth = if r.require("proc-macro build after deleting descriptors/", &out) { state() } else { None };
    r.check(
        fourth.as_ref().is_some_and(|s| s.seen == 0 && s.wired.is_empty()) && !descriptors.exists(),
        "proc-macro after deleting descriptors/: wiring silently empty and the file is not re-created, because pm-feature is fresh and the macro does not run again",
    );

    // 5. pm-feature recompiles: the macro writes again, but too late for this build.
    touch(&dir.join("pm-feature/src/lib.rs"));
    let out = build();
    let fifth = if r.require("proc-macro build after touching pm-feature", &out) { state() } else { None };
    r.check(
        fifth.as_ref().is_some_and(|s| s.seen == 0) && descriptors.join("pm_feature.txt").is_file(),
        "proc-macro after touching pm-feature: the macro re-wrote the file during this build, after the app's build script had run (still nothing wired)",
    );
    let out = build();
    let sixth = if r.require("proc-macro following build", &out) { state() } else { None };
    r.check(
        sixth.as_ref().is_some_and(|s| s.seen == 1),
        "proc-macro: the build after that wires it again; every change needs two builds to converge",
    );

    // 6. Remove the feature: its file stays behind.
    let mut cmd = cargo();
    cmd.current_dir(&dir).args(["remove", "-p", "pm-app", "pm-feature"]);
    r.require("proc-macro cargo remove pm-feature", &exec(&mut cmd));
    let out = build();
    // With --message-format=json, rustc's diagnostics arrive as JSON on stdout.
    let (messages, _) = json_messages(&out.stdout);
    let message = messages
        .iter()
        .filter(|m| m["reason"] == "compiler-message" && m["message"]["level"] == "error")
        .filter_map(|m| m["message"]["message"].as_str())
        .find(|text| text.contains("`pm_feature`"))
        .unwrap_or("")
        .to_owned();
    r.check(
        !out.ok && !message.is_empty(),
        format!(
            "proc-macro after `cargo remove pm-feature` must not compile: the stale descriptor file still names it ({})",
            if message.is_empty() { first_error(&out.stderr) } else { message }
        ),
    );
}

struct State {
    started_us: u128,
    seen: usize,
    wired: String,
    dep_vars: String,
}

fn written_us(path: &Path) -> u128 {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| {
            text.split(';').find_map(|p| p.strip_prefix("written_us:")).and_then(|v| v.trim().parse().ok())
        })
        .unwrap_or(0)
}

//! The hybrid route: route (b)'s descriptors as `[package.metadata.di]` in each feature's
//! manifest, read by route (a)'s nested `cargo metadata`, validated and turned into typed
//! wiring by the same b-wiring code. Checks the dependency shapes route (b) gets wrong.

use std::fs;
use std::path::PathBuf;

use crate::{
    Runner, cargo, dev_exe, exec, field, json_messages, line_with, linked, pkg_name, run_exe, strings, tagged,
    unused_dependency_warnings,
};

pub fn run(r: &mut Runner) {
    let out = exec(cargo().args(["build", "-p", "app-hybrid", "--message-format=json"]));
    if !r.require("hybrid app-hybrid builds", &out) {
        return;
    }
    r.check(
        unused_dependency_warnings(&out.stderr).is_empty() && !out.stderr.contains("unused dependency"),
        "hybrid app-hybrid compiles with `unused_dependencies = \"deny\"`: the generated wiring names every feature, including both packs",
    );
    let (messages, _) = json_messages(&out.stdout);
    let out_dir = messages
        .iter()
        .filter(|m| m["reason"] == "build-script-executed")
        .find(|m| pkg_name(m["package_id"].as_str().unwrap_or("")) == "app-hybrid")
        .and_then(|m| m["out_dir"].as_str())
        .map(PathBuf::from);
    let wiring = out_dir.and_then(|d| fs::read_to_string(d.join("wiring.rs")).ok()).unwrap_or_default();
    let paths = [
        (
            "logging::ConsoleLog",
            "renamed dependency (`logging = { package = \"b-log\" }`): the name from Cargo's resolve",
        ),
        (
            "metrics_core::Counter",
            "[lib] name of b-metrics: Cargo's resolve names each dependency by its crate name (route (b)'s descriptor had to hard-code it)",
        ),
        ("b_pack_republish::b_cache::LruCache", "feature inside a re-publishing pack"),
        ("b_pack_plain::b_queue::MemQueue", "feature inside a pack without links, which route (b) never sees"),
    ];
    for (path, what) in paths {
        r.check(
            wiring.contains(&format!("{path}::new(")),
            format!("hybrid generated wiring constructs `{path}`: {what}"),
        );
    }

    let stdout = run_exe(&dev_exe("app-hybrid")).stdout;
    let wired = line_with(&stdout, "RESULT", " wired=").and_then(|l| field(l, "wired")).unwrap_or("").to_owned();
    let mut wired_sorted: Vec<String> = wired.split(',').filter(|s| !s.is_empty()).map(str::to_owned).collect();
    wired_sorted.sort();
    r.check(
        wired_sorted == strings(&["b-cache", "b-log", "b-mail", "b-mail-metrics", "b-metrics", "b-queue"])
            && tagged(&stdout, "SKIPPED").next().is_none(),
        format!(
            "hybrid wire() constructs [{wired}] (dependency order), the bridge b-mail-metrics included, nothing skipped"
        ),
    );
    let got = linked(&stdout, "app-hybrid").unwrap_or_default();
    r.check(
        got == strings(&[
            "b-cache",
            "b-log",
            "b-mail",
            "b-mail-metrics",
            "b-metrics",
            "b-pack-plain",
            "b-pack-republish",
            "b-queue",
        ]),
        format!("hybrid linked {got:?}: every described feature and both packs"),
    );
}

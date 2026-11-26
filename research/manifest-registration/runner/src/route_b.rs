//! Route (b): feature build scripts publish descriptors through `links` metadata, the app's
//! build script validates them and generates typed wiring. Checks what reaches the app's
//! build script, the validation and type errors, build-script ordering (measured on stable,
//! structural on nightly) and the one-package-per-links-value rule.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::route_a::first_error;
use crate::{
    Runner, cargo, cargo_nightly, dev_exe, exe, exec, field, json_messages, line_with, linked, list, pkg_name, root,
    run_exe, strings, tagged, touch, unused_dependency_warnings,
};

/// Packages with a build script that app-b's build pulls in.
const SCRIPTS: [&str; 9] = [
    "app-b",
    "b-log",
    "b-mail",
    "b-metrics",
    "b-mail-metrics",
    "b-cache",
    "b-pack-republish",
    "b-queue",
    "b-pack-plain",
];

pub fn run(r: &mut Runner) {
    app_b(r);
    must_not_compile(r);
    ordering(r);
    unit_graph(r);
    links_versions(r);
}

/// What app-b must show for one feature selection.
struct Case {
    features: &'static str,
    /// WIRED, in construction order.
    wired: &'static str,
    linked: &'static [&'static str],
    /// DEP_* variables the app's build script receives.
    keys: &'static [&'static str],
    /// Dependencies cargo's unused_dependencies lint flags.
    unused: &'static [&'static str],
    skipped: &'static [&'static str],
}

fn app_b(r: &mut Runner) {
    let cases = [
        Case {
            features: "",
            wired: "b-log,b-mail,b-cache",
            linked: &["b-cache", "b-log", "b-mail", "b-pack-republish"],
            keys: &[
                "DEP_DI_B_LOG_DI_DESCRIPTOR",
                "DEP_DI_B_MAIL_DI_DESCRIPTOR",
                "DEP_DI_B_MAIL_METRICS_DI_DESCRIPTOR",
                "DEP_DI_B_PACK_DI_DESCRIPTOR",
            ],
            unused: &["b-mail-metrics", "b-pack-plain"],
            skipped: &["b-mail-metrics"],
        },
        Case {
            features: "metrics",
            wired: "b-log,b-mail,b-metrics,b-cache,b-mail-metrics",
            linked: &["b-cache", "b-log", "b-mail", "b-mail-metrics", "b-metrics", "b-pack-republish"],
            keys: &[
                "DEP_DI_B_LOG_DI_DESCRIPTOR",
                "DEP_DI_B_MAIL_DI_DESCRIPTOR",
                "DEP_DI_B_MAIL_METRICS_DI_DESCRIPTOR",
                "DEP_DI_B_METRICS_DI_DESCRIPTOR",
                "DEP_DI_B_PACK_DI_DESCRIPTOR",
            ],
            unused: &["b-pack-plain"],
            skipped: &[],
        },
    ];
    for Case { features, wired, linked: linked_expected, keys, unused, skipped } in cases {
        touch(&root().join("route-b/app-b/src/main.rs"));
        let mut cmd = cargo();
        cmd.args(["build", "-p", "app-b"]);
        if !features.is_empty() {
            cmd.args(["--features", features]);
        }
        let label = format!("route-b app-b --features [{features}]");
        let out = exec(&mut cmd);
        if !r.require(&format!("{label} builds"), &out) {
            continue;
        }
        let warned = unused_dependency_warnings(&out.stderr);
        let stdout = run_exe(&dev_exe("app-b")).stdout;
        let get = |key: &str| {
            line_with(&stdout, "RESULT", &format!(" {key}=")).and_then(|l| field(l, key)).unwrap_or("").to_owned()
        };
        let got_keys = list(&get("dep-keys"));
        let got_linked = linked(&stdout, "app-b").unwrap_or_default();
        let got_skipped: Vec<&str> = tagged(&stdout, "SKIPPED").filter_map(|l| field(l, "feature")).collect();
        r.check(
            got_keys == strings(keys),
            format!(
                "{label}: the build script received exactly {got_keys:?}: direct dependencies with `links` only; b-cache arrives only re-published by b-pack-republish (DI_B_PACK); nothing from b-queue (behind b-pack-plain, no links), b-devtool (dev), b-buildtool (build) or b-unix (cfg(unix))"
            ),
        );
        r.check(
            get("wired") == wired && got_skipped == skipped,
            format!(
                "{label}: wire() constructs [{}] in dependency order (journal [{}]); bridges skipped {got_skipped:?}",
                get("wired"),
                get("journal")
            ),
        );
        r.check(
            got_linked == strings(linked_expected),
            format!("{label}: linked {got_linked:?}: exactly the wired features plus b-pack-republish, which names b-cache; a skipped bridge is never named, so never linked"),
        );
        r.check(
            warned == strings(unused),
            format!("{label}: cargo's unused_dependencies lint flags exactly the dependencies route (b) did not wire: {warned:?}"),
        );
    }
}

fn must_not_compile(r: &mut Runner) {
    let out = exec(cargo().args(["build", "-p", "app-b-pair"]));
    if r.require("route-b app-b-pair builds", &out) {
        let stdout = run_exe(&dev_exe("app-b-pair")).stdout;
        r.check(
            stdout.contains("wired=[b-log,b-mail]"),
            format!("route-b app-b-pair (control: b-log + b-mail) compiles and wires: {}", stdout.trim()),
        );
    }
    let cases = [
        (
            "app-b-missing",
            "`b-mail` requires `Log`, which no direct dependency provides",
            "validation: missing provider (app-b-pair minus b-log)",
        ),
        ("app-b-dup", "contract `Log` is provided by both", "validation: two providers (app-b-pair plus b-log-alt)"),
        ("app-b-cycle", "dependency cycle", "validation: requirement cycle (b-cyc-a <-> b-cyc-b)"),
        (
            "app-b-lying",
            "the trait bound `NotALog: Log` is not satisfied",
            "rustc: descriptor claims `Log`, type does not implement it (b-log-lying in place of b-log)",
        ),
        (
            "app-b-renamed",
            "cannot find module or crate `b_log`",
            "rustc: b-log renamed to `logging`; the descriptor still names `b_log`",
        ),
    ];
    for (pkg, needle, what) in cases {
        let out = exec(cargo().args(["build", "-p", pkg]));
        let message = out.stderr.lines().map(str::trim).find(|l| l.contains(needle)).unwrap_or("").to_owned();
        r.check(
            !out.ok && !message.is_empty(),
            format!(
                "route-b {pkg} must not compile, {what}: {}",
                if message.is_empty() { first_error(&out.stderr) } else { message }
            ),
        );
    }
}

/// Re-runs every build script of app-b's graph and compares the times each one recorded.
fn ordering(r: &mut Runner) {
    for pkg in SCRIPTS {
        touch(&root().join("route-b").join(pkg).join("build.rs"));
    }
    let out = exec(cargo().args(["build", "-p", "app-b", "--features", "metrics", "--message-format=json"]));
    if !r.require("route-b ordering build", &out) {
        return;
    }
    let (messages, _) = json_messages(&out.stdout);
    // package -> (started us, finished us, every rustc-env pair)
    let mut times: BTreeMap<String, (u128, u128, BTreeMap<String, String>)> = BTreeMap::new();
    for m in messages.iter().filter(|m| m["reason"] == "build-script-executed") {
        let name = pkg_name(m["package_id"].as_str().unwrap_or(""));
        let env: BTreeMap<String, String> = m["env"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|pair| Some((pair[0].as_str()?.to_owned(), pair[1].as_str()?.to_owned())))
            .collect();
        let at = |k: &str| env.get(k).and_then(|v| v.parse::<u128>().ok()).unwrap_or(0);
        if env.contains_key("DI_BUILD_SCRIPT_STARTED_US") {
            times.insert(name, (at("DI_BUILD_SCRIPT_STARTED_US"), at("DI_BUILD_SCRIPT_FINISHED_US"), env));
        }
    }
    let missing: Vec<&str> = SCRIPTS.iter().copied().filter(|p| !times.contains_key(*p)).collect();
    if !missing.is_empty() {
        r.check(false, format!("route-b ordering: no timing from the build scripts of {missing:?}"));
        return;
    }
    // Only the scripts this build re-ran; a fresh one (b-buildtool) replays its old values.
    let t0 = SCRIPTS.iter().map(|p| times[*p].0).min().unwrap_or(0);
    let rel = |us: u128| (us.saturating_sub(t0)) as f64 / 1000.0;
    let mut table: Vec<String> = Vec::new();
    for pkg in SCRIPTS {
        let (s, f, _) = &times[pkg];
        if pkg == "app-b" {
            table.push(format!("app-b@{:.0}ms", rel(*s)));
        } else {
            table.push(format!("{pkg}@{:.0}..{:.0}ms", rel(*s), rel(*f)));
        }
    }
    r.result(format!("route-b build-script timeline (start..finish, relative): {}", table.join(" ")));
    let app_start = times["app-b"].0;
    let links_deps = ["b-log", "b-mail", "b-metrics", "b-mail-metrics", "b-pack-republish"];
    let waited = links_deps.iter().all(|p| times[*p].1 <= app_start);
    r.check(
        waited,
        format!("route-b ordering: app-b's build script started only after the build scripts of all its direct `links` dependencies {links_deps:?} had finished"),
    );
    r.check(
        times["b-cache"].1 <= times["b-pack-republish"].0,
        "route-b ordering: b-pack-republish's build script started after b-cache's finished (one hop per re-publishing pack)",
    );
    let plain = &times["b-pack-plain"];
    r.check(
        app_start < plain.1,
        format!(
            "route-b ordering: app-b's build script did not wait for b-pack-plain's (a direct dependency without links, sleeping 2 s): started {:.0} ms before it finished",
            (plain.1.saturating_sub(app_start)) as f64 / 1000.0
        ),
    );
    r.check(
        plain.2.get("DI_SAW_QUEUE_DESCRIPTOR").map(String::as_str) == Some("true"),
        "route-b b-pack-plain's own build script did receive b-queue's descriptor (it is a direct dependent) and had no way to pass it on",
    );
}

/// `cargo +nightly build --unit-graph`: what app-b's build-script run depends on.
fn unit_graph(r: &mut Runner) {
    let out = exec(cargo_nightly().args([
        "build",
        "-p",
        "app-b",
        "--features",
        "metrics",
        "--unit-graph",
        "-Z",
        "unstable-options",
    ]));
    if !r.require("route-b nightly unit graph", &out) {
        return;
    }
    let graph: Value = match serde_json::from_str(&out.stdout) {
        Ok(v) => v,
        Err(e) => {
            r.check(false, format!("route-b unit graph parses: {e}"));
            return;
        }
    };
    let deps = run_deps(&graph, "app-b");
    r.check(
        deps == strings(&["app-b:build", "b-log:run-custom-build", "b-mail-metrics:run-custom-build", "b-mail:run-custom-build", "b-metrics:run-custom-build", "b-pack-republish:run-custom-build"]),
        format!(
            "route-b unit graph (nightly): app-b's run-custom-build unit depends on {deps:?}: its compiled build script and the build-script runs of direct `links` dependencies, no crate compilation"
        ),
    );
    let deps = run_deps(&graph, "b-pack-republish");
    r.check(
        deps.contains(&"b-cache:run-custom-build".to_owned()),
        format!("route-b unit graph (nightly): b-pack-republish's run-custom-build depends on {deps:?}"),
    );
}

/// `<package>:<mode>` of every dependency of `pkg`'s run-custom-build unit.
pub fn run_deps(graph: &Value, pkg: &str) -> Vec<String> {
    let units = graph["units"].as_array().cloned().unwrap_or_default();
    let label = |i: usize| -> String {
        let u = &units[i];
        format!("{}:{}", pkg_name(u["pkg_id"].as_str().unwrap_or("")), u["mode"].as_str().unwrap_or(""))
    };
    let mut deps: Vec<String> = units
        .iter()
        .filter(|u| u["mode"] == "run-custom-build" && pkg_name(u["pkg_id"].as_str().unwrap_or("")) == pkg)
        .flat_map(|u| u["dependencies"].as_array().cloned().unwrap_or_default())
        .filter_map(|d| d["index"].as_u64())
        .map(|i| label(i as usize))
        .collect();
    deps.sort();
    deps.dedup();
    deps
}

/// Two semver-incompatible versions of one feature, with and without `links`.
fn links_versions(r: &mut Runner) {
    let build = |name: &str| {
        let mut cmd = cargo();
        cmd.arg("build")
            .arg("--manifest-path")
            .arg(root().join("fixtures").join(name).join("Cargo.toml"))
            .arg("--target-dir")
            .arg(root().join("target/fixtures").join(name));
        exec(&mut cmd)
    };
    let out = build("links-versions");
    let note =
        out.stderr.lines().map(str::trim).find(|l| l.starts_with("note: only one package")).unwrap_or("").to_owned();
    r.check(
        !out.ok && out.stderr.contains("links to the native library `di-feat-x`, but it conflicts with a previous package") && !note.is_empty(),
        format!("route-b links-versions must not resolve: feat-x 1.0.0 and 2.0.0 both declare links = \"di-feat-x\" ({note})"),
    );
    let out = build("nolinks-versions");
    if r.require("route-b nolinks-versions builds", &out) {
        let stdout = run_exe(&exe(&root().join("target/fixtures/nolinks-versions"), "debug", "app")).stdout;
        r.check(
            stdout.contains("direct=2.0.0 via-feat-y=1.0.0"),
            format!(
                "route-b nolinks-versions (control, same graph without links) builds both versions into one binary: {}",
                stdout.trim()
            ),
        );
    }
}

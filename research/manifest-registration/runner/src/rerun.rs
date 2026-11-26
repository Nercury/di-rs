//! Both routes when the manifest changes: `cargo add` / `cargo remove` on copies of
//! fixtures/rerun (route (a): generators that watch the manifest, and one whose build script
//! watches only build.rs) and fixtures/rerun-b (route (b): the build script watches only
//! build.rs and relies on Cargo re-running it when its `links` dependencies change).

use crate::route_a::first_error;
use crate::{
    Runner, cargo, copy_dir, exe, exec, file_hash, linked, remove_dir, root, run_exe, strings, touch,
    unused_dependency_warnings,
};

const APPS: [&str; 3] = ["app-t", "app-m", "app-stale"];

pub fn run(r: &mut Runner) {
    route_a(r);
    route_b(r);
}

fn route_a(r: &mut Runner) {
    let dir = root().join("target/rerun");
    remove_dir(&dir);
    copy_dir(&root().join("fixtures/rerun"), &dir);
    let sources: Vec<u64> = APPS.iter().map(|a| file_hash(&dir.join(a).join("src/main.rs"))).collect();
    let target_dir = dir.join("target");
    let cargo_in = || {
        let mut cmd = cargo();
        cmd.current_dir(&dir);
        cmd
    };
    // Each app is built on its own (`-p`), so feature unification of the shared
    // build-dependencies, and with it every unit hash, stays the same across the steps.
    let build = |app: &str| exec(cargo_in().args(["build", "-p", app]));
    let linked_of = |app: &str| linked(&run_exe(&exe(&target_dir, "debug", app)).stdout, app).unwrap_or_default();

    for app in APPS {
        if r.require(&format!("rerun {app} initial build"), &build(app)) {
            let got = linked_of(app);
            r.check(got == strings(&["feat-plain"]), format!("rerun {app} before `cargo add`: linked {got:?}"));
        }
    }

    for app in APPS {
        let out = exec(cargo_in().args(["add", "-p", app, "--path", "../../features/feat-late"]));
        r.require(&format!("rerun cargo add -p {app} feat-late"), &out);
    }
    for app in ["app-t", "app-m"] {
        let out = build(app);
        if r.require(&format!("rerun {app} build after cargo add"), &out) {
            let got = linked_of(app);
            r.check(
                got == strings(&["feat-late", "feat-plain"]),
                format!("rerun {app}: `cargo add` alone links feat-late (build script re-ran on the Cargo.toml change, rebuild {} ms): {got:?}", out.millis),
            );
        }
    }
    let out = build("app-stale");
    if r.require("rerun app-stale build after cargo add", &out) {
        let got = linked_of("app-stale");
        let warned = unused_dependency_warnings(&out.stderr);
        r.check(
            got == strings(&["feat-plain"]) && warned == strings(&["feat-late"]),
            format!(
                "rerun app-stale (rerun-if-changed=build.rs only): the build script did not re-run, feat-late is not linked {got:?}; only cargo's unused_dependencies warning {warned:?} shows the stale list"
            ),
        );
    }
    touch(&dir.join("app-stale/build.rs"));
    if r.require("rerun app-stale build after touching build.rs", &build("app-stale")) {
        let got = linked_of("app-stale");
        r.check(
            got == strings(&["feat-late", "feat-plain"]),
            format!("rerun app-stale after its own rerun condition fired: linked {got:?}"),
        );
    }

    for app in APPS {
        let out = exec(cargo_in().args(["remove", "-p", app, "feat-late"]));
        r.require(&format!("rerun cargo remove -p {app} feat-late"), &out);
    }
    for app in ["app-t", "app-m"] {
        if r.require(&format!("rerun {app} build after cargo remove"), &build(app)) {
            let got = linked_of(app);
            r.check(
                got == strings(&["feat-plain"]),
                format!("rerun {app}: `cargo remove` alone unlinks feat-late: {got:?}"),
            );
        }
    }
    let out = build("app-stale");
    r.check(
        !out.ok && out.stderr.contains("can't find crate for `feat_late`"),
        format!(
            "rerun app-stale must not compile after `cargo remove`: its stale list still names feat-late, which Cargo no longer passes ({})",
            first_error(&out.stderr)
        ),
    );

    let unchanged = APPS.iter().zip(&sources).all(|(a, h)| file_hash(&dir.join(a).join("src/main.rs")) == *h);
    r.check(unchanged, "rerun: no src/main.rs was edited at any step (only `cargo add` / `cargo remove` and one touch of app-stale/build.rs)");
}

fn route_b(r: &mut Runner) {
    let dir = root().join("target/rerun-b");
    remove_dir(&dir);
    copy_dir(&root().join("fixtures/rerun-b"), &dir);
    let source = file_hash(&dir.join("app-rb/src/main.rs"));
    let app = exe(&dir.join("target"), "debug", "app-rb");
    let cargo_in = |args: &[&str]| {
        let mut cmd = cargo();
        cmd.current_dir(&dir).args(args);
        exec(&mut cmd)
    };
    let wired = || {
        let stdout = run_exe(&app).stdout;
        stdout
            .lines()
            .find_map(|l| l.strip_prefix("RESULT app-rb wired=["))
            .map(|rest| rest.trim_end().trim_end_matches(']').to_owned())
            .unwrap_or_default()
    };

    if r.require("rerun route-b app-rb initial build", &cargo_in(&["build"])) {
        let got = wired();
        r.check(got == "b-log,b-mail", format!("rerun route-b app-rb before `cargo add`: wired [{got}]"));
    }
    r.require(
        "rerun route-b cargo add b-metrics",
        &cargo_in(&["add", "-p", "app-rb", "--path", "../../route-b/b-metrics"]),
    );
    if r.require("rerun route-b build after cargo add", &cargo_in(&["build"])) {
        let got = wired();
        r.check(
            got == "b-log,b-mail,b-metrics",
            format!("rerun route-b `cargo add b-metrics`: the build script (watching only build.rs) re-ran because its set of `links` dependencies changed; wired [{got}]"),
        );
    }
    r.require("rerun route-b cargo remove b-log", &cargo_in(&["remove", "-p", "app-rb", "b-log"]));
    let out = cargo_in(&["build"]);
    let message = out.stderr.lines().map(str::trim).find(|l| l.contains("requires `Log`")).unwrap_or("").to_owned();
    r.check(
        !out.ok && !message.is_empty(),
        format!("rerun route-b `cargo remove b-log` must not compile: the re-run validation reports the missing provider ({message})"),
    );
    r.require("rerun route-b cargo add b-log", &cargo_in(&["add", "-p", "app-rb", "--path", "../../route-b/b-log"]));
    if r.require("rerun route-b build after adding b-log back", &cargo_in(&["build"])) {
        let got = wired();
        r.check(got == "b-log,b-mail,b-metrics", format!("rerun route-b b-log added back: wired [{got}]"));
    }
    r.check(file_hash(&dir.join("app-rb/src/main.rs")) == source, "rerun route-b: src/main.rs was never edited");
}

//! Route (a): the app's build script turns the manifest into `extern crate` lines. Checks
//! every dependency shape with both generators, the generator mistakes that must not
//! compile, the interaction with cargo's `unused_dependencies` lint, and a target key whose
//! `cfg` Cargo and rustc evaluate differently.

use std::fs;

use crate::{
    Runner, cargo, dev_exe, exe, exec, field, line_with, linked, root, run_exe, strings, tagged, touch,
    unused_dependency_warnings,
};

/// Active in every build on x86_64-pc-windows-msvc: plain, renamed, `[lib] name`,
/// workspace-inherited, workspace-inherited with `[lib] name`, `cfg(windows)`, target triple.
const BASE: [&str; 7] =
    ["feat-libname", "feat-plain", "feat-renamed", "feat-triple", "feat-windows", "feat-ws", "feat-ws-libname"];

pub fn run(r: &mut Runner) {
    shapes(r);
    library_names(r);
    dev_and_build_dependencies(r);
    lint(r);
    cfg_divergence(r);
}

fn shapes(r: &mut Runner) {
    let combos: [(&str, &[&str]); 4] = [
        ("", &[]),
        ("extras", &["feat-optional"]),
        ("feat-implicit", &["feat-implicit"]),
        ("all", &["feat-implicit", "feat-optional"]),
    ];
    for app in ["app-toml", "app-metadata"] {
        for (features, extra) in combos {
            let mut cmd = cargo();
            cmd.args(["build", "-p", app]);
            if !features.is_empty() {
                cmd.args(["--features", features]);
            }
            let label = format!("route-a {app} --features [{features}]");
            if !r.require(&format!("{label} builds"), &exec(&mut cmd)) {
                continue;
            }
            let out = run_exe(&dev_exe(app));
            let got = linked(&out.stdout, app);
            let expected = strings(&[&BASE[..], extra].concat());
            r.check(
                got.as_ref() == Some(&expected),
                format!(
                    "{label}: linked {:?}: exactly the active normal dependencies; feat-unix (cfg(unix)), feat-dev (dev) and feat-build (build) absent",
                    got.unwrap_or_default()
                ),
            );
            if features.is_empty() {
                for line in tagged(&out.stdout, "SCANNED").chain(tagged(&out.stdout, "SKIPPED")) {
                    r.result(line);
                }
                if let Some(line) = line_with(&out.stdout, "RESULT", &format!("RESULT {app} scan-micros")) {
                    r.result(&line["RESULT ".len()..]);
                }
            }
            if app == "app-toml" && features == "extras" {
                let env = line_with(&out.stdout, "RESULT", "feature-env=")
                    .and_then(|l| field(l, "feature-env"))
                    .unwrap_or("");
                r.check(
                    env == "CARGO_FEATURE_EXTRAS",
                    format!(
                        "route-a CARGO_FEATURE_* with --features extras is [{env}]: feat-optional (enabled by `extras = [\"dep:feat-optional\"]`) has no variable, so the build script must read [features] to know it is active"
                    ),
                );
            }
        }
    }
}

/// `[lib] name` of a registry package: only `cargo metadata` knows it.
fn library_names(r: &mut Runner) {
    let out = exec(cargo().args(["build", "-p", "toml-md5"]));
    r.check(
        !out.ok && out.stderr.contains("can't find crate for `md_5`"),
        format!(
            "route-a toml-md5 must not compile: scan-toml cannot read a registry manifest and guesses `md_5` for md-5 (rustc: {})",
            first_error(&out.stderr)
        ),
    );
    let out = exec(cargo().args(["build", "-p", "toml-md5-renamed"]));
    r.check(
        out.ok,
        "route-a toml-md5-renamed (control: `md5 = { package = \"md-5\" }`, the key is the crate name) compiles",
    );
    let out = run_exe(&dev_exe("app-metadata"));
    let md5 = line_with(&out.stdout, "SCANNED", "name=md5 ");
    r.check(
        md5.is_some(),
        "route-a app-metadata compiled `extern crate md5 as _;`: cargo metadata reports the real library name of the registry package md-5",
    );
    let names = |flag: &str| -> Vec<&str> {
        let mut v: Vec<&str> = tagged(&out.stdout, "SCANNED")
            .filter(|l| field(l, "marked") == Some(flag))
            .filter_map(|l| field(l, "name"))
            .collect();
        v.sort_unstable();
        v
    };
    let (marked, unmarked) = (names("yes"), names("no"));
    r.check(
        unmarked == ["md5", "registry"] && marked.len() >= BASE.len(),
        format!(
            "route-a cargo metadata exposes every dependency's [package.metadata.di]: marked {marked:?}, unmarked {unmarked:?} (a generator could skip non-feature crates)"
        ),
    );
}

fn dev_and_build_dependencies(r: &mut Runner) {
    let out = exec(cargo().args(["build", "-p", "naive-control"]));
    if r.require("route-a naive-control builds", &out) {
        let got = linked(&run_exe(&dev_exe("naive-control")).stdout, "naive-control");
        r.check(
            got == Some(strings(&["feat-plain"])),
            format!(
                "route-a naive-control (control): dev- and build-dependencies left out, linked {:?}",
                got.unwrap_or_default()
            ),
        );
    }
    let out = exec(cargo().args(["build", "-p", "naive-dev"]));
    r.check(
        !out.ok && out.stderr.contains("can't find crate for `feat_dev`"),
        format!(
            "route-a naive-dev must not compile: Cargo passes the dev-dependency feat-dev to test targets only ({})",
            first_error(&out.stderr)
        ),
    );
    let out = exec(cargo().args(["build", "-p", "naive-build"]));
    r.check(
        !out.ok && out.stderr.contains("can't find crate for `scan_toml`"),
        format!(
            "route-a naive-build must not compile: Cargo passes the build-dependency scan-toml to build.rs only ({})",
            first_error(&out.stderr)
        ),
    );
    let out = exec(cargo().args(["test", "-p", "app-toml", "--test", "registered", "--", "--nocapture"]));
    let got = linked(&out.stdout, "app-toml-integration-test").unwrap_or_default();
    r.check(
        out.ok && got.contains(&"feat-dev".to_owned()) && got.contains(&"feat-plain".to_owned()),
        format!("route-a app-toml integration test includes dev_features.rs too and links feat-dev: {got:?}"),
    );
}

fn lint(r: &mut Runner) {
    touch(&root().join("app-unlisted/src/main.rs"));
    let out = exec(cargo().args(["build", "-p", "app-unlisted"]));
    if r.require("route-a app-unlisted builds", &out) {
        let warned = unused_dependency_warnings(&out.stderr);
        let got = linked(&run_exe(&dev_exe("app-unlisted")).stdout, "app-unlisted").unwrap_or_default();
        r.check(
            warned == strings(&["alias", "feat-libname", "feat-plain", "feat-windows", "feat-ws", "feat-ws-libname"]) && got.is_empty(),
            format!(
                "route-a app-unlisted (no generator): stable cargo's unused_dependencies lint (warn by default) flags every listed feature {warned:?}, and none is linked {got:?}"
            ),
        );
    }

    let probe_exe = dev_exe("lint-probe");
    let _ = fs::remove_file(&probe_exe);
    touch(&root().join("probes-a/lint-probe/src/main.rs"));
    let out = exec(cargo().args(["build", "-p", "lint-probe"]));
    r.check(
        !out.ok && out.code == Some(101) && out.stderr.contains("error: unused dependency `feat-plain`"),
        format!(
            "route-a lint-probe must not compile: `unused_dependencies = \"deny\"` and feat-plain never named ({})",
            first_error(&out.stderr)
        ),
    );
    r.check(
        probe_exe.is_file(),
        "route-a lint-probe: the lint runs after rustc, so the failed build still left target/debug/lint-probe.exe behind",
    );
    touch(&root().join("probes-a/naive-control/src/main.rs"));
    let out = exec(cargo().args(["build", "-p", "naive-control"]));
    r.check(
        out.ok && unused_dependency_warnings(&out.stderr).is_empty() && !out.stderr.contains("unused dependency"),
        "route-a naive-control (control, same manifest and denied lint, includes the generated file) compiles: the `extern crate` lines count as uses",
    );
    touch(&root().join("probes-a/lint-build-probe/build.rs"));
    let out = exec(cargo().args(["build", "-p", "lint-build-probe"]));
    r.check(
        !out.ok && out.stderr.contains("error: unused dependency `feat-build`"),
        format!(
            "route-a lint-build-probe must not compile: naive-control plus a build-dependency build.rs never names; the lint covers build-dependencies too ({})",
            first_error(&out.stderr)
        ),
    );
    touch(&root().join("app-toml/src/main.rs"));
    let out = exec(cargo().args(["build", "-p", "app-toml"]));
    r.check(
        out.ok && !out.stderr.contains("unused dependency"),
        "route-a app-toml compiles with `unused_dependencies = \"deny\"` (its build.rs names its build-dependency feat-build)",
    );
}

/// `[target.'cfg(debug_assertions)'.dependencies]`: Cargo selects dependencies with the
/// `cfg` values of `rustc --print=cfg`, where `debug_assertions` is always on.
fn cfg_divergence(r: &mut Runner) {
    let manifest = root().join("fixtures/cfgdiv/Cargo.toml");
    let target_dir = root().join("target/fixtures/cfgdiv");
    let build = |extra: &[&str]| {
        let mut cmd = cargo();
        cmd.arg("build").arg("--manifest-path").arg(&manifest).arg("--target-dir").arg(&target_dir).args(extra);
        exec(&mut cmd)
    };
    let out = build(&[]);
    if r.require("route-a cfgdiv dev builds", &out) {
        r.check(
            out.stderr.contains("Found `debug_assertions` in `target.'cfg(...)'.dependencies`"),
            "route-a cfgdiv: Cargo warns that `debug_assertions` in a target key \"will not work as expected\"",
        );
        for app in ["cfgdiv-toml", "cfgdiv-metadata"] {
            let out = run_exe(&exe(&target_dir, "debug", app));
            let got = linked(&out.stdout, app);
            r.check(
                got == Some(strings(&["feat-dbg"])) && out.stdout.contains("cfg-debug-assertions=true"),
                format!("route-a cfgdiv dev: {app} links {:?}", got.unwrap_or_default()),
            );
        }
    }
    let out = build(&["--release", "-p", "cfgdiv-toml"]);
    r.check(
        !out.ok && out.stderr.contains("can't find crate for `feat_nodbg`"),
        format!(
            "route-a cfgdiv-toml --release must not compile: the copied `#[cfg(not(debug_assertions))]` is true for rustc, but Cargo never passed feat-nodbg ({})",
            first_error(&out.stderr)
        ),
    );
    let out = build(&["--release", "-p", "cfgdiv-metadata"]);
    if r.require("route-a cfgdiv-metadata --release builds", &out) {
        let out = run_exe(&exe(&target_dir, "release", "cfgdiv-metadata"));
        let got = linked(&out.stdout, "cfgdiv-metadata");
        let line = line_with(&out.stdout, "RESULT", "cfg-debug-assertions").unwrap_or("");
        r.check(
            got == Some(strings(&["feat-dbg"]))
                && field(line, "cfg-debug-assertions") == Some("false")
                && field(line, "build-script-CARGO_CFG_DEBUG_ASSERTIONS") == Some("false"),
            format!(
                "route-a cfgdiv-metadata --release (control) links {:?} although cfg!(debug_assertions) is false: it follows Cargo's choice; a build script evaluating the key from CARGO_CFG_* would disagree with Cargo too ({line})",
                got.unwrap_or_default()
            ),
        );
    }
}

/// The first `error` line, for the text of a must-not-compile check.
pub fn first_error(stderr: &str) -> String {
    stderr.lines().map(str::trim).find(|l| l.starts_with("error")).unwrap_or("no error line").to_owned()
}

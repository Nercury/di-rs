//! Checks that have to drive cargo itself: must-not-compile crates, binary
//! sizes, rust-embed's mode switch, rebuild triggers and the dev loop, and
//! `links` constraints.
//!
//! xtask-style: every nested build runs through `rustup run <toolchain>
//! cargo` with its own target dir under `target/probe-runner/`, so it never
//! waits on the outer `cargo run`. Generated workspaces (rebuild triggers,
//! `links` cases) also live there, each with its own `[workspace]` table and
//! a copy of this workspace's Cargo.lock so they build `--offline` with the
//! same crate versions.
//!
//! ```text
//! cargo +stable run -p probe-runner -- fail             askama must-not-compile cases (check 4)
//! cargo +stable run -p probe-runner -- size             binary size per mechanism
//! cargo +stable run -p probe-runner -- modes            rust-embed mode under per-package profile overrides
//! cargo +stable run -p probe-runner -- rebuild          rebuild triggers per mechanism (dev, release) + env-redirect
//! cargo +stable run -p probe-runner -- env-redirect     env-var redirect of a feature's embed folder only
//! cargo +stable run -p probe-runner -- rebuild-nightly  directory tracking on nightly: include_dir's `nightly` feature, proc_macro::tracked::path
//! cargo +stable run -p probe-runner -- loop             touch real asset files, see what recompiles and how long it takes
//! cargo +stable run -p probe-runner -- links            `links` uniqueness and metadata rules (check 5)
//! cargo +stable run -p probe-runner                     all of the above
//! ```
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt::Display;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Instant, SystemTime};

static FAILURES: AtomicU32 = AtomicU32::new(0);

fn check(id: &str, ok: bool, detail: impl Display) {
    if !ok {
        FAILURES.fetch_add(1, Ordering::Relaxed);
    }
    println!("{} {id}: {detail}", if ok { "PASS" } else { "FAIL" });
}

fn result(id: &str, detail: impl Display) {
    println!("RESULT {id}: {detail}");
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn scratch(name: &str) -> PathBuf {
    root().join("target").join("probe-runner").join(name)
}

struct Run {
    ok: bool,
    stderr: String,
    secs: f64,
}

/// `rustup run <toolchain> cargo <args>`; `target_dir` None keeps the
/// default `<cwd>/target`.
fn cargo(toolchain: &str, cwd: &Path, target_dir: Option<&Path>, args: &[&str]) -> Run {
    cargo_with(toolchain, cwd, target_dir, args, &[])
}

/// [`cargo`] with extra environment variables for the cargo process.
fn cargo_with(
    toolchain: &str,
    cwd: &Path,
    target_dir: Option<&Path>,
    args: &[&str],
    envs: &[(&str, &str)],
) -> Run {
    let mut cmd = Command::new("rustup");
    cmd.envs(envs.iter().copied());
    cmd.args(["run", toolchain, "cargo"])
        .args(args)
        .current_dir(cwd)
        .env_remove("RUSTUP_TOOLCHAIN")
        .env("CARGO_TERM_COLOR", "never");
    match target_dir {
        Some(dir) => cmd.env("CARGO_TARGET_DIR", dir),
        None => cmd.env_remove("CARGO_TARGET_DIR"),
    };
    let start = Instant::now();
    let out = cmd.output().expect("rustup is on PATH");
    Run {
        ok: out.status.success(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        secs: start.elapsed().as_secs_f64(),
    }
}

fn tail(s: &str, n: usize) -> String {
    let lines: Vec<&str> = s.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// What a `cargo build -v` did, from its stderr.
#[derive(Default)]
struct BuildLog {
    compiled: Vec<String>,
    scripts_run: Vec<String>,
    dirty: BTreeMap<String, String>,
}

fn parse_build(stderr: &str) -> BuildLog {
    let mut log = BuildLog::default();
    for line in stderr.lines() {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix("Compiling ") {
            log.compiled
                .push(rest.split_whitespace().next().unwrap_or("").to_owned());
        } else if let Some(rest) = t.strip_prefix("Dirty ") {
            let (pkg, reason) = rest.split_once(": ").unwrap_or((rest, ""));
            let name = pkg.split_whitespace().next().unwrap_or("").to_owned();
            log.dirty.entry(name).or_insert_with(|| reason.to_owned());
        } else if let Some(cmd) = t.strip_prefix("Running `") {
            // A build script run, not a rustc call. cargo 1.100 runs
            // ...\build\<package>/<hash>\out\build_script_build; older layouts
            // used ...\build\<package>-<hash>\build-script-build.
            let cmd = cmd.trim_end_matches('`');
            let file = cmd.rsplit(['\\', '/']).next().unwrap_or("");
            if !file.starts_with("build_script_build") && !file.starts_with("build-script-build") {
                continue;
            }
            let segments: Vec<&str> = cmd.split(['\\', '/']).collect();
            let Some(i) = segments.iter().rposition(|s| *s == "build") else {
                continue;
            };
            let seg = segments.get(i + 1).copied().unwrap_or("");
            let name = match seg.rsplit_once('-') {
                Some((n, hash))
                    if hash.len() == 16 && hash.chars().all(|c| c.is_ascii_hexdigit()) =>
                {
                    n
                }
                _ => seg,
            };
            log.scripts_run.push(name.to_owned());
        }
    }
    log
}

fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

fn count(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .filter(|w| *w == needle)
        .count()
}

fn touch(path: &Path) {
    let f = fs::File::options().write(true).open(path).unwrap();
    f.set_modified(SystemTime::now()).unwrap();
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

// ---------------------------------------------------------------- fail ----

fn fail() {
    let run = cargo(
        "stable",
        &root(),
        Some(&scratch("fail")),
        &[
            "build",
            "-p",
            "askama-extern-fail",
            "--message-format=short",
        ],
    );
    check(
        "fail.askama-extern-fail.does-not-compile",
        !run.ok,
        "askama-extern-fail is rejected by the askama derive",
    );
    let cases = [
        (
            "A.extends-foreign-by-name",
            "template \"post.html\" not found in directories",
        ),
        (
            "B.extends-foreign-by-namespace",
            "template \"@blog/post.html\" not found in directories",
        ),
        ("C.override-extends-same-name", "cyclic dependency in graph"),
        (
            "D.include_str-as-source",
            "template attribute `source` expects a literal",
        ),
    ];
    let lines: Vec<&str> = run.stderr.lines().collect();
    for (id, needle) in cases {
        let at = lines.iter().position(|l| l.contains(needle));
        // A message ending in "[" continues on the next line (askama's cycle report).
        let shown = at.map(|i| match lines[i].trim_end().ends_with('[') {
            true => format!(
                "{} {}",
                lines[i].trim(),
                lines.get(i + 1).map_or("", |l| l.trim())
            ),
            false => lines[i].trim().to_owned(),
        });
        check(
            &format!("fail.askama.{id}"),
            shown.is_some(),
            shown.unwrap_or_else(|| format!("not found: {needle}")),
        );
    }
}

// ---------------------------------------------------------------- size ----

const MARKERS: [(&str, &str); 4] = [
    ("post.html", "MARKER:blog-post-html"),
    ("blog.css", "MARKER:blog-css"),
    ("theme.css", "MARKER:theme-css"),
    ("big", "MARKER:big-asset"),
];

fn markers(path: &Path) -> BTreeMap<&'static str, usize> {
    let bytes = fs::read(path).unwrap();
    MARKERS
        .iter()
        .map(|(name, m)| (*name, count(&bytes, m.as_bytes())))
        .collect()
}

fn size() {
    let target = scratch("size");
    let run = cargo(
        "stable",
        &root(),
        Some(&target),
        &["build", "--release", "-p", "size-probe", "--bins"],
    );
    if !run.ok {
        check("size.build", false, tail(&run.stderr, 20));
        return;
    }
    let dir = target.join("release");
    let size_of = |bin: &str| fs::metadata(dir.join(exe(bin))).unwrap().len() as i64;
    let base = size_of("sz_baseline");
    result("size.release.sz_baseline", format!("{base} bytes"));
    let bins = [
        "sz_include_bytes",
        "sz_linkme",
        "sz_rust_embed",
        "sz_include_dir",
        "sz_link_feature",
        "sz_minijinja",
        "sz_askama",
        "sz_big_include_bytes",
        "sz_big_linkme",
        "sz_big_rust_embed",
        "sz_big_include_dir",
        "sz_big_rust_embed_len_only",
    ];
    let mut deltas = BTreeMap::new();
    let mut found = BTreeMap::new();
    for bin in bins {
        let s = size_of(bin);
        let m = markers(&dir.join(exe(bin)));
        result(
            &format!("size.release.{bin}"),
            format!(
                "{s} bytes ({:+} vs baseline), embedded copies {m:?}",
                s - base
            ),
        );
        deltas.insert(bin, s - base);
        found.insert(bin, m);
    }
    const MIB: i64 = 1 << 20;
    for bin in [
        "sz_big_include_bytes",
        "sz_big_linkme",
        "sz_big_rust_embed",
        "sz_big_include_dir",
    ] {
        let over = deltas[bin] - MIB;
        check(
            &format!("size.per-byte.{bin}"),
            (0..16 * 1024).contains(&over) && found[bin]["big"] == 1,
            format!("a 1 MiB asset costs 1 MiB + {over} bytes, one copy"),
        );
    }
    check(
        "size.len-only-pitfall",
        deltas["sz_big_rust_embed_len_only"] < 16 * 1024
            && found["sz_big_rust_embed_len_only"]["big"] == 0,
        format!(
            "using only .len() of a 1 MiB rust-embed file: {:+} bytes, data dropped by the optimiser",
            deltas["sz_big_rust_embed_len_only"]
        ),
    );
    check(
        "size.unused-static-stripped",
        found["sz_include_bytes"]["theme.css"] == 0,
        "an include_bytes! static nobody references is not in the binary",
    );
    check(
        "size.linking-brings-registrations",
        found["sz_link_feature"]["post.html"] == 1 && found["sz_link_feature"]["blog.css"] == 1,
        "naming one &str of feature-blog links its #[used] linkme registrations (blog.css included although unused)",
    );

    let run = cargo(
        "stable",
        &root(),
        Some(&target),
        &[
            "build",
            "--release",
            "-p",
            "size-probe",
            "--bin",
            "sz_minijinja",
            "--features",
            "minijinja-default",
        ],
    );
    if run.ok {
        let s = size_of("sz_minijinja");
        result(
            "size.release.sz_minijinja-default-features",
            format!(
                "{s} bytes ({:+} vs baseline; minimal features: {:+})",
                s - base,
                deltas["sz_minijinja"]
            ),
        );
    } else {
        check("size.minijinja-default.build", false, tail(&run.stderr, 20));
    }

    // Debug profile: rust-embed does not embed, include_dir does.
    let run = cargo(
        "stable",
        &root(),
        Some(&target),
        &[
            "build",
            "-p",
            "size-probe",
            "--bin",
            "sz_rust_embed",
            "--bin",
            "sz_include_dir",
        ],
    );
    if run.ok {
        let debug = target.join("debug");
        let embed = markers(&debug.join(exe("sz_rust_embed")))["post.html"];
        let incdir = markers(&debug.join(exe("sz_include_dir")))["post.html"];
        check(
            "size.debug.embedding",
            embed == 0 && incdir == 1,
            format!(
                "dev profile copies of post.html: rust-embed {embed} (reads disk), include_dir {incdir}"
            ),
        );
    } else {
        check("size.debug.build", false, tail(&run.stderr, 20));
    }

    // The app: blog's asset table is a static, the theme's a const.
    let run = cargo(
        "stable",
        &root(),
        Some(&target),
        &["build", "--release", "-p", "app"],
    );
    if run.ok {
        let m = markers(&dir.join(exe("app")));
        result(
            "size.release.app",
            format!("{} bytes, embedded copies {m:?}", size_of("app")),
        );
        check(
            "size.static-vs-const",
            m["post.html"] == 1 && m["blog.css"] == 1 && m["theme.css"] == 2,
            "blog files (static table) once; theme.css (const table named by app and by theme) twice",
        );
    } else {
        check("size.app.build", false, tail(&run.stderr, 20));
    }
}

// --------------------------------------------------------------- modes ----

/// rust-embed's disk-vs-embedded switch is `cfg(debug_assertions)`, read in
/// every crate that derives `RustEmbed` and in rust-embed itself (its
/// `Filenames` enum has cfg-gated variants). Can one crate be switched to
/// "embedded" in a dev build with per-package profile overrides?
/// sz_rust_embed derives RustEmbed and links feature-blog, which does too.
fn modes() {
    let target = scratch("modes");
    let off = |pkg: &str| format!("profile.dev.package.{pkg}.debug-assertions=false");
    let cases: [(&str, &[&str]); 3] = [
        ("deriving-crate-only", &["size-probe"]),
        (
            "deriving-crate-and-rust-embed",
            &["size-probe", "rust-embed"],
        ),
        (
            "every-deriving-crate-and-rust-embed",
            &["size-probe", "rust-embed", "feature-blog"],
        ),
    ];
    for (id, pkgs) in cases {
        let overrides: Vec<String> = pkgs.iter().map(|p| off(p)).collect();
        let mut args = vec!["build", "-p", "size-probe", "--bin", "sz_rust_embed"];
        for o in &overrides {
            args.extend(["--config", o.as_str()]);
        }
        let run = cargo("stable", &root(), Some(&target), &args);
        let detail = if run.ok {
            let copies = markers(&target.join("debug").join(exe("sz_rust_embed")))["post.html"];
            format!("builds; {copies} embedded copy of post.html in the dev binary")
        } else {
            let err = run
                .stderr
                .lines()
                .find(|l| l.starts_with("error["))
                .unwrap_or("");
            let krate = run
                .stderr
                .lines()
                .find(|l| l.contains("could not compile"))
                .unwrap_or("");
            format!("{} / {}", err.trim(), krate.trim())
        };
        let want_ok = id == "every-deriving-crate-and-rust-embed";
        check(
            &format!("modes.{id}"),
            run.ok == want_ok,
            format!("debug-assertions=false for {pkgs:?}: {detail}"),
        );
    }
}

// ------------------------------------------------------------- rebuild ----

const WS_PACKAGE: &str = r#"version = "0.1.0"
edition = "2024"
publish = false
"#;

fn package(name: &str, deps: &str) -> String {
    format!("[package]\nname = \"{name}\"\n{WS_PACKAGE}\n[dependencies]\n{deps}")
}

/// One crate per mechanism, each over its own `assets/` dir, plus a binary
/// that prints what every mechanism currently sees.
fn write_mechanism_ws(ws: &Path, nightly: bool) {
    let snapshot_embed = r#"
pub fn snapshot() -> String {
    let content = Assets::get("a.txt")
        .map(|f| String::from_utf8_lossy(&f.data).trim().to_owned())
        .unwrap_or_default();
    let mut files: Vec<String> = Assets::iter().map(|f| f.into_owned()).collect();
    files.sort();
    format!("content={content};files={}", files.join(","))
}
"#;
    let embed_lib = format!(
        "#[derive(rust_embed::RustEmbed)]\n#[folder = \"assets/\"]\nstruct Assets;\n{snapshot_embed}"
    );
    let incdir_lib = r#"
static ASSETS: include_dir::Dir<'static> = include_dir::include_dir!("$CARGO_MANIFEST_DIR/assets");

pub fn snapshot() -> String {
    let content = ASSETS.get_file("a.txt").and_then(|f| f.contents_utf8()).unwrap_or("").trim();
    let mut files: Vec<String> = ASSETS.files().map(|f| f.path().display().to_string()).collect();
    files.sort();
    format!("content={content};files={}", files.join(","))
}
"#;
    let rerun_build = "fn main() {\n    println!(\"cargo::rerun-if-changed=assets\");\n}\n";

    let mut members: Vec<&str> = Vec::new();
    let mut add = |name: &'static str, deps: &str, lib: &str, build: Option<&str>| {
        let dir = ws.join(name);
        write(&dir.join("Cargo.toml"), &package(name, deps));
        write(&dir.join("src/lib.rs"), lib);
        if let Some(b) = build {
            write(&dir.join("build.rs"), b);
        }
        write(&dir.join("assets/a.txt"), "original");
        members.push(name);
    };
    if nightly {
        // include_dir 0.7.4's `nightly` feature no longer compiles (see
        // `include_dir_nightly_feature`), so this is the same idea written
        // against today's API: a proc macro that embeds a directory and
        // reports the directory itself with proc_macro::tracked::path.
        let mac = ws.join("tracked_dir_macro");
        write(
            &mac.join("Cargo.toml"),
            &format!(
                "[package]\nname = \"tracked_dir_macro\"\n{WS_PACKAGE}\n[lib]\nproc-macro = true\n"
            ),
        );
        write(&mac.join("src/lib.rs"), TRACKED_DIR_MACRO);
        add(
            "m_tracked_dir",
            "tracked_dir_macro = { path = \"../tracked_dir_macro\" }\n",
            TRACKED_DIR_LIB,
            None,
        );
        members.push("tracked_dir_macro");
    } else {
        let incdir_dep = "include_dir = \"=0.7.4\"\n";
        add(
            "m_include_str",
            "",
            "pub fn snapshot() -> String {\n    format!(\"content={};files=a.txt\", include_str!(\"../assets/a.txt\").trim())\n}\n",
            None,
        );
        add(
            "m_rust_embed",
            "rust-embed = \"=8.14.0\"\n",
            &embed_lib,
            None,
        );
        add(
            "m_rust_embed_rerun",
            "rust-embed = \"=8.14.0\"\n",
            &embed_lib,
            Some(rerun_build),
        );
        add("m_include_dir", incdir_dep, incdir_lib, None);
        add(
            "m_include_dir_rerun",
            incdir_dep,
            incdir_lib,
            Some(rerun_build),
        );
        add(
            "m_askama",
            "askama = \"=0.16.1\"\n",
            "use askama::Template;\n\n#[derive(Template)]\n#[template(path = \"child.html\")]\nstruct Child;\n\npub fn snapshot() -> String {\n    format!(\"content={};files=n/a\", Child.render().unwrap().trim())\n}\n",
            None,
        );
        // askama: the child lives in m_askama, the parent in another directory
        // (standing in for another crate's template dir).
        write(
            &ws.join("m_askama/askama.toml"),
            "[general]\ndirs = [\"templates\", \"../m_askama_parent/templates\"]\n",
        );
        write(
            &ws.join("m_askama/templates/child.html"),
            "{% extends \"parent.html\" %}{% block body %}child{% endblock %}",
        );
        write(
            &ws.join("m_askama_parent/templates/parent.html"),
            "parent:{% block body %}{% endblock %}",
        );
    }

    let probes: Vec<&str> = members
        .iter()
        .copied()
        .filter(|m| m.starts_with("m_"))
        .collect();
    let deps: String = probes
        .iter()
        .map(|m| format!("{m} = {{ path = \"../{m}\" }}\n"))
        .collect();
    let calls: String = probes
        .iter()
        .map(|m| format!("    println!(\"{m} {{}}\", {m}::snapshot());\n"))
        .collect();
    write(
        &ws.join("probe_bin/Cargo.toml"),
        &package("probe_bin", &deps),
    );
    write(
        &ws.join("probe_bin/src/main.rs"),
        &format!("fn main() {{\n{calls}}}\n"),
    );
    members.push("probe_bin");

    let list: String = members.iter().map(|m| format!("\"{m}\", ")).collect();
    write(
        &ws.join("Cargo.toml"),
        &format!(
            "# Generated by probe-runner.\n[workspace]\nresolver = \"3\"\nmembers = [{list}]\n"
        ),
    );
    if !ws.join("Cargo.lock").exists() {
        fs::copy(root().join("Cargo.lock"), ws.join("Cargo.lock")).unwrap();
    }
}

/// Nightly-only proc macro: embeds every file of a directory and tells rustc
/// (and so cargo's dep-info) about the directory itself.
const TRACKED_DIR_MACRO: &str = r##"#![feature(proc_macro_tracked_path)]
use proc_macro::TokenStream;
use std::path::PathBuf;

#[proc_macro]
pub fn embed_dir(input: TokenStream) -> TokenStream {
    let rel = input.to_string();
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join(rel.trim_matches('"'));
    proc_macro::tracked::path(&dir);
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    let items: Vec<String> = files
        .iter()
        .map(|p| format!("({:?}, include_bytes!({:?}) as &[u8])", p.file_name().unwrap().to_str().unwrap(), p.to_str().unwrap()))
        .collect();
    format!("&[{}]", items.join(", ")).parse().unwrap()
}
"##;

const TRACKED_DIR_LIB: &str = r##"static FILES: &[(&str, &[u8])] = tracked_dir_macro::embed_dir!("assets");

pub fn snapshot() -> String {
    let content = FILES
        .iter()
        .find(|(n, _)| *n == "a.txt")
        .map(|(_, b)| String::from_utf8_lossy(b).trim().to_owned())
        .unwrap_or_default();
    let files: Vec<&str> = FILES.iter().map(|(n, _)| *n).collect();
    format!("content={content};files={}", files.join(","))
}
"##;

/// include_dir's own `nightly` feature against the installed nightly.
fn include_dir_nightly_feature() {
    let ws = scratch("include-dir-nightly-feature");
    write(
        &ws.join("Cargo.toml"),
        &format!(
            "[workspace]\n\n[package]\nname = \"incdir_nightly\"\n{WS_PACKAGE}\n[dependencies]\n\
             include_dir = {{ version = \"=0.7.4\", features = [\"nightly\"] }}\n"
        ),
    );
    write(&ws.join("src/lib.rs"), "");
    if !ws.join("Cargo.lock").exists() {
        fs::copy(root().join("Cargo.lock"), ws.join("Cargo.lock")).unwrap();
    }
    let run = cargo("nightly", &ws, None, &["build", "--offline"]);
    let errors: Vec<&str> = run
        .stderr
        .lines()
        .filter(|l| l.starts_with("error["))
        .collect();
    check(
        "rebuild-nightly.include_dir-nightly-feature",
        !run.ok && !errors.is_empty(),
        format!(
            "include_dir 0.7.4 with features = [\"nightly\"] does not build on this nightly: {errors:?}"
        ),
    );
}

#[derive(Clone, Copy, PartialEq)]
enum Scenario {
    Edit,
    Add,
}

/// (visible before rebuilding, recompiled by `cargo build`, visible after).
fn expected(name: &str, release: bool, scenario: Scenario) -> Option<[bool; 3]> {
    use Scenario::*;
    Some(match (name, scenario) {
        ("m_include_str" | "m_askama", Edit) => [false, true, true],
        ("m_include_str" | "m_askama", Add) => return None,
        ("m_rust_embed", Edit) if release => [false, true, true],
        ("m_rust_embed", Edit) => [true, false, true],
        ("m_rust_embed", Add) if release => [false, false, false],
        ("m_rust_embed", Add) => [true, false, true],
        ("m_rust_embed_rerun", _) if release => [false, true, true],
        ("m_rust_embed_rerun", _) => [true, true, true],
        ("m_include_dir", Edit) => [false, true, true],
        ("m_include_dir", Add) => [false, false, false],
        ("m_include_dir_rerun", _) => [false, true, true],
        ("m_tracked_dir", _) => [false, true, true],
        _ => return None,
    })
}

fn snapshot(bin: &Path) -> BTreeMap<String, (String, String)> {
    let out = Command::new(bin).output().expect("probe_bin runs");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let (name, rest) = l.split_once(' ')?;
            let (content, files) = rest.split_once(";files=")?;
            Some((
                name.to_owned(),
                (
                    content.trim_start_matches("content=").to_owned(),
                    files.to_owned(),
                ),
            ))
        })
        .collect()
}

fn rebuild(toolchain: &str, nightly: bool) {
    let label = if nightly {
        "rebuild-nightly"
    } else {
        "rebuild"
    };
    for release in [false, true] {
        let profile = if release { "release" } else { "dev" };
        let ws = scratch(&format!("{label}-{toolchain}-{profile}"));
        // Fresh sources every run; the target dir inside is kept.
        for entry in fs::read_dir(&ws).into_iter().flatten().flatten() {
            if entry.file_name() != "target" && entry.file_name() != "Cargo.lock" {
                let p = entry.path();
                if p.is_dir() {
                    fs::remove_dir_all(p).unwrap();
                } else {
                    fs::remove_file(p).unwrap();
                }
            }
        }
        write_mechanism_ws(&ws, nightly);
        let mut args = vec!["build", "-v", "--offline", "-p", "probe_bin"];
        if release {
            args.push("--release");
        }
        let first = cargo(toolchain, &ws, None, &args);
        if !first.ok {
            check(
                &format!("{label}.{profile}.build"),
                false,
                tail(&first.stderr, 25),
            );
            continue;
        }
        let bin = ws
            .join("target")
            .join(if release { "release" } else { "debug" })
            .join(exe("probe_bin"));
        let names: Vec<String> = snapshot(&bin).into_keys().collect();
        result(&format!("{label}.{profile}.mechanisms"), names.join(" "));

        for scenario in [Scenario::Edit, Scenario::Add] {
            let tag = if scenario == Scenario::Edit {
                "edit"
            } else {
                "add"
            };
            for name in &names {
                let dir = ws.join(name);
                match scenario {
                    Scenario::Edit if name == "m_askama" => {
                        let p = ws.join("m_askama_parent/templates/parent.html");
                        let t = fs::read_to_string(&p).unwrap();
                        write(&p, &format!("{t}-edited"));
                    }
                    Scenario::Edit => write(&dir.join("assets/a.txt"), "original-edited"),
                    Scenario::Add => {
                        if dir.join("assets").is_dir() {
                            write(&dir.join("assets/b.txt"), "new file");
                        }
                    }
                }
            }
            let before = snapshot(&bin);
            let run = cargo(toolchain, &ws, None, &args);
            let log = parse_build(&run.stderr);
            let after = snapshot(&bin);
            for name in &names {
                let seen = |snap: &BTreeMap<String, (String, String)>| {
                    snap.get(name)
                        .is_some_and(|(content, files)| match scenario {
                            Scenario::Edit => content.ends_with("-edited"),
                            Scenario::Add => files.split(',').any(|f| f == "b.txt"),
                        })
                };
                let got = [seen(&before), log.compiled.contains(name), seen(&after)];
                let script = log.scripts_run.contains(name);
                let reason = log.dirty.get(name).map_or("-", String::as_str);
                let detail = format!(
                    "visible-before-rebuild={} recompiled={} build-script-ran={script} visible-after-build={} | dirty: {reason}",
                    got[0], got[1], got[2]
                );
                let id = format!("{label}.{profile}.{tag}.{name}");
                match expected(name, release, scenario) {
                    Some(want) => check(&id, got == want, detail),
                    None => result(&id, format!("n/a ({detail})")),
                }
            }
            let others: Vec<&String> = log.compiled.iter().filter(|c| !names.contains(c)).collect();
            result(
                &format!("{label}.{profile}.{tag}.cascade"),
                format!("{:.1}s, also recompiled: {others:?}", run.secs),
            );
        }
    }
}

/// The only compile-time channel by which an app can redirect what a
/// feature's rust-embed/include_dir embeds: an environment variable the
/// feature names in its folder path (`$PROBE_ASSET_DIR`), set by the app's
/// environment or by `[env]` in .cargo/config.toml. Is a change noticed?
fn env_redirect() {
    let ws = scratch("env-redirect");
    for entry in fs::read_dir(&ws).into_iter().flatten().flatten() {
        let keep = entry.file_name() == "target" || entry.file_name() == "Cargo.lock";
        if !keep {
            let p = entry.path();
            if p.is_dir() {
                fs::remove_dir_all(p).unwrap()
            } else {
                fs::remove_file(p).unwrap()
            }
        }
    }
    let snapshot_lib = |head: &str| {
        format!(
            "{head}
{}",
            r#"
pub fn snapshot() -> String {
    format!("content={};files=-", content().trim())
}
"#
        )
    };
    let crates = [
        (
            "m_embed_env",
            "rust-embed = { version = \"=8.14.0\", features = [\"interpolate-folder-path\"] }
",
            "#[derive(rust_embed::RustEmbed)]
#[folder = \"$PROBE_ASSET_DIR\"]
struct Assets;
             fn content() -> String { Assets::get(\"a.txt\").map(|f| String::from_utf8_lossy(&f.data).into_owned()).unwrap_or_default() }",
            None,
        ),
        (
            "m_incdir_env",
            "include_dir = \"=0.7.4\"
",
            "static D: include_dir::Dir<'static> = include_dir::include_dir!(\"$PROBE_ASSET_DIR\");
             fn content() -> String { D.get_file(\"a.txt\").and_then(|f| f.contents_utf8()).unwrap_or(\"\").to_owned() }",
            None,
        ),
        (
            "m_incdir_env_tracked",
            "include_dir = \"=0.7.4\"
",
            "static D: include_dir::Dir<'static> = include_dir::include_dir!(\"$PROBE_ASSET_DIR\");
             fn content() -> String { D.get_file(\"a.txt\").and_then(|f| f.contents_utf8()).unwrap_or(\"\").to_owned() }",
            Some("fn main() {
    println!(\"cargo::rerun-if-env-changed=PROBE_ASSET_DIR\");
}
"),
        ),
    ];
    for (name, deps, head, build) in crates {
        write(&ws.join(name).join("Cargo.toml"), &package(name, deps));
        write(&ws.join(name).join("src/lib.rs"), &snapshot_lib(head));
        if let Some(b) = build {
            write(&ws.join(name).join("build.rs"), b);
        }
    }
    let names: Vec<&str> = crates.iter().map(|c| c.0).collect();
    let deps: String = names
        .iter()
        .map(|m| {
            format!(
                "{m} = {{ path = \"../{m}\" }}
"
            )
        })
        .collect();
    let calls: String = names
        .iter()
        .map(|m| {
            format!(
                "    println!(\"{m} {{}}\", {m}::snapshot());
"
            )
        })
        .collect();
    write(
        &ws.join("probe_bin/Cargo.toml"),
        &package("probe_bin", &deps),
    );
    write(
        &ws.join("probe_bin/src/main.rs"),
        &format!(
            "fn main() {{
{calls}}}
"
        ),
    );
    let list: String = names
        .iter()
        .chain(["probe_bin"].iter())
        .map(|m| format!("\"{m}\", "))
        .collect();
    write(
        &ws.join("Cargo.toml"),
        &format!(
            "[workspace]
resolver = \"3\"
members = [{list}]
"
        ),
    );
    write(&ws.join("env_a/a.txt"), "from-a");
    write(&ws.join("env_b/a.txt"), "from-b");
    if !ws.join("Cargo.lock").exists() {
        fs::copy(root().join("Cargo.lock"), ws.join("Cargo.lock")).unwrap();
    }
    let bin = ws.join("target/debug").join(exe("probe_bin"));
    let args = ["build", "-v", "--offline", "-p", "probe_bin"];
    let dir_a = ws.join("env_a").display().to_string();
    let dir_b = ws.join("env_b").display().to_string();
    let config = ws.join(".cargo/config.toml");

    let steps: [(&str, Option<&str>, Option<&str>, &str); 4] = [
        ("process-env=a", Some(&dir_a), None, "from-a"),
        ("process-env=b", Some(&dir_b), None, "from-b"),
        ("config-env=b", None, Some("env_b"), "from-b"),
        ("config-env=a", None, Some("env_a"), "from-a"),
    ];
    for (i, (step, process, cfg, want)) in steps.into_iter().enumerate() {
        match cfg {
            Some(dir) => write(
                &config,
                &format!(
                    "[env]
PROBE_ASSET_DIR = {{ value = \"{dir}\", relative = true }}
"
                ),
            ),
            None => {
                let _ = fs::remove_file(&config);
            }
        }
        let envs: Vec<(&str, &str)> = process
            .map(|p| ("PROBE_ASSET_DIR", p))
            .into_iter()
            .collect();
        let run = cargo_with("stable", &ws, None, &args, &envs);
        if !run.ok {
            check(
                &format!("env-redirect.{step}.build"),
                false,
                tail(&run.stderr, 20),
            );
            return;
        }
        let log = parse_build(&run.stderr);
        let snap = snapshot(&bin);
        let views: Vec<String> = names
            .iter()
            .map(|n| {
                let seen = snap.get(*n).map_or("?", |(c, _)| c.as_str());
                let rebuilt = if log.compiled.iter().any(|c| c == n) {
                    "recompiled"
                } else {
                    "fresh"
                };
                format!("{n}={seen} ({rebuilt})")
            })
            .collect();
        let detail = format!("want {want}: {}", views.join(", "));
        if i == 0 {
            result(&format!("env-redirect.{step}"), detail);
            continue;
        }
        // Expected: an env var read by a proc macro is invisible to cargo, so
        // the untracked crates are never rebuilt and keep what step 1
        // embedded ("from-a"); only the crate whose build script declares
        // rerun-if-env-changed follows the change.
        let shows = |n: &str, v: &str| snap.get(n).is_some_and(|(c, _)| c == v);
        let untouched = |n: &str| shows(n, "from-a") && !log.compiled.iter().any(|c| c == n);
        let ok = shows("m_incdir_env_tracked", want)
            && untouched("m_incdir_env")
            && untouched("m_embed_env");
        check(&format!("env-redirect.{step}"), ok, detail);
    }
}

// ---------------------------------------------------------------- loop ----

fn dev_loop() {
    let target = scratch("loop");
    let args = ["build", "-v", "-p", "app"];
    let warm = cargo("stable", &root(), Some(&target), &args);
    if !warm.ok {
        check("loop.build", false, tail(&warm.stderr, 20));
        return;
    }
    let noop = cargo("stable", &root(), Some(&target), &args);
    result(
        "loop.no-op",
        format!(
            "{:.2}s, recompiled {:?}",
            noop.secs,
            parse_build(&noop.stderr).compiled
        ),
    );
    let files = [
        ("blog-static", "feature-blog/static/blog.css"),
        ("blog-template", "feature-blog/templates/post.html"),
        ("theme-template", "feature-theme/templates/blog/post.html"),
        ("app-compiled-override", "app/templates/blog/post.html"),
        ("app-disk-override", "app/overrides/blog/_byline.html"),
    ];
    for (label, file) in files {
        touch(&root().join(file));
        let run = cargo("stable", &root(), Some(&target), &args);
        let log = parse_build(&run.stderr);
        let dirty: Vec<String> = log
            .dirty
            .iter()
            .map(|(k, v)| format!("{k}: {}", v.split(" (").next().unwrap_or(v)))
            .collect();
        let detail = format!(
            "{:.2}s recompiled={:?} build-scripts-run={:?} dirty={dirty:?}",
            run.secs, log.compiled, log.scripts_run
        );
        if label == "app-disk-override" {
            check(
                &format!("loop.touch.{label}"),
                log.compiled.is_empty(),
                detail,
            );
        } else {
            result(&format!("loop.touch.{label}"), detail);
        }
    }
}

// --------------------------------------------------------------- links ----

fn links() {
    let base = scratch("links");
    let build_rs =
        |key: &str| format!("fn main() {{\n    println!(\"cargo::metadata=dir={key}\");\n}}\n");
    let report_build_rs = "fn main() {\n    let mut v: Vec<String> = std::env::vars().map(|(k, _)| k).filter(|k| k.starts_with(\"DEP_\")).collect();\n    v.sort();\n    println!(\"cargo::warning=DEP vars seen: [{}]\", v.join(\",\"));\n}\n";

    // L1: two packages claiming the same links name, e.g. two semver-
    // incompatible versions of one feature crate in one graph.
    let ws = base.join("same-links-twice");
    let _ = fs::remove_dir_all(&ws);
    for name in ["blog_v1", "blog_v2"] {
        write(
            &ws.join(name).join("Cargo.toml"),
            &format!("[package]\nname = \"{name}\"\n{WS_PACKAGE}links = \"blog\"\n"),
        );
        write(&ws.join(name).join("build.rs"), &build_rs(name));
        write(&ws.join(name).join("src/lib.rs"), "");
    }
    write(
        &ws.join("consumer/Cargo.toml"),
        &package(
            "consumer",
            "blog_v1 = { path = \"../blog_v1\" }\nblog_v2 = { path = \"../blog_v2\" }\n",
        ),
    );
    write(&ws.join("consumer/src/lib.rs"), "");
    write(
        &ws.join("Cargo.toml"),
        "[workspace]\nresolver = \"3\"\nmembers = [\"consumer\"]\n",
    );
    let run = cargo("stable", &ws, None, &["build", "--offline"]);
    // Path dependencies fail in the resolver with "more than one crate with
    // links=..."; registry candidates report "links to the native library".
    let line = run
        .stderr
        .lines()
        .find(|l| {
            l.contains("more than one crate with links=")
                || l.contains("links to the native library")
        })
        .unwrap_or("");
    check(
        "links.unique-per-graph",
        !run.ok && !line.is_empty(),
        format!(
            "two packages with links = \"blog\" cannot coexist: {}",
            line.trim()
        ),
    );

    // L2: metadata from a package without `links`.
    let ws = base.join("metadata-without-links");
    let _ = fs::remove_dir_all(&ws);
    write(
        &ws.join("nolinks/Cargo.toml"),
        &format!("[package]\nname = \"nolinks\"\n{WS_PACKAGE}"),
    );
    write(&ws.join("nolinks/build.rs"), &build_rs("nolinks"));
    write(&ws.join("nolinks/src/lib.rs"), "");
    write(
        &ws.join("reader/Cargo.toml"),
        &package("reader", "nolinks = { path = \"../nolinks\" }\n"),
    );
    write(&ws.join("reader/build.rs"), report_build_rs);
    write(&ws.join("reader/src/lib.rs"), "");
    write(
        &ws.join("Cargo.toml"),
        "[workspace]\nresolver = \"3\"\nmembers = [\"reader\"]\n",
    );
    let run = cargo("stable", &ws, None, &["build", "--offline"]);
    let seen = run
        .stderr
        .lines()
        .find(|l| l.contains("DEP vars seen"))
        .unwrap_or("")
        .trim()
        .to_owned();
    let notes: Vec<&str> = run
        .stderr
        .lines()
        .filter(|l| l.trim_start().starts_with("warning") && l.contains("metadata"))
        .collect();
    check(
        "links.required-for-metadata",
        run.ok && seen.ends_with("[]"),
        format!(
            "without `links` the dependent sees no DEP_*: {seen}; cargo messages mentioning metadata: {notes:?}"
        ),
    );

    // L3: `links` without a build script.
    let ws = base.join("links-without-build-script");
    let _ = fs::remove_dir_all(&ws);
    write(
        &ws.join("Cargo.toml"),
        &format!("[workspace]\n\n[package]\nname = \"nobuild\"\n{WS_PACKAGE}links = \"nobuild\"\n"),
    );
    write(&ws.join("src/lib.rs"), "");
    let run = cargo("stable", &ws, None, &["build", "--offline"]);
    let line = run
        .stderr
        .lines()
        .find(|l| l.contains("build script") || l.contains("custom build"))
        .unwrap_or("");
    check(
        "links.requires-build-script",
        !run.ok && !line.is_empty(),
        line.trim(),
    );

    // L4: dev-loop cost of `links`. Two asset crates with identical build
    // scripts (rerun-if-changed=assets), one with `links`; each has a
    // consumer whose build script only watches itself. Touch both asset dirs.
    let ws = base.join("links-rerun-cascade");
    let _ = fs::remove_dir_all(&ws);
    let asset_build = "fn main() {
    println!(\"cargo::metadata=dir=assets\");
    println!(\"cargo::rerun-if-changed=assets\");
}
";
    let consumer_build = "fn main() {
    println!(\"cargo::rerun-if-changed=build.rs\");
}
";
    for (name, links) in [
        (
            "assets_links",
            "links = \"assets_links\"
",
        ),
        ("assets_plain", ""),
    ] {
        write(
            &ws.join(name).join("Cargo.toml"),
            &format!(
                "[package]
name = \"{name}\"
{WS_PACKAGE}{links}"
            ),
        );
        write(&ws.join(name).join("build.rs"), asset_build);
        write(
            &ws.join(name).join("src/lib.rs"),
            "pub const X: u8 = 1;
",
        );
        write(&ws.join(name).join("assets/a.txt"), "a");
        let consumer = format!("uses_{name}");
        write(
            &ws.join(&consumer).join("Cargo.toml"),
            &package(
                &consumer,
                &format!(
                    "{name} = {{ path = \"../{name}\" }}
"
                ),
            ),
        );
        write(&ws.join(&consumer).join("build.rs"), consumer_build);
        write(
            &ws.join(&consumer).join("src/lib.rs"),
            &format!(
                "pub const Y: u8 = {name}::X;
"
            ),
        );
    }
    write(
        &ws.join("Cargo.toml"),
        "[workspace]
resolver = \"3\"
members = [\"uses_assets_links\", \"uses_assets_plain\"]
",
    );
    let first = cargo("stable", &ws, None, &["build", "-v", "--offline"]);
    if first.ok {
        touch(&ws.join("assets_links/assets/a.txt"));
        touch(&ws.join("assets_plain/assets/a.txt"));
        let run = cargo("stable", &ws, None, &["build", "-v", "--offline"]);
        let log = parse_build(&run.stderr);
        let reran = |n: &str| log.scripts_run.iter().any(|s| s == n);
        check(
            "links.rerun-cascade",
            reran("uses_assets_links")
                && !reran("uses_assets_plain")
                && log.compiled.contains(&"uses_assets_plain".to_owned()),
            format!(
                "after touching both asset dirs: build scripts run {:?}, recompiled {:?}; only the dependent of the links crate re-runs its build script",
                log.scripts_run, log.compiled
            ),
        );
    } else {
        check("links.rerun-cascade.build", false, tail(&first.stderr, 20));
    }
}

fn main() {
    let arg = std::env::args().nth(1).unwrap_or_else(|| "all".to_owned());
    let all = arg == "all";
    if all || arg == "fail" {
        fail();
    }
    if all || arg == "size" {
        size();
    }
    if all || arg == "modes" {
        modes();
    }
    if all || arg == "rebuild" {
        rebuild("stable", false);
    }
    if all || arg == "rebuild" || arg == "env-redirect" {
        env_redirect();
    }
    if all || arg == "rebuild-nightly" {
        include_dir_nightly_feature();
        rebuild("nightly", true);
    }
    if all || arg == "loop" {
        dev_loop();
    }
    if all || arg == "links" {
        links();
    }
    let failures = FAILURES.load(Ordering::Relaxed);
    println!("SUMMARY: {failures} failure(s)");
    if failures > 0 {
        std::process::exit(1);
    }
}

//! # Manifest registration research build (Windows MSVC)
//!
//! Can "installed means registered" (Symfony: `composer require` plus Flex registers the
//! bundle) work on stable Rust without a code edit per feature, and what can a whole-program
//! build step see? research/registration showed that rustc links only the crates a target
//! names, so every feature needs a `use feature_x as _;` line or an explicit `.add(..)`. This
//! workspace lets the app's build script write that line itself, three ways, and settles
//! each question by compiling and running real code. This crate is the runner: each
//! subcommand builds the relevant crates, runs them and prints one `PASS`/`FAIL`/`RESULT`
//! line per observation (exit code 1 on any `FAIL`).
//!
//! ## Commands
//!
//! Run from this directory. Nested builds use the cargo running the runner (`CARGO`), so the
//! `+stable` carries over; the two unit-graph checks call `cargo +nightly` (`--unit-graph` is
//! unstable). `metadata` needs network access: it fills an isolated CARGO_HOME under target/.
//!
//! | check | command |
//! |---|---|
//! | route (a): dependency shapes with both generators, must-not-compile probes, the `unused_dependencies` lint, a `cfg` key Cargo and rustc disagree on | `cargo +stable run -p runner -- route-a` |
//! | both routes under `cargo add` / `cargo remove` | `cargo +stable run -p runner -- rerun` |
//! | Cargo.toml parsing against a nested `cargo metadata`: cost, locks, offline | `cargo +stable run -p runner -- metadata` |
//! | route (b): what reaches the app's build script, validation, typed wiring, ordering, the one-package-per-`links` rule | `cargo +stable run -p runner -- route-b` |
//! | proc macros as descriptor sources | `cargo +stable run -p runner -- proc-macro` |
//! | hybrid: route (b)'s descriptors as `[package.metadata.di]`, read by a nested `cargo metadata` | `cargo +stable run -p runner -- hybrid` |
//! | all of the above (106 s from a clean target dir on 24 cores; each check alone from clean: 11 to 45 s) | `cargo +stable run -p runner -- all` |
//!
//! Single cells by hand: `cargo +stable run -p app-toml --features extras`,
//! `cargo +stable run -p app-metadata --features all`, `cargo +stable build -p naive-dev`
//! (fails), `cargo +stable test -p app-toml --test registered -- --nocapture`,
//! `cargo +stable run -p app-b --features metrics`, `cargo +stable build -p app-b-dup`
//! (fails), `cargo +stable run -p app-hybrid`,
//! `cargo +stable build --release --manifest-path fixtures/cfgdiv/Cargo.toml -p cfgdiv-toml`
//! (fails), `cargo +nightly build -p app-b --unit-graph -Z unstable-options`.
//!
//! ## Layout
//!
//! * `registry`: the extension point, a linkme distributed slice of package names. Every
//!   feature crate holds one entry, so `LINKED app=.. features=[..]` lists exactly the feature
//!   rlibs the linker kept.
//! * Route (a): `scan-toml` (parses the manifest with the toml crate) and `scan-metadata`
//!   (runs `$CARGO metadata --locked --filter-platform $TARGET --offline` with this build's
//!   features) each write `$OUT_DIR/features.rs` (`extern crate <name> as _;` per active
//!   normal dependency) and `dev_features.rs`. `app-toml` / `app-metadata` list one feature
//!   per dependency shape under `features/` and contain only `include!` lines; `app-unlisted`
//!   is the no-generator control. `probes-a/` holds generator mistakes paired with the
//!   control `naive-control` (same manifest): `naive-dev`, `naive-build`, `lint-probe`,
//!   `lint-build-probe`; and `toml-md5` with its control `toml-md5-renamed`.
//! * Route (b): `route-b/b-*` features publish `cargo::metadata=di_descriptor=..` from a
//!   build script under `links`; `b-wiring` (the app's build-dependency) reads the
//!   `DEP_<LINKS>_DI_DESCRIPTOR` variables, validates and writes `wire()`; `b-contracts`
//!   holds the traits. `app-b` is the full app; `app-b-pair` is the control that
//!   `app-b-missing`, `app-b-dup`, `app-b-lying` and `app-b-renamed` each change by one
//!   dependency line; `app-b-cycle` closes a requirement cycle.
//! * Hybrid: `hybrid/hybrid-wiring` builds the same descriptors from `[package.metadata.di]`
//!   tables (added to the route (b) feature manifests) found through `scan-metadata`'s nested
//!   call, and hands them to b-wiring; `hybrid/app-hybrid` uses it.
//! * `fixtures/`: separate workspaces built by the runner (in target/fixtures/, or copied to
//!   target/ when the runner edits them): `cfgdiv` (keeps Cargo's `debug_assertions` warning
//!   out of the main workspace), `rerun`, `rerun-b`, `offline`, `proc-macro`, and the pair
//!   `links-versions` / `nolinks-versions`.
//!
//! ## Findings
//!
//! Stable 1.100.0 (cargo 1.100.0), MSVC; unit graphs from nightly 1.102.0. 88 checks, all PASS,
//! also from a clean target dir; `cargo +nightly run -p runner -- all` passes the same 88.
//!
//! ### Route (a): the app's build.rs turns its manifest into `extern crate` lines
//!
//! * It works: with `include!(concat!(env!("OUT_DIR"), "/features.rs"));` in main.rs and a
//!   three-line build.rs, `cargo add` / `cargo remove` alone links / unlinks a feature, and
//!   main.rs never changes. Both generators link exactly the active normal dependencies in
//!   all feature combinations: plain, renamed (`alias = { package = .. }`: the crate name is
//!   the key), `[lib] name` differing from the package, workspace-inherited (also with a
//!   `[lib] name`), `cfg(windows)` and target-triple tables, optional dependencies enabled
//!   through `dep:` or the implicit feature or another feature; `cfg(unix)`, dev- and
//!   build-dependencies stay out.
//! * Cargo.toml parsing must re-implement Cargo: resolve `workspace = true` against the root
//!   manifest, read each path dependency's manifest for its `[lib] name`, map enabled features
//!   to optional dependencies through `[features]` (`CARGO_CFG_FEATURE`; `CARGO_FEATURE_*` is
//!   not enough: with `--features extras` only `CARGO_FEATURE_EXTRAS` exists, nothing for the
//!   `dep:feat-optional` it enables), and evaluate target keys. It cannot read registry or git
//!   manifests, so it guesses `md_5` for md-5 (library `md5`): E0463, compile-time but
//!   confusing. `cargo metadata` gets all of this from Cargo's resolver, including `md5`, and
//!   also exposes every package's `[package.metadata.di]`, so a generator can tell feature
//!   crates from ordinary ones.
//! * Dev- and build-dependencies must be excluded: emitting either is E0463 (Cargo passes
//!   dev-dependencies to test targets only, build-dependencies to build.rs only). A separate
//!   `dev_features.rs` included by tests links dev-dependency features in tests.
//! * Copying a `cfg(..)` key onto the item lets rustc evaluate it, which matches Cargo for
//!   target cfgs but not for `debug_assertions`: Cargo selects dependencies with
//!   `rustc --print=cfg` values, where it is always set (and warns that such a key "will not
//!   work as expected"). In release, `#[cfg(not(debug_assertions))] extern crate feat_nodbg`
//!   is E0463 because Cargo never passed it, and Cargo still passes the debug-only one.
//!   `--filter-platform` follows Cargo; evaluating keys from `CARGO_CFG_*` in the build script
//!   would not (`CARGO_CFG_DEBUG_ASSERTIONS` follows the profile).
//! * Rerun: the generator must emit `rerun-if-changed` for the manifests it reads. A build
//!   script that watches only build.rs keeps a stale list: after `cargo add` the feature is
//!   silently not linked (only the lint warns); after `cargo remove` the build fails with
//!   E0463 (cargo passes `-L dependency=..`, which rustc uses for transitive lookups only, so a
//!   leftover rlib is never picked up; cargo 1.98.1 with the old shared `deps/` dir fails the
//!   same way).
//! * Cargo's `unused_dependencies` lint is stable in 1.100 and warns by default: every plugin
//!   crate that is listed but not named is flagged (app-unlisted: 6 warnings). The generated
//!   lines count as uses, so an app passes with `unused_dependencies = "deny"`; the lint also
//!   covers build-dependencies against build.rs. It runs after rustc, so a denied build exits
//!   101 but leaves the executable behind. It is the safety net for a stale list.
//!
//! ### Cargo.toml parsing against a nested `cargo metadata`
//!
//! * Cost per manifest change (medians of 5, over several runs): scan-toml 1.5 to 2.6 ms
//!   inside the build script, rebuild 330 to 390 ms; scan-metadata 77 to 88 ms (the nested
//!   `cargo metadata` 71 to 82 ms, in this 55-member workspace), rebuild 535 to 610 ms. Cold
//!   compile of the build-dependency: scan-toml 7 packages, 3.0 to 3.3 s; scan-metadata
//!   (cargo_metadata, serde derive, serde_json) 18 packages and 8 build scripts, 5.4 to 8.0 s.
//! * Locks: the nested `cargo metadata` never waited. It does not take the build-directory
//!   lock, and the outer cargo does not hold the package-cache lock while build scripts run
//!   (the nested call even downloaded a crate mid-build). `--locked` keeps it from rewriting
//!   Cargo.lock; the outer cargo has already brought the lock file up to date by then.
//! * Offline: `cargo metadata` downloads everything it resolves, dev-dependencies included
//!   (and, without `--filter-platform`, other platforms' dependencies), which `cargo build`
//!   never fetches. With `--offline` the nested call then fails the build ("failed to download
//!   `hex-literal v1.1.0`"); without it, it reaches the network even under
//!   `cargo build --offline`, because nothing tells a build script that the outer build is
//!   offline (untested, but the same must hold for other command-line-only settings such as
//!   `--config`). `--no-deps` works offline (20 ms) but has no resolve.
//!
//! ### Route (b): descriptors through `links` + `cargo::metadata`
//!
//! * It works for direct dependencies with `links`: the app's build script validates the
//!   descriptor graph (missing provider, two providers, cycle: `cargo::error` stops the build
//!   with a precise message) and generates `wire()` that rustc type-checks (a descriptor
//!   claiming `Log` for a type without the impl is E0277). An optional dependency or a bridge
//!   joins exactly when enabled / complete; a skipped bridge is never named, so never linked.
//!   Adding or removing a `links` feature re-runs the app's build script even though it
//!   watches only build.rs (its set of `links` dependencies is part of its fingerprint).
//! * Limits, all measured: only direct dependents receive metadata (b-cache is seen only as
//!   re-published by b-pack-republish, one hop per pack; b-queue behind the `links`-less
//!   b-pack-plain is never seen, although b-pack-plain's own build script got it); dev- and
//!   build-dependencies' metadata never arrives; one package per `links` value, so two
//!   semver-incompatible versions of a feature cannot coexist (they can without `links`);
//!   every feature needs a build script; the generated code must name crates, and the
//!   `DEP_*` variable does not say what the app calls the dependency, so a rename breaks it
//!   (E0433) and the descriptor has to carry the `[lib] name`.
//! * Ordering: the app's build script starts only after the build scripts of all its direct
//!   `links` dependencies finished (measured timestamps; nightly `--unit-graph` shows
//!   exactly those run-custom-build units plus its own compiled script as dependencies). It
//!   does not wait for a direct dependency without `links` (it started 1.8 to 1.9 s before a
//!   2 s one finished), and never for any crate's compilation.
//! * Cargo's lint flags exactly the dependencies route (b) did not wire (the skipped bridge,
//!   the pack whose features never arrived).
//!
//! ### Proc macros cannot feed a later build script
//!
//! A proc macro runs while its crate compiles, and the unit graph orders the app's build
//! script after `links` build scripts only, never after a crate's compilation. On a clean
//! build the app's build script ran 3 s before the macro wrote its descriptor file and wired
//! nothing; the next build re-ran it (its watched directory had been missing) and wired the
//! feature. Deleting the files loses them for good while the feature crate stays fresh,
//! every change needs two builds to converge, and a removed feature leaves a stale file that
//! breaks the build (E0433). A `cargo::metadata=` line printed by the macro is echoed as plain
//! text; only the feature's build script reaches `DEP_*`.
//!
//! ### Hybrid: route (b)'s descriptors read through `cargo metadata`
//!
//! Static `[package.metadata.di]` tables (type, constructor, provides, requires, bridge) in
//! each feature's manifest, collected by the app's build script from the nested
//! `cargo metadata` and validated and generated by the same b-wiring code, wire everything
//! route (b) misses: the renamed dependency (`logging::ConsoleLog`), the `[lib] name`
//! (`metrics_core`) without hard-coding it, and features inside packs reached through
//! `pub use` re-exports, including the `links`-less pack. Features need neither a build script
//! nor `links`, and the app passes the denied lint. It inherits route (a)'s nested-cargo
//! costs and offline behaviour, and descriptors are static data (rustc still checks them
//! against the code).
//!
//! ### Which route handles which dependency shape
//!
//! | shape | (a) toml | (a) metadata | (b) links | hybrid |
//! |---|---|---|---|---|
//! | plain, workspace-inherited, optional, target-specific | yes | yes | yes | yes |
//! | renamed | yes | yes | no (E0433) | yes |
//! | `[lib] name` of a path dependency | yes | yes | descriptor must carry it | yes |
//! | `[lib] name` of a registry/git dependency | no (guess, E0463) | yes | descriptor must carry it | yes |
//! | dev / build dependency excluded | must filter | must filter | automatic | must filter |
//! | `cfg(debug_assertions)` key | no (E0463 in release) | follows Cargo | follows Cargo | follows Cargo |
//! | feature inside a pack | pack runs its own generator (1) | same (1) | pack must re-publish | via `pub use` |
//! | two major versions of one feature in the graph | allowed | allowed | resolve error (`links`) | allowed |
//! | offline, nothing extra downloaded | yes | no | yes | no |
//! | validates provides/requires | no | no | yes | yes |
//!
//! (1) Not built here: research/registration's relay-use shows that a crate naming its
//! dependency gets it linked wherever the crate itself is linked.
//! The hybrid was built for the renamed, `[lib] name` and pack rows; its other rows follow
//! from using the same nested call as (a) metadata.
//!
//! App-side cost: route (a) is one build-dependency, a three-line build.rs and one `include!`
//! per target kind (bin, tests), plus the costs above (scan-toml: 3 s cold, 2 ms per manifest
//! change; scan-metadata: 5 to 8 s cold, about 80 ms per change and the offline caveats).
//! Route (b) needs only a dependency-free build-dependency on the app side, but a build
//! script plus `links` in every feature, all on the critical path before the app's build
//! script. The hybrid costs what scan-metadata costs; its features carry a static table.
#![forbid(unsafe_code)]

mod hybrid;
mod metadata;
mod proc_macro;
mod rerun;
mod route_a;
mod route_b;

use std::env;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Instant, SystemTime};

use serde_json::Value;

fn main() -> ExitCode {
    let check = env::args().nth(1).unwrap_or_else(|| "all".to_owned());
    let mut r = Runner::default();
    let started = Instant::now();
    r.header();
    match check.as_str() {
        "route-a" => route_a::run(&mut r),
        "rerun" => rerun::run(&mut r),
        "metadata" => metadata::run(&mut r),
        "route-b" => route_b::run(&mut r),
        "proc-macro" => proc_macro::run(&mut r),
        "hybrid" => hybrid::run(&mut r),
        "all" => {
            route_a::run(&mut r);
            rerun::run(&mut r);
            metadata::run(&mut r);
            route_b::run(&mut r);
            proc_macro::run(&mut r);
            hybrid::run(&mut r);
        }
        other => {
            eprintln!("unknown check `{other}`: expected route-a, rerun, metadata, route-b, proc-macro, hybrid or all");
            return ExitCode::from(2);
        }
    }
    println!("SUMMARY check={check} pass={} fail={} seconds={}", r.passes, r.failures, started.elapsed().as_secs());
    if r.failures == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// Counts and prints the observations.
#[derive(Default)]
pub struct Runner {
    passes: u32,
    failures: u32,
}

impl Runner {
    pub fn check(&mut self, ok: bool, what: impl AsRef<str>) {
        if ok {
            self.passes += 1;
            println!("PASS {}", what.as_ref());
        } else {
            self.failures += 1;
            println!("FAIL {}", what.as_ref());
        }
    }

    pub fn result(&self, what: impl AsRef<str>) {
        println!("RESULT {}", what.as_ref());
    }

    /// A build or run that the following checks depend on. Prints nothing when it worked;
    /// otherwise a FAIL line with the error lines, so the dependent checks can be skipped.
    pub fn require(&mut self, what: &str, out: &Out) -> bool {
        if !out.ok {
            self.check(false, format!("{what} (exit {:?}): {}", out.code, excerpt(&out.stderr)));
        }
        out.ok
    }

    fn header(&self) {
        let stable = exec(cargo().arg("-V"));
        let nightly = exec(cargo_nightly().arg("-V"));
        println!("TOOLCHAIN runner+builds {}", stable.stdout.trim());
        println!("TOOLCHAIN unit-graph    {}", nightly.stdout.trim());
    }
}

// ---------------------------------------------------------------- processes

/// The build directory (the workspace root).
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("runner lives inside the workspace").to_path_buf()
}

/// The cargo that runs this process (`CARGO`, set by `cargo run`), so the `+stable` /
/// `+nightly` of the documented command carries over to every nested build.
pub fn cargo() -> Command {
    let mut cmd = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cmd.current_dir(root());
    cmd
}

/// `cargo +nightly` through rustup, for `--unit-graph` (nightly only).
pub fn cargo_nightly() -> Command {
    let mut cmd = Command::new("cargo");
    cmd.arg("+nightly").current_dir(root());
    cmd
}

pub struct Out {
    pub ok: bool,
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub millis: u128,
}

pub fn exec(cmd: &mut Command) -> Out {
    let shown: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
    progress(&format!(
        "{} {}",
        Path::new(cmd.get_program()).file_stem().unwrap_or_default().to_string_lossy(),
        shown.join(" ")
    ));
    let start = Instant::now();
    let output = cmd.output().unwrap_or_else(|e| panic!("cannot spawn {cmd:?}: {e}"));
    Out {
        ok: output.status.success(),
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        millis: start.elapsed().as_millis(),
    }
}

/// Runs a built executable.
pub fn run_exe(path: &Path) -> Out {
    exec(&mut Command::new(path))
}

/// `<target dir>/<profile dir>/<name>.exe`
pub fn exe(target_dir: &Path, profile_dir: &str, name: &str) -> PathBuf {
    target_dir.join(profile_dir).join(format!("{name}{}", env::consts::EXE_SUFFIX))
}

/// The main workspace's dev executables.
pub fn dev_exe(name: &str) -> PathBuf {
    exe(&root().join("target"), "debug", name)
}

pub fn progress(msg: &str) {
    eprintln!("[runner] {msg}");
}

// ---------------------------------------------------------------- output parsing

/// The value of `key=` in a line of `key=value` pairs: up to the next space, or the inside
/// of `"..."` or `[...]`.
pub fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("{key}=");
    let mut from = 0;
    while let Some(pos) = line[from..].find(&pat) {
        let at = from + pos;
        if at == 0 || line.as_bytes()[at - 1] == b' ' {
            let rest = &line[at + pat.len()..];
            return Some(match rest.as_bytes().first() {
                Some(b'"') => rest[1..].split('"').next().unwrap_or(""),
                Some(b'[') => rest[1..].split(']').next().unwrap_or(""),
                _ => rest.split(' ').next().unwrap_or(""),
            });
        }
        from = at + pat.len();
    }
    None
}

pub fn list(inner: &str) -> Vec<String> {
    inner.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

/// Lines starting with `tag `.
pub fn tagged<'a>(text: &'a str, tag: &'a str) -> impl Iterator<Item = &'a str> {
    text.lines().filter(move |l| l.strip_prefix(tag).is_some_and(|rest| rest.starts_with(' ')))
}

/// The first `tag` line that contains `needle`.
pub fn line_with<'a>(text: &'a str, tag: &'a str, needle: &str) -> Option<&'a str> {
    tagged(text, tag).find(|l| l.contains(needle))
}

/// The feature packages a binary reported in its `LINKED app=<app>` line.
pub fn linked(stdout: &str, app: &str) -> Option<Vec<String>> {
    let line = line_with(stdout, "LINKED", &format!("app={app} "))?;
    Some(list(field(line, "features")?))
}

pub fn strings(items: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = items.iter().map(|s| (*s).to_owned()).collect();
    v.sort();
    v
}

/// The `error...` lines of cargo/rustc output, joined (for FAIL lines and RESULT lines).
pub fn excerpt(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| {
            l.starts_with("error") || l.starts_with("Caused by") || l.contains("attempting to make an HTTP request")
        })
        .take(6)
        .collect();
    if lines.is_empty() { stderr.lines().rev().take(3).collect::<Vec<_>>().join(" / ") } else { lines.join(" / ") }
}

/// Packages named in `warning: unused dependency `x`` lines (cargo's unused_dependencies lint).
pub fn unused_dependency_warnings(stderr: &str) -> Vec<String> {
    let mut names: Vec<String> = stderr
        .lines()
        .filter_map(|l| l.strip_prefix("warning: unused dependency `"))
        .filter_map(|rest| rest.split('`').next())
        .map(str::to_owned)
        .collect();
    names.sort();
    names
}

/// cargo's `--message-format=json` stdout: the JSON messages, and every other line (output
/// that something printed to rustc's stdout).
pub fn json_messages(stdout: &str) -> (Vec<Value>, Vec<String>) {
    let mut messages = Vec::new();
    let mut plain = Vec::new();
    for line in stdout.lines() {
        match serde_json::from_str::<Value>(line) {
            Ok(v) if v.is_object() => messages.push(v),
            _ => plain.push(line.to_owned()),
        }
    }
    (messages, plain)
}

/// Package name from a package ID spec such as `path+file:///C:/x/b-log#0.1.0` or
/// `registry+https://...#serde@1.0.0`.
pub fn pkg_name(id: &str) -> String {
    let (path, fragment) = id.rsplit_once('#').unwrap_or((id, ""));
    match fragment.split_once('@') {
        Some((name, _)) => name.to_owned(),
        None => path.rsplit('/').next().unwrap_or(path).to_owned(),
    }
}

pub fn median(values: &mut [u128]) -> u128 {
    values.sort_unstable();
    values.get(values.len() / 2).copied().unwrap_or(0)
}

// ---------------------------------------------------------------- files

pub fn touch(path: &Path) {
    let file = fs::File::options().write(true).open(path).unwrap_or_else(|e| panic!("open {}: {e}", path.display()));
    file.set_modified(SystemTime::now()).unwrap_or_else(|e| panic!("set mtime of {}: {e}", path.display()));
}

pub fn remove_dir(path: &Path) {
    match fs::remove_dir_all(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => panic!("remove {}: {e}", path.display()),
    }
}

/// Copies a fixture template, leaving out build output.
pub fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap_or_else(|e| panic!("create {}: {e}", to.display()));
    for entry in fs::read_dir(from).unwrap_or_else(|e| panic!("read {}: {e}", from.display())) {
        let entry = entry.expect("directory entry");
        let path = entry.path();
        let dest = to.join(entry.file_name());
        if path.is_dir() {
            if entry.file_name() != "target" {
                copy_dir(&path, &dest);
            }
        } else {
            fs::copy(&path, &dest).unwrap_or_else(|e| panic!("copy {}: {e}", path.display()));
        }
    }
}

pub fn file_hash(path: &Path) -> u64 {
    let mut h = DefaultHasher::new();
    fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display())).hash(&mut h);
    h.finish()
}

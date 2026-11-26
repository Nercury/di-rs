//! Build-script helper for route (a), Cargo.toml flavour. Called from an app's `build.rs`,
//! it reads the package's own manifest (plus the workspace root manifest for
//! `workspace = true` entries) and writes `extern crate <name> as _;` for every normal
//! dependency Cargo activates in this build, into `$OUT_DIR/features.rs`. The app includes
//! that file once, so a dependency added with `cargo add` is linked without a code edit.
//!
//! How each fact is derived (the runner checks each case against the real build):
//!
//! * Crate name rustc expects: the dependency key when `package = ".."` renames it;
//!   otherwise the dependency's `[lib] name`, read from the dependency's own manifest, which
//!   is only reachable for path dependencies. For registry and git dependencies the key with
//!   `-` replaced by `_` is a guess, wrong for packages such as `md-5` (library `md5`).
//! * Whether an optional dependency is active: `CARGO_CFG_FEATURE` (the enabled features,
//!   original spelling) against the `[features]` table (`dep:x`, `x/feat`, implicit `x`).
//!   `CARGO_FEATURE_<NAME>` is not enough on its own: names are upper-cased with `-` turned
//!   into `_`, and a dependency enabled through `dep:x` has no feature (and no variable) of
//!   its own. The variables seen are recorded in `FEATURE_ENV` so the runner can show this.
//! * Target tables: a `cfg(..)` key is copied verbatim onto the `extern crate` item so rustc
//!   evaluates it; a target-triple key is compared with `TARGET`.
//! * Dev-dependencies go to `$OUT_DIR/dev_features.rs` (for tests); build-dependencies are
//!   dropped. `Options` can deliberately put either into the main file.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use toml::{Table, Value};

/// Switches that let fixtures reproduce the mistakes a generator can make.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Put dev-dependencies into the main file too (wrong: lib and bin targets do not get them).
    pub dev_in_main: bool,
    /// Put build-dependencies into the main file too (wrong: only the build script gets them).
    pub build_in_main: bool,
    /// Emit `cargo::rerun-if-changed` for the manifests read. Without it, a build script
    /// that emits any other rerun-if line is not re-run when `Cargo.toml` changes.
    pub rerun_on_manifest: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { dev_in_main: false, build_in_main: false, rerun_on_manifest: true }
    }
}

/// One `extern crate` item to emit.
#[derive(Debug, Clone)]
struct Line {
    name: String,
    table: String,
    cfg: Option<String>,
    how: &'static str,
    marked: &'static str,
}

pub fn generate(opts: Options) {
    let start = Instant::now();
    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("run from a build script"));
    let manifest_path = manifest_dir.join("Cargo.toml");
    let manifest = read_toml(&manifest_path);
    let workspace = find_workspace_root(&manifest_dir, &manifest);
    let mut reruns = vec![manifest_path.clone()];
    if let Some((root, _)) = &workspace {
        reruns.push(root.join("Cargo.toml"));
    }

    let target = env::var("TARGET").expect("TARGET is set for build scripts");
    let enabled: BTreeSet<String> = env::var("CARGO_CFG_FEATURE")
        .unwrap_or_default()
        .split(',')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    let features = manifest.get("features").and_then(Value::as_table).cloned().unwrap_or_default();

    // (dependency kind, label for the report, cfg to copy onto the item, the table)
    let mut tables: Vec<(&str, String, Option<String>, &Table)> = Vec::new();
    let mut skipped: Vec<(String, String)> = Vec::new();
    for kind in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(table) = manifest.get(kind).and_then(Value::as_table) {
            tables.push((kind, kind.to_owned(), None, table));
        }
    }
    if let Some(targets) = manifest.get("target").and_then(Value::as_table) {
        for (key, spec) in targets {
            for kind in ["dependencies", "dev-dependencies", "build-dependencies"] {
                let Some(table) = spec.get(kind).and_then(Value::as_table) else { continue };
                let label = format!("target.{key}.{kind}");
                if let Some(expr) = key.strip_prefix("cfg(").and_then(|k| k.strip_suffix(')')) {
                    tables.push((kind, label, Some(expr.to_owned()), table));
                } else if *key == target {
                    tables.push((kind, label, None, table));
                } else {
                    for dep in table.keys() {
                        skipped.push((dep.clone(), format!("{label}: TARGET is {target}")));
                    }
                }
            }
        }
    }

    let mut main: Vec<Line> = Vec::new();
    let mut dev: Vec<Line> = Vec::new();
    for (kind, label, cfg, table) in tables {
        for (key, spec) in table {
            let entry = resolve_entry(key, spec, &manifest_dir, workspace.as_ref());
            if entry.optional && !optional_enabled(key, &features, &enabled) {
                skipped.push((key.clone(), format!("{label}: optional, not enabled")));
                continue;
            }
            let (name, how, marked) = crate_name(key, &entry, &mut reruns);
            let line = Line { name, table: label.clone(), cfg: cfg.clone(), how, marked };
            match kind {
                "dependencies" => main.push(line),
                "dev-dependencies" => {
                    if opts.dev_in_main {
                        main.push(line.clone());
                    }
                    dev.push(line);
                }
                _ => {
                    if opts.build_in_main {
                        main.push(line);
                    }
                }
            }
        }
    }

    if opts.rerun_on_manifest {
        for path in &reruns {
            println!("cargo::rerun-if-changed={}", path.display());
        }
    }
    let micros = start.elapsed().as_micros();
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is set for build scripts"));
    let header = format!("// Generated by scan-toml from {}.", manifest_path.display());
    let mut text = render(&header, &main, "SCANNED", Some((&skipped, micros)));
    let mut feature_env: Vec<String> =
        env::vars().map(|(k, _)| k).filter(|k| k.starts_with("CARGO_FEATURE_")).collect();
    feature_env.sort();
    let _ = writeln!(
        text,
        "/// `CARGO_FEATURE_*` variables the build script received.
#[allow(dead_code)]
pub const FEATURE_ENV: &[&str] = &{feature_env:?};"
    );
    write_file(&out_dir.join("features.rs"), &text);
    write_file(&out_dir.join("dev_features.rs"), &render(&header, &dev, "SCANNED_DEV", None));
}

/// What a dependency entry says once `workspace = true` is resolved.
struct Entry {
    package: Option<String>,
    path: Option<PathBuf>,
    optional: bool,
}

fn resolve_entry(key: &str, spec: &Value, manifest_dir: &Path, workspace: Option<&(PathBuf, Table)>) -> Entry {
    let empty = Table::new();
    let local = spec.as_table().unwrap_or(&empty);
    let optional = local.get("optional").and_then(Value::as_bool).unwrap_or(false);
    let (base, table) = if local.get("workspace").and_then(Value::as_bool) == Some(true) {
        let (root, root_manifest) = workspace.expect("`workspace = true` but no workspace root was found");
        let inherited = root_manifest
            .get("workspace")
            .and_then(|w| w.get("dependencies"))
            .and_then(|d| d.get(key))
            .unwrap_or_else(|| panic!("`{key}.workspace = true` but [workspace.dependencies] has no `{key}`"));
        (root.clone(), inherited.as_table().cloned().unwrap_or_default())
    } else {
        (manifest_dir.to_path_buf(), local.clone())
    };
    Entry {
        package: table.get("package").and_then(Value::as_str).map(str::to_owned),
        path: table.get("path").and_then(Value::as_str).map(|p| base.join(p)),
        optional,
    }
}

/// The name under which Cargo passes the dependency to rustc (`--extern <name>=..`).
fn crate_name(key: &str, entry: &Entry, reruns: &mut Vec<PathBuf>) -> (String, &'static str, &'static str) {
    let dep_manifest = entry.path.as_ref().map(|dir| {
        let path = dir.join("Cargo.toml");
        reruns.push(path.clone());
        read_toml(&path)
    });
    let marked = match &dep_manifest {
        Some(m) => {
            let has = m.get("package").and_then(|p| p.get("metadata")).and_then(|md| md.get("di")).is_some();
            if has { "yes" } else { "no" }
        }
        None => "unknown",
    };
    if entry.package.is_some() {
        return (key.replace('-', "_"), "renamed: the dependency key", marked);
    }
    match &dep_manifest {
        Some(m) => match m.get("lib").and_then(|l| l.get("name")).and_then(Value::as_str) {
            Some(lib) => (lib.to_owned(), "path: [lib] name from the dependency's manifest", marked),
            None => {
                let package = m.get("package").and_then(|p| p.get("name")).and_then(Value::as_str).unwrap_or(key);
                (package.replace('-', "_"), "path: package name from the dependency's manifest", marked)
            }
        },
        None => (key.replace('-', "_"), "guess: key with - as _ (registry/git manifest not read)", marked),
    }
}

/// An optional dependency is active if an enabled feature names `dep:key` or `key/..`
/// (not `key?/..`), or if `key` is itself enabled as the implicit feature (which exists only
/// when no feature uses `dep:key`).
fn optional_enabled(key: &str, features: &Table, enabled: &BTreeSet<String>) -> bool {
    let dep_ref = format!("dep:{key}");
    let feat_ref = format!("{key}/");
    let entries = |feature: &str| -> Vec<String> {
        features
            .get(feature)
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default()
    };
    let uses_dep_syntax =
        features.values().filter_map(Value::as_array).flatten().filter_map(Value::as_str).any(|e| e == dep_ref);
    if !uses_dep_syntax && enabled.contains(key) {
        return true;
    }
    enabled.iter().any(|f| entries(f).iter().any(|e| *e == dep_ref || e.starts_with(&feat_ref)))
}

/// The nearest ancestor manifest with a `[workspace]` table (or `package.workspace`).
fn find_workspace_root(manifest_dir: &Path, manifest: &Table) -> Option<(PathBuf, Table)> {
    if manifest.contains_key("workspace") {
        return Some((manifest_dir.to_path_buf(), manifest.clone()));
    }
    if let Some(rel) = manifest.get("package").and_then(|p| p.get("workspace")).and_then(Value::as_str) {
        let root = manifest_dir.join(rel);
        let table = read_toml(&root.join("Cargo.toml"));
        return Some((root, table));
    }
    let mut dir = manifest_dir.parent();
    while let Some(d) = dir {
        let candidate = d.join("Cargo.toml");
        if candidate.is_file() {
            let table = read_toml(&candidate);
            if table.contains_key("workspace") {
                return Some((d.to_path_buf(), table));
            }
        }
        dir = d.parent();
    }
    None
}

fn render(header: &str, lines: &[Line], const_name: &str, extra: Option<(&[(String, String)], u128)>) -> String {
    let mut out = format!("{header}\n");
    let mut seen = BTreeSet::new();
    for l in lines {
        if !seen.insert((l.name.clone(), l.cfg.clone())) {
            continue;
        }
        if let Some(cfg) = &l.cfg {
            let _ = writeln!(out, "#[cfg({cfg})]");
        }
        let _ = writeln!(out, "extern crate {} as _;", l.name);
    }
    let _ = writeln!(
        out,
        "/// (crate name, manifest table, cfg copied onto the item, how the name was found, `[package.metadata.di]` seen)"
    );
    let _ = writeln!(out, "#[allow(dead_code)]\npub const {const_name}: &[(&str, &str, &str, &str, &str)] = &[");
    for l in lines {
        let cfg = l.cfg.clone().unwrap_or_default();
        let _ = writeln!(out, "    ({:?}, {:?}, {:?}, {:?}, {:?}),", l.name, l.table, cfg, l.how, l.marked);
    }
    out.push_str("];\n");
    if let Some((skipped, micros)) = extra {
        out.push_str(
            "/// Dependencies left out: (key, reason).\n#[allow(dead_code)]\npub const SKIPPED: &[(&str, &str)] = &[\n",
        );
        for (key, why) in skipped {
            let _ = writeln!(out, "    ({key:?}, {why:?}),");
        }
        out.push_str("];\n");
        let _ = writeln!(
            out,
            "/// Time the scan took inside the build script.\n#[allow(dead_code)]\npub const SCAN_MICROS: u128 = {micros};"
        );
    }
    out
}

fn read_toml(path: &Path) -> Table {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    text.parse::<Table>().unwrap_or_else(|e| panic!("parse {}: {e}", path.display()))
}

fn write_file(path: &Path, text: &str) {
    fs::write(path, text).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
}

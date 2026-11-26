//! Build-script helper for route (a), `cargo metadata` flavour. Called from an app's
//! `build.rs`, it runs the cargo that is performing the build (the `CARGO` environment
//! variable) as `cargo metadata` on the package's own manifest, with the features of this
//! build (`CARGO_CFG_FEATURE`) and `--filter-platform $TARGET`, and writes
//! `extern crate <name> as _;` for every normal dependency in the package's resolve node.
//! Cargo's own resolver then decides renames, `[lib] name`s (also of registry packages),
//! optional dependencies and target tables.
//!
//! `SCAN_METADATA_MODE` selects the nested command line, so the runner can compare them
//! without code edits:
//!
//! | mode | extra flags |
//! |---|---|
//! | `filtered-offline` (default) | `--filter-platform $TARGET --offline` |
//! | `unfiltered-offline` | `--offline`; target-specific dependencies get their `cfg` copied verbatim |
//! | `filtered-online` | `--filter-platform $TARGET` |
//! | `no-deps` | `--no-deps --offline`; no resolve, so nothing is emitted |
//!
//! Every mode passes `--locked`, so the nested cargo never rewrites `Cargo.lock` while the
//! outer build is running.
//!
//! [`nested_metadata`] and [`rerun_on_manifests`] are public for the hybrid route's c-wiring.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

pub use cargo_metadata;
use cargo_metadata::{DependencyKind, Metadata, MetadataCommand, Package, PackageId};

/// The output of the nested `cargo metadata`, and how it was run.
pub struct Nested {
    pub metadata: Metadata,
    pub args: Vec<String>,
    pub millis: u128,
    pub stderr: String,
    /// Whether `--filter-platform` was passed (every listed dependency is active for TARGET).
    pub filtered: bool,
}

impl Nested {
    /// The package whose build script is running.
    pub fn root(&self) -> &Package {
        let manifest_path = PathBuf::from(env::var_os("CARGO_MANIFEST_PATH").expect("CARGO_MANIFEST_PATH is set"));
        self.metadata
            .packages
            .iter()
            .find(|p| p.manifest_path.as_std_path() == manifest_path)
            .expect("the package being built is in the metadata")
    }

    pub fn package(&self, id: &PackageId) -> Option<&Package> {
        self.metadata.packages.iter().find(|p| &p.id == id)
    }
}

/// Runs the nested `cargo metadata` for the package whose build script is running, with that
/// build's features and target. A failing nested cargo fails the build (panic).
pub fn nested_metadata() -> Nested {
    println!("cargo::rerun-if-env-changed=SCAN_METADATA_MODE");
    let mode = env::var("SCAN_METADATA_MODE").unwrap_or_else(|_| "filtered-offline".to_owned());
    let cargo = env::var_os("CARGO").expect("CARGO is set for build scripts");
    let manifest_path = PathBuf::from(env::var_os("CARGO_MANIFEST_PATH").expect("CARGO_MANIFEST_PATH is set"));
    let target = env::var("TARGET").expect("TARGET is set for build scripts");
    let features: Vec<String> = env::var("CARGO_CFG_FEATURE")
        .unwrap_or_default()
        .split(',')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();

    let mut args: Vec<String> =
        ["metadata", "--format-version", "1", "--locked", "--no-default-features"].map(str::to_owned).to_vec();
    args.push("--manifest-path".to_owned());
    args.push(manifest_path.display().to_string());
    if !features.is_empty() {
        args.push("--features".to_owned());
        args.push(features.join(","));
    }
    let filtered = mode.starts_with("filtered");
    match mode.as_str() {
        "filtered-offline" => args.extend(["--filter-platform".to_owned(), target, "--offline".to_owned()]),
        "unfiltered-offline" => args.push("--offline".to_owned()),
        "filtered-online" => args.extend(["--filter-platform".to_owned(), target]),
        "no-deps" => args.extend(["--no-deps".to_owned(), "--offline".to_owned()]),
        other => panic!("unknown SCAN_METADATA_MODE `{other}`"),
    }

    let start = Instant::now();
    let output = Command::new(&cargo)
        .args(&args)
        .output()
        .unwrap_or_else(|e| panic!("cannot spawn {}: {e}", Path::new(&cargo).display()));
    let millis = start.elapsed().as_millis();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if !output.status.success() {
        // The build fails here and cargo prints this message with the nested error.
        panic!("NESTED-METADATA-FAILED `cargo {}`:\n{stderr}", args.join(" "));
    }
    let stdout = String::from_utf8(output.stdout).expect("cargo metadata prints UTF-8");
    let metadata = MetadataCommand::parse(stdout).expect("cargo metadata JSON parses");
    Nested { metadata, args, millis, stderr, filtered }
}

/// `rerun-if-changed` for the package's manifest, the workspace root manifest and the
/// manifest of every path package the package depends on, directly or not (descriptors may
/// live there). Other workspace members are left out: their manifests do not matter here.
/// `Cargo.lock` is included because `cargo update` can swap a registry dependency for a
/// version with another library name or descriptor without touching any manifest.
pub fn rerun_on_manifests(nested: &Nested) {
    let root = nested.root();
    let mut reruns: BTreeSet<PathBuf> = BTreeSet::new();
    reruns.insert(root.manifest_path.clone().into_std_path_buf());
    reruns.insert(nested.metadata.workspace_root.join("Cargo.toml").into_std_path_buf());
    reruns.insert(nested.metadata.workspace_root.join("Cargo.lock").into_std_path_buf());
    if let Some(resolve) = &nested.metadata.resolve {
        let mut stack = vec![root.id.clone()];
        let mut seen = BTreeSet::new();
        while let Some(id) = stack.pop() {
            if !seen.insert(id.clone()) {
                continue;
            }
            if let Some(node) = resolve.nodes.iter().find(|n| n.id == id) {
                stack.extend(node.deps.iter().map(|d| d.pkg.clone()));
            }
        }
        for p in nested.metadata.packages.iter().filter(|p| p.source.is_none() && seen.contains(&p.id)) {
            reruns.insert(p.manifest_path.clone().into_std_path_buf());
        }
    }
    for path in &reruns {
        println!("cargo::rerun-if-changed={}", path.display());
    }
}

struct Line {
    name: String,
    kind: &'static str,
    cfg: Option<String>,
    marked: &'static str,
}

pub fn generate() {
    let start = Instant::now();
    let nested = nested_metadata();
    let target = env::var("TARGET").expect("TARGET is set for build scripts");
    let root = nested.root();
    let mut lines: Vec<Line> = Vec::new();
    if let Some(resolve) = &nested.metadata.resolve {
        let node = resolve.nodes.iter().find(|n| n.id == root.id).expect("the package has a resolve node");
        for dep in &node.deps {
            let marked = match nested.package(&dep.pkg) {
                Some(p) if p.metadata.get("di").is_some() => "yes",
                Some(_) => "no",
                None => "unknown",
            };
            for info in &dep.dep_kinds {
                let kind = match info.kind {
                    DependencyKind::Normal => "normal",
                    DependencyKind::Development => "dev",
                    _ => continue,
                };
                // With --filter-platform every listed dependency is active for TARGET. Without
                // it the platform expression is copied onto the item, as scan-toml does.
                let cfg = match (&info.target, nested.filtered) {
                    (Some(platform), false) => {
                        let text = platform.to_string();
                        match text.strip_prefix("cfg(").and_then(|t| t.strip_suffix(')')) {
                            Some(expr) => Some(expr.to_owned()),
                            None if text == target => None,
                            None => continue,
                        }
                    }
                    _ => None,
                };
                lines.push(Line { name: dep.name.clone(), kind, cfg, marked });
            }
        }
    }
    rerun_on_manifests(&nested);

    let micros = start.elapsed().as_micros();
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is set for build scripts"));
    let args = nested.args.join(" ");
    let header = format!("// Generated by scan-metadata from `cargo {args}`.");
    let main: Vec<&Line> = lines.iter().filter(|l| l.kind == "normal").collect();
    let dev: Vec<&Line> = lines.iter().filter(|l| l.kind == "dev").collect();
    let mut text = render(&header, &main, "SCANNED");
    let _ = writeln!(
        text,
        "/// Time the whole scan took inside the build script.\n#[allow(dead_code)]\npub const SCAN_MICROS: u128 = {micros};"
    );
    let _ = writeln!(
        text,
        "/// Wall time of the nested `cargo metadata`.\n#[allow(dead_code)]\npub const NESTED_MILLIS: u128 = {};",
        nested.millis
    );
    let _ = writeln!(text, "#[allow(dead_code)]\npub const NESTED_ARGS: &str = {args:?};");
    let _ = writeln!(
        text,
        "/// What the nested cargo printed on stderr (lock waits, downloads).\n#[allow(dead_code)]\npub const NESTED_STDERR: &str = {:?};",
        nested.stderr
    );
    fs::write(out_dir.join("features.rs"), text).expect("write features.rs");
    fs::write(out_dir.join("dev_features.rs"), render(&header, &dev, "SCANNED_DEV")).expect("write dev_features.rs");
}

fn render(header: &str, lines: &[&Line], const_name: &str) -> String {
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
    let _ = writeln!(out, "/// (crate name, dependency kind, cfg copied onto the item, `[package.metadata.di]` seen)");
    let _ = writeln!(out, "#[allow(dead_code)]\npub const {const_name}: &[(&str, &str, &str, &str)] = &[");
    for l in lines {
        let _ =
            writeln!(out, "    ({:?}, {:?}, {:?}, {:?}),", l.name, l.kind, l.cfg.clone().unwrap_or_default(), l.marked);
    }
    out.push_str("];\n");
    out
}

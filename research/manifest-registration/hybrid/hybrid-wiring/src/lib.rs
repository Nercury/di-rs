//! App-side build-script helper for the hybrid route: route (a)'s nested `cargo metadata`
//! reads route (b)'s descriptors from `[package.metadata.di]` in each feature's own
//! Cargo.toml, so features need neither a build script nor `links`; b-wiring validates them
//! and generates the same typed wiring.
//!
//! The crate path comes from Cargo's resolve instead of the descriptor: the dependency's
//! name as the app sees it (renames and `[lib] name` applied), and for a feature inside a
//! pack (`pack = true`, which promises `pub use <dependency>;`) the path through the pack.
//! Packs are searched breadth first, so a feature that is also a direct dependency is named
//! directly.
#![forbid(unsafe_code)]

use std::collections::{BTreeSet, VecDeque};

use b_wiring::Descriptor;
use scan_metadata::cargo_metadata::{DependencyKind, PackageId};
use scan_metadata::{Nested, nested_metadata, rerun_on_manifests};

pub fn generate() {
    let nested = nested_metadata();
    rerun_on_manifests(&nested);
    b_wiring::generate_from(&collect(&nested));
}

fn collect(nested: &Nested) -> Vec<Descriptor> {
    let Some(resolve) = &nested.metadata.resolve else { return Vec::new() };
    let strings = |v: &serde_json::Value| -> Vec<String> {
        v.as_array().into_iter().flatten().filter_map(|s| s.as_str()).map(str::to_owned).collect()
    };
    let mut descriptors = Vec::new();
    let mut described: BTreeSet<PackageId> = BTreeSet::new();
    let mut visited: BTreeSet<PackageId> = BTreeSet::new();
    let mut queue: VecDeque<(PackageId, String)> = VecDeque::from([(nested.root().id.clone(), String::new())]);
    while let Some((id, prefix)) = queue.pop_front() {
        let Some(node) = resolve.nodes.iter().find(|n| n.id == id) else { continue };
        for dep in node.deps.iter().filter(|d| d.dep_kinds.iter().any(|k| k.kind == DependencyKind::Normal)) {
            let Some(package) = nested.package(&dep.pkg) else { continue };
            let path = if prefix.is_empty() { dep.name.clone() } else { format!("{prefix}::{}", dep.name) };
            let di = &package.metadata["di"];
            if di["pack"].as_bool() == Some(true) && visited.insert(package.id.clone()) {
                queue.push_back((package.id.clone(), path.clone()));
            }
            if let Some(ty) = di["ty"].as_str()
                && described.insert(package.id.clone())
            {
                descriptors.push(Descriptor {
                    source: "metadata".to_owned(),
                    feature: package.name.to_string(),
                    path,
                    ty: ty.to_owned(),
                    ctor: di["ctor"].as_str().unwrap_or("new").to_owned(),
                    provides: strings(&di["provides"]),
                    requires: strings(&di["requires"]),
                    bridge: di["bridge"].as_bool() == Some(true),
                });
            }
        }
    }
    descriptors
}

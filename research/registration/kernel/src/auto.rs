//! Auto-discovered features and bridges (check 4). A feature crate puts a [`FeatureDecl`]
//! into [`FEATURES`]; an integration crate puts a [`BridgeDecl`] into [`BRIDGES`]. [`boot`]
//! registers every linked feature, then activates each bridge whose required contracts are
//! all present and reports the others as skipped.

use crate::container::{Container, ServiceKey};
use linkme::distributed_slice;

pub struct FeatureDecl {
    pub name: &'static str,
    pub register: fn(&mut Container),
}

pub struct BridgeDecl {
    pub name: &'static str,
    pub requires: &'static [ServiceKey],
    pub activate: fn(&mut Container),
}

#[distributed_slice]
pub static FEATURES: [FeatureDecl];

#[distributed_slice]
pub static BRIDGES: [BridgeDecl];

#[derive(Debug, Default)]
pub struct BootReport {
    pub features: Vec<&'static str>,
    pub active_bridges: Vec<&'static str>,
    /// Each skipped bridge with the contracts it found missing.
    pub skipped_bridges: Vec<(&'static str, Vec<&'static str>)>,
}

pub fn boot() -> (Container, BootReport) {
    let mut container = Container::default();
    let mut report = BootReport::default();
    // Sorted by name: raw slice order is link order (check 3), nothing to rely on.
    let mut features: Vec<&FeatureDecl> = FEATURES.iter().collect();
    features.sort_by_key(|f| f.name);
    for feature in features {
        (feature.register)(&mut container);
        report.features.push(feature.name);
    }
    let mut bridges: Vec<&BridgeDecl> = BRIDGES.iter().collect();
    bridges.sort_by_key(|b| b.name);
    for bridge in bridges {
        let missing: Vec<&'static str> = bridge
            .requires
            .iter()
            .filter(|key| !container.has(**key))
            .map(|key| key.name)
            .collect();
        if missing.is_empty() {
            (bridge.activate)(&mut container);
            report.active_bridges.push(bridge.name);
        } else {
            report.skipped_bridges.push((bridge.name, missing));
        }
    }
    (container, report)
}

/// Boots and prints the line the runner checks.
pub fn boot_and_report(bin: &str) {
    let (container, report) = boot();
    println!(
        "BRIDGE bin={bin} features={:?} active={:?} skipped={:?} {}",
        report.features,
        report.active_bridges,
        report.skipped_bridges,
        crate::contracts::exercise(&container)
    );
}

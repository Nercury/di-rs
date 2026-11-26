//! The extension point every feature crate registers into: a linkme distributed slice of
//! package names. An entry is present at runtime only if the feature's rlib reached the
//! linker, so printing the slice shows which features a build actually linked.
//!
//! Feature crates register with `#[linkme(crate = registry::linkme)]`, so they depend on
//! this crate alone.
#![forbid(unsafe_code)]

pub use linkme;

/// One linked feature.
#[derive(Debug, Clone, Copy)]
pub struct Feature {
    pub package: &'static str,
}

#[linkme::distributed_slice]
pub static FEATURES: [Feature];

/// Package names of every linked feature, sorted (link order is not meaningful).
pub fn linked() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = FEATURES.iter().map(|f| f.package).collect();
    names.sort_unstable();
    names
}

/// The line the runner parses.
pub fn report(app: &str) {
    println!("LINKED app={app} features=[{}]", linked().join(","));
}

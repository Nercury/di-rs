//! Route (b) feature that provides `BuildTool`; app-b lists it under
//! `[build-dependencies]`, to check whether a build-dependency's metadata reaches the app's
//! build script.
#![forbid(unsafe_code)]

use b_contracts::{BuildTool, journal};

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

pub struct BuildHelper;

impl BuildHelper {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        journal("b-buildtool");
        BuildHelper
    }
}

impl BuildTool for BuildHelper {}

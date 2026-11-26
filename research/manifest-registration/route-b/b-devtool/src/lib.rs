//! Route (b) feature that provides `DevTool`; app-b lists it under `[dev-dependencies]`, to
//! check whether a dev-dependency's metadata reaches the app's build script.
#![forbid(unsafe_code)]

use b_contracts::{DevTool, journal};

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

pub struct DevHelper;

impl DevHelper {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        journal("b-devtool");
        DevHelper
    }
}

impl DevTool for DevHelper {}

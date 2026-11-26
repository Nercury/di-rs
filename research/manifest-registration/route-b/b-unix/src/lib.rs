//! Route (b) feature that provides `Unix`; app-b lists it under
//! `[target.'cfg(unix)'.dependencies]`, so on Windows it is not built and publishes
//! nothing.
#![forbid(unsafe_code)]

use b_contracts::{Unix, journal};

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

pub struct UnixOnly;

impl UnixOnly {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        journal("b-unix");
        UnixOnly
    }
}

impl Unix for UnixOnly {}

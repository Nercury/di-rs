//! Route (b) feature that is a second provider of `Log`; an app depending on it and on
//! b-log must fail to build.
#![forbid(unsafe_code)]

use b_contracts::{Log, journal};

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

pub struct AltLog;

impl AltLog {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        journal("b-log-alt");
        AltLog
    }
}

impl Log for AltLog {
    fn log(&self, _line: &str) {}
}

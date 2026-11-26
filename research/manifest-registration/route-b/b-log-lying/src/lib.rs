//! Route (b) feature that claims `Log` in its descriptor, but `NotALog` does not implement
//! it; the generated wiring must not compile.
#![forbid(unsafe_code)]

use b_contracts::journal;

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

pub struct NotALog;

impl NotALog {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        journal("b-log-lying");
        NotALog
    }
}

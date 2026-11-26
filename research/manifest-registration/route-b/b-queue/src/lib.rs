//! Route (b) feature that provides `Queue`. The app depends on it only through
//! b-pack-plain, which neither has `links` nor re-publishes, so the app never sees this
//! descriptor.
#![forbid(unsafe_code)]

use b_contracts::{Queue, journal};

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

pub struct MemQueue;

impl MemQueue {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        journal("b-queue");
        MemQueue
    }
}

impl Queue for MemQueue {}

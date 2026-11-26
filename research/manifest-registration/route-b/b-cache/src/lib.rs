//! Route (b) feature that provides `Cache`. The app depends on it only through
//! b-pack-republish, which re-publishes this descriptor and re-exports the crate.
#![forbid(unsafe_code)]

use b_contracts::{Cache, Log, journal};

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

pub struct LruCache;

impl LruCache {
    pub fn new(log: &dyn Log) -> Self {
        log.log("b-cache: constructed with a Log");
        journal("b-cache");
        LruCache
    }
}

impl Cache for LruCache {}

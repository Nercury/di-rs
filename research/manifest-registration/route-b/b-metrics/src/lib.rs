//! Route (b) feature that provides `Metrics` and requires `Log`; its library is called
//! `metrics_core`, and the descriptor carries that name.
#![forbid(unsafe_code)]

use std::cell::Cell;

use b_contracts::{Log, Metrics, journal};

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

pub struct Counter {
    count: Cell<u32>,
}

impl Counter {
    pub fn new(log: &dyn Log) -> Self {
        log.log("b-metrics: constructed with a Log");
        journal("b-metrics");
        Counter { count: Cell::new(0) }
    }

    pub fn count(&self) -> u32 {
        self.count.get()
    }
}

impl Metrics for Counter {
    fn incr(&self, _key: &str) {
        self.count.set(self.count.get() + 1);
    }
}

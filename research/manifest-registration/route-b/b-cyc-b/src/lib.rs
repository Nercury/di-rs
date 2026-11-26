//! Route (b) feature that provides `CycB` and requires `CycA`, closing a cycle with
//! b-cyc-a.
#![forbid(unsafe_code)]

use b_contracts::{CycA, CycB, journal};

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

pub struct B;

impl B {
    pub fn new(_a: &dyn CycA) -> Self {
        journal("b-cyc-b");
        B
    }
}

impl CycB for B {}

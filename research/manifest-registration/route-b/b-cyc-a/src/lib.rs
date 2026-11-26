//! Route (b) feature that provides `CycA` and requires `CycB`, which b-cyc-b provides while
//! requiring `CycA`.
#![forbid(unsafe_code)]

use b_contracts::{CycA, CycB, journal};

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

pub struct A;

impl A {
    pub fn new(_b: &dyn CycB) -> Self {
        journal("b-cyc-a");
        A
    }
}

impl CycA for A {}

//! Feature B's registrations through linkme (used by the order check together with A).
#![forbid(unsafe_code)]

use kernel::{Item, LINKME_ITEMS, LINKME_POSITIONED};
use linkme::distributed_slice;

#[distributed_slice(LINKME_ITEMS)]
static B_FIRST: Item = Item { feature: "b", name: "b.first", priority: 0 };

#[distributed_slice(LINKME_ITEMS)]
static B_SECOND: Item = Item { feature: "b", name: "b.second", priority: 20 };

#[distributed_slice(LINKME_POSITIONED, 1)]
static B_POS1: Item = Item { feature: "b", name: "b.pos1", priority: 0 };

#[distributed_slice(LINKME_POSITIONED, 3)]
static B_POS3: Item = Item { feature: "b", name: "b.pos3", priority: 0 };

pub fn marker() -> &'static str {
    "feature-b-linkme"
}

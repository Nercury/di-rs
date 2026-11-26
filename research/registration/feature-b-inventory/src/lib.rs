//! Feature B's registrations through inventory (used by the order check together with A).
#![forbid(unsafe_code)]

use kernel::Item;

inventory::submit! { Item { feature: "b", name: "b.first", priority: 0 } }
inventory::submit! { Item { feature: "b", name: "b.second", priority: 20 } }

pub fn marker() -> &'static str {
    "feature-b-inventory"
}

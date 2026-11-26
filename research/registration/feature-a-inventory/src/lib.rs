//! Feature A's registrations through inventory: the same items as feature-a-linkme, so the
//! two mechanisms can be compared cell by cell.
// `submit!` expands to a `.CRT$XCU` constructor; this checks that a feature crate can still
// forbid unsafe code itself.
#![forbid(unsafe_code)]

use kernel::Item;

inventory::submit! { Item { feature: "a", name: "a.first", priority: 20 } }
inventory::submit! { Item { feature: "a", name: "a.second", priority: -5 } }

/// Called by the `call` variant to create an ordinary symbol reference.
pub fn marker() -> &'static str {
    "feature-a-inventory"
}

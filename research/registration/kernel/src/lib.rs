//! Extension points that feature crates contribute to. The checks, commands and results
//! index live in the `runner` crate docs; this crate holds what the feature crates and apps
//! share:
//!
//! * [`LINKME_ITEMS`]: a linkme distributed slice of [`Item`] (checks 1, 3, 7).
//! * `inventory::collect!(Item)`: the same item type collected by inventory (checks 2, 3, 7).
//! * [`LINKME_POSITIONED`]: a second slice filled with linkme's undocumented positional form
//!   `#[distributed_slice(PATH, N)]`, to observe what it does to order on MSVC (check 3).
//! * [`container`], [`contracts`], [`auto`]: a TypeId-keyed service container, two contracts
//!   and auto-discovered features and bridges (check 4).
//! * [`explicit`]: Bevy-style `App::add`, plus a typed builder that refuses to compile when a
//!   bridge's required contracts are provided by no added plugin (check 6).
//!
//! Registration in doctests (`cargo test -p kernel --doc`). Edition 2024 compiles the first
//! two examples into one merged doctest binary, so a crate linked by one example is linked
//! for all of them; `standalone_crate` opts out of the merge.
//!
//! ```
//! use feature_a_linkme as _; // this example links feature A
//! assert_eq!(kernel::linkme_items().len(), 2);
//! ```
//!
//! ```
//! // This example never names feature_a_linkme, yet sees its items: the example above
//! // linked it into the shared binary.
//! assert_eq!(kernel::linkme_items().len(), 2);
//! ```
//!
//! ```standalone_crate
//! // The same code as the previous example, compiled as its own crate: nothing is linked.
//! assert_eq!(kernel::linkme_items().len(), 0);
//! ```

// The slice declarations and `inventory::collect!` expand to unsafe code inside the macro
// crates; the crate that owns the extension points can still forbid unsafe code itself.
#![forbid(unsafe_code)]

use linkme::distributed_slice;

pub mod auto;
pub mod container;
pub mod contracts;
pub mod explicit;

/// One registered item. A feature expresses ordering through `priority` (lower first);
/// `name` breaks ties, so the sorted order never depends on link order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub feature: &'static str,
    pub name: &'static str,
    pub priority: i32,
}

/// Filled by `#[distributed_slice(LINKME_ITEMS)]` statics in feature crates.
#[distributed_slice]
pub static LINKME_ITEMS: [Item];

/// Filled by `#[distributed_slice(LINKME_POSITIONED, N)]` statics (undocumented linkme form).
#[distributed_slice]
pub static LINKME_POSITIONED: [Item];

// Filled by `inventory::submit!` in feature crates. inventory keys its registry by type.
inventory::collect!(Item);

/// Items in the linkme slice, in the order the linker laid them out.
pub fn linkme_items() -> Vec<Item> {
    LINKME_ITEMS.iter().copied().collect()
}

/// Items in the positional linkme slice, in the order the linker laid them out.
pub fn linkme_positioned() -> Vec<Item> {
    LINKME_POSITIONED.iter().copied().collect()
}

/// Items in the inventory registry, in raw iteration order.
pub fn inventory_items() -> Vec<Item> {
    inventory::iter::<Item>.into_iter().copied().collect()
}

/// The deterministic order: by `priority`, then by `name`.
pub fn sorted(mut items: Vec<Item>) -> Vec<Item> {
    items.sort_by(|a, b| (a.priority, a.name).cmp(&(b.priority, b.name)));
    items
}

pub fn names(items: &[Item]) -> String {
    items.iter().map(|i| i.name).collect::<Vec<_>>().join(",")
}

/// The line the runner parses: which items each mechanism sees in this binary.
pub fn report(bin: &str, ctx: &str) {
    println!(
        "ITEMS bin={bin} ctx={ctx} linkme=[{}] inventory=[{}]",
        names(&linkme_items()),
        names(&inventory_items())
    );
}

/// Raw and sorted order for both mechanisms, plus the positional slice (check 3).
pub fn report_order(bin: &str) {
    let lk = linkme_items();
    let inv = inventory_items();
    println!(
        "ORDER bin={bin} linkme_raw=[{}] inventory_raw=[{}] positioned_raw=[{}] linkme_sorted=[{}] inventory_sorted=[{}]",
        names(&lk),
        names(&inv),
        names(&linkme_positioned()),
        names(&sorted(lk.clone())),
        names(&sorted(inv.clone())),
    );
}

/// Unit tests compile this crate a second time (with `--test`), while the feature crates
/// pulled in as dev-dependencies link against the regular `kernel` rlib. The test binary
/// therefore contains two copies of everything above; this test reports what the test
/// copy observes.
#[cfg(test)]
mod tests {
    use feature_a_inventory as _;
    use feature_a_linkme as _;

    #[test]
    fn unit_test_with_dev_dependency_cycle() {
        let linkme = std::panic::catch_unwind(|| super::linkme_items().len());
        let linkme = match linkme {
            Ok(n) => format!("{n}-items"),
            Err(payload) => {
                let msg = payload
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                format!("panic({msg})")
            }
        };
        let inventory = super::inventory_items().len();
        println!("RESULT kernel-unit-test linkme={linkme} inventory={inventory}-items");
    }
}

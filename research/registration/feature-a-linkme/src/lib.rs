//! Feature A's registrations through linkme. Nothing in this crate is ever called by the
//! matrix apps (except `marker` in the `call` variant), so its items show up only if the
//! crate is linked into the binary.
// The registrations expand to `#[unsafe(link_section)]` statics; this checks that a feature
// crate can still forbid unsafe code itself.
#![forbid(unsafe_code)]

use kernel::{Item, LINKME_ITEMS, LINKME_POSITIONED};
use linkme::distributed_slice;

#[distributed_slice(LINKME_ITEMS)]
static A_FIRST: Item = Item { feature: "a", name: "a.first", priority: 20 };

#[distributed_slice(LINKME_ITEMS)]
static A_SECOND: Item = Item { feature: "a", name: "a.second", priority: -5 };

// Undocumented positional form: the number becomes a section-name suffix (`$b0002`).
#[distributed_slice(LINKME_POSITIONED, 2)]
static A_POS2: Item = Item { feature: "a", name: "a.pos2", priority: 0 };

#[distributed_slice(LINKME_POSITIONED)]
static A_UNPOSITIONED: Item = Item { feature: "a", name: "a.unpositioned", priority: 0 };

/// Called by the `call` variant to create an ordinary symbol reference.
pub fn marker() -> &'static str {
    "feature-a-linkme"
}

//! Like relay-unref, but it names feature A with underscore imports, which is enough to put
//! feature A into every binary that links this crate.
#![forbid(unsafe_code)]

use feature_a_inventory as _;
use feature_a_linkme as _;

pub fn relay() -> &'static str {
    "relay-use"
}

//! Guarantees: "Neither a `Cx` nor a `Scope` is `UnwindSafe`". The registry itself is not
//! either, so a host that moves a registry into what it runs under `catch_unwind` needs the
//! wrapper as well. Control: with `AssertUnwindSafe`. Rejected: without.

use std::panic::{AssertUnwindSafe, catch_unwind};

use di::{Registry, Scope};

#[cfg(not(feature = "registry_under_catch_unwind"))]
pub fn count(registry: Registry) -> Option<usize> {
    catch_unwind(AssertUnwindSafe(move || Scope::child_count(&registry.cx().create(1u8)))).ok()
}

#[cfg(feature = "registry_under_catch_unwind")]
pub fn count(registry: Registry) -> Option<usize> {
    catch_unwind(move || Scope::child_count(&registry.cx().create(1u8))).ok()
}

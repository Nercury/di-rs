//! Route (a) feature reached through an optional dependency enabled through `extras =
//! ["dep:feat-optional"]`. It contains only a registration, so `registry::linked()` lists
//! it exactly when the app's binary links this crate.
#![forbid(unsafe_code)]

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

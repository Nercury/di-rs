//! Route (a) feature reached through a dependency the rerun check adds with `cargo add` and
//! removes with `cargo remove`. It contains only a registration, so `registry::linked()`
//! lists it exactly when the app's binary links this crate.
#![forbid(unsafe_code)]

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

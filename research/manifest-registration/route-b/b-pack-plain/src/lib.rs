//! A pack that bundles b-queue and re-exports it, but does not re-publish its descriptor
//! (it has no `links`), so an app depending on this pack never learns about b-queue.
#![forbid(unsafe_code)]

pub use b_queue;

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

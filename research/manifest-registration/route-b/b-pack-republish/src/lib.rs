//! A pack that bundles b-cache, re-publishes its descriptor (build.rs) and re-exports the
//! crate, so the app's generated code can reach it as `b_pack_republish::b_cache`.
#![forbid(unsafe_code)]

pub use b_cache;

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

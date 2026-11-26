//! An intermediate "pack": Cargo gives b-cache's descriptor to this build script only (one
//! hop), so it re-publishes it under this package's own `links` name. The crate path is
//! rewritten to go through the re-export in lib.rs, because the app cannot name b-cache, a
//! dependency it does not declare.
use std::time::{SystemTime, UNIX_EPOCH};

fn now_micros() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros()).unwrap_or(0)
}

fn main() {
    let started = now_micros();
    println!("cargo::rerun-if-changed=build.rs");
    let inner = std::env::var("DEP_DI_B_CACHE_DI_DESCRIPTOR").expect("b-cache has links and publishes a descriptor");
    let routed = inner.replace("path:b_cache;", "path:b_pack_republish::b_cache;");
    println!("cargo::metadata=di_descriptor={routed}");
    // Measurement scaffolding: the runner reads these from cargo's JSON messages.
    println!("cargo::rustc-env=DI_BUILD_SCRIPT_STARTED_US={started}");
    println!("cargo::rustc-env=DI_BUILD_SCRIPT_FINISHED_US={}", now_micros());
}

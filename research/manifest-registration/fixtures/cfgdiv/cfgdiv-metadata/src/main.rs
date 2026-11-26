//! Target-specific dependencies keyed on `debug_assertions`, built in dev and release.
//! scan-metadata asks `cargo metadata --filter-platform`, so the list matches the
//! dependencies Cargo really passes.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/features.rs"));

fn main() {
    registry::report("cfgdiv-metadata");
    println!(
        "RESULT cfgdiv-metadata cfg-debug-assertions={} build-script-CARGO_CFG_DEBUG_ASSERTIONS={}",
        cfg!(debug_assertions),
        env!("BUILD_SCRIPT_SAW_CARGO_CFG_DEBUG_ASSERTIONS")
    );
}

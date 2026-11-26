//! Target-specific dependencies keyed on `debug_assertions`, built in dev and release.
//! scan-toml copies `cfg(..)` keys verbatim onto the `extern crate` items, so rustc
//! evaluates them with the profile's real `debug_assertions`.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/features.rs"));

fn main() {
    registry::report("cfgdiv-toml");
    println!(
        "RESULT cfgdiv-toml cfg-debug-assertions={} build-script-CARGO_CFG_DEBUG_ASSERTIONS={}",
        cfg!(debug_assertions),
        env!("BUILD_SCRIPT_SAW_CARGO_CFG_DEBUG_ASSERTIONS")
    );
}

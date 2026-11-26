//! scan-toml copies `cfg(..)` keys verbatim onto the `extern crate` items, so rustc
//! evaluates them with the profile's real `debug_assertions`.
fn main() {
    // What a build script would see if it evaluated cfg keys itself from CARGO_CFG_*.
    let seen = std::env::var_os("CARGO_CFG_DEBUG_ASSERTIONS").is_some();
    println!("cargo::rustc-env=BUILD_SCRIPT_SAW_CARGO_CFG_DEBUG_ASSERTIONS={seen}");
    scan_toml::generate(scan_toml::Options::default());
}

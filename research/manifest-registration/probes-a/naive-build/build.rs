//! Must not compile: the generator also emits the build-dependency scan-toml, which only
//! the build script gets.
fn main() {
    scan_toml::generate(scan_toml::Options { build_in_main: true, ..Default::default() });
}

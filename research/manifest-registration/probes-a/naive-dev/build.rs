//! Must not compile: the generator also emits the dev-dependency feat-dev, which cargo
//! passes to test targets only.
fn main() {
    scan_toml::generate(scan_toml::Options { dev_in_main: true, ..Default::default() });
}

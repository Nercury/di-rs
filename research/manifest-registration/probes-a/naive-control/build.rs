//! Control for naive-dev, naive-build and lint-probe: dev- and build-dependencies stay out of
//! the main file.
fn main() {
    scan_toml::generate(scan_toml::Options::default());
}

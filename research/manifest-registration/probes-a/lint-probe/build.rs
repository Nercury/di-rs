//! Must not compile (cargo's lint): the same build script as naive-control.
fn main() {
    scan_toml::generate(scan_toml::Options::default());
}

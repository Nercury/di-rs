//! Must not compile (cargo's lint): the same build script as naive-control; it never names
//! the build-dependency feat-build.
fn main() {
    scan_toml::generate(scan_toml::Options::default());
}

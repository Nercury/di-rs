//! Re-run on every Cargo.toml change (scan-toml emits `rerun-if-changed` for the manifests
//! it reads).
fn main() {
    scan_toml::generate(scan_toml::Options::default());
}

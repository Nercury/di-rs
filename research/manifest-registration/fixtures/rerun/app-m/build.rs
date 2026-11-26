//! Re-run on every Cargo.toml change (scan-metadata emits `rerun-if-changed` for the
//! manifests involved).
fn main() {
    scan_metadata::generate();
}

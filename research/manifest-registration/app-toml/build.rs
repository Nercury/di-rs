//! Route (a): writes `$OUT_DIR/features.rs` from this package's Cargo.toml (see scan-toml).

// feat-build is a build-dependency. Naming it here satisfies the denied unused-dependency
// lint; scan-toml must keep it out of the binary (rustc never sees it there).
use feat_build as _;

fn main() {
    scan_toml::generate(scan_toml::Options::default());
}

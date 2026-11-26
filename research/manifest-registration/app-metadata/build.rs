//! Route (a): writes `$OUT_DIR/features.rs` from a nested `cargo metadata` (see
//! scan-metadata).

// feat-build is a build-dependency. Naming it here satisfies the denied unused-dependency
// lint; cargo metadata lists it with kind "build", which scan-metadata leaves out.
use feat_build as _;

fn main() {
    scan_metadata::generate();
}

//! Prints which features are linked; the runner adds and removes feat-late in Cargo.toml
//! and checks that this file never changes.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/features.rs"));

fn main() {
    registry::report("app-stale");
}

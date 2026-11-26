//! Hybrid route: wiring generated from the `[package.metadata.di]` tables that a nested
//! `cargo metadata` reports for the whole dependency graph (see hybrid-wiring).
fn main() {
    hybrid_wiring::generate();
}

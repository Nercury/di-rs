//! b-wiring asks to be re-run only when this file changes; whether a `links` dependency added
//! or removed in Cargo.toml still re-runs it is what the rerun check observes.
fn main() {
    b_wiring::generate();
}

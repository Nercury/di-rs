//! Must not compile: b-mail requires `Log` and no direct dependency provides it; build.rs
//! must stop the build.
fn main() {
    b_wiring::generate();
}

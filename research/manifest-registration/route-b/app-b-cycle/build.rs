//! Must not compile: b-cyc-a and b-cyc-b require each other; build.rs must stop the build.
fn main() {
    b_wiring::generate();
}

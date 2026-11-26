//! Must not compile: b-log and b-log-alt both provide `Log`; build.rs must stop the build.
fn main() {
    b_wiring::generate();
}

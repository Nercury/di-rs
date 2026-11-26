//! Must not compile: b-log is renamed to `logging`; its descriptor says `b_log`, a name
//! this crate does not have, so the generated wiring must not compile.
fn main() {
    b_wiring::generate();
}

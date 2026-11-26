//! Must not compile: b-log-lying's descriptor claims `Log`, which its type does not
//! implement; the generated wiring must not compile.
fn main() {
    b_wiring::generate();
}

//! Must not compile: b-log-lying's descriptor claims `Log`, which its type does not
//! implement; the generated wiring must not compile.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/wiring.rs"));

fn main() {
    let _services = wire();
}

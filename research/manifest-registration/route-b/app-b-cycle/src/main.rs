//! Must not compile: b-cyc-a and b-cyc-b require each other; build.rs must stop the build.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/wiring.rs"));

fn main() {
    let _services = wire();
}

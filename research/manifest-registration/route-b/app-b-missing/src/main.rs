//! Must not compile: b-mail requires `Log` and no direct dependency provides it; build.rs
//! must stop the build.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/wiring.rs"));

fn main() {
    let _services = wire();
}

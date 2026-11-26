//! Must not compile: b-log and b-log-alt both provide `Log`; build.rs must stop the build.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/wiring.rs"));

fn main() {
    let _services = wire();
}

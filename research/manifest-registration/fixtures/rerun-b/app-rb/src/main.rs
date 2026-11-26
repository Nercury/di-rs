//! Prints what the generated wiring constructs; the runner adds and removes route (b)
//! features in Cargo.toml and checks that this file never changes.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/wiring.rs"));

fn main() {
    let _services = wire();
    registry::report("app-rb");
    println!("RESULT app-rb wired=[{}]", WIRED.join(","));
}

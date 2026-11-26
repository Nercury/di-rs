//! Must not compile: the generator also emits the dev-dependency feat-dev, which cargo
//! passes to test targets only.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/features.rs"));

fn main() {
    registry::report("naive-dev");
}

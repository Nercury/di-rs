//! Must not compile: the generator also emits the build-dependency scan-toml, which only
//! the build script gets.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/features.rs"));

fn main() {
    registry::report("naive-build");
}

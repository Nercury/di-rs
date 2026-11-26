//! Control for toml-md5: renaming the dependency to its library name makes the key correct.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/features.rs"));

fn main() {
    registry::report("toml-md5-renamed");
}

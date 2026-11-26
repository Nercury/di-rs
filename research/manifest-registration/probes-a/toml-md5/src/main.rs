//! Must not compile: scan-toml cannot read a registry package's manifest, so it guesses
//! `md_5` for `md-5`, whose library is `md5`.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/features.rs"));

fn main() {
    registry::report("toml-md5");
}

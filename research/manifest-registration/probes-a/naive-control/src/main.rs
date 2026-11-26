//! Control for naive-dev and naive-build (dev- and build-dependencies stay out of the main
//! file) and for lint-probe (with `unused_dependencies` denied, the generated `extern crate`
//! lines count as uses of every listed dependency).
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/features.rs"));

fn main() {
    registry::report("naive-control");
}

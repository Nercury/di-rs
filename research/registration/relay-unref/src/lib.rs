//! An intermediate crate (a "bundle" grouping features) that lists feature A in its
//! Cargo.toml but never names it. Apps link this crate; the question is whether feature A
//! comes along.
#![forbid(unsafe_code)]

pub fn relay() -> &'static str {
    "relay-unref"
}

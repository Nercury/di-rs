//! A feature that depends on feat-x 1.x.
#![forbid(unsafe_code)]

pub fn feat_x_version() -> &'static str {
    feat_x::VERSION
}

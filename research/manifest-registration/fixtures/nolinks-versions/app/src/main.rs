//! Prints both versions of feat-x linked into one binary.
#![forbid(unsafe_code)]

fn main() {
    println!("RESULT versions direct={} via-feat-y={}", feat_x::VERSION, feat_y::feat_x_version());
}

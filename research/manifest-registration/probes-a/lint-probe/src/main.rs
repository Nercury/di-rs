//! Must not compile (cargo's lint): naive-control without the `include!` line. feat-plain is
//! listed but never named and `unused_dependencies` is denied, so cargo fails the build after
//! rustc has finished; naive-control passing the same lint shows the generated `extern crate`
//! lines count as uses.
#![forbid(unsafe_code)]

fn main() {
    registry::report("lint-probe");
}

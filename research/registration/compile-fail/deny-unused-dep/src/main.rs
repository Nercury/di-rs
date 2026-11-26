//! Must not build: feature-a-linkme is listed but never named, and the package denies
//! cargo's `unused_dependencies` lint.
fn main() {
    kernel::report("deny-unused-dep", "main");
}

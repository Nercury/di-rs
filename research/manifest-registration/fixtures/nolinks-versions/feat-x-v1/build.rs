//! Publishes a descriptor (only reaches dependents when the package has `links`).
fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::metadata=di_descriptor=feature:feat-x;version:1");
}

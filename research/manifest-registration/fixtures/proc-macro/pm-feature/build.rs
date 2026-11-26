//! The only sanctioned way to hand data to a dependent's build script: `cargo::metadata`
//! printed by a build script of a package with `links`. It runs before this crate compiles,
//! so it cannot know anything the proc macro computes later.
fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::metadata=source=build-script");
}

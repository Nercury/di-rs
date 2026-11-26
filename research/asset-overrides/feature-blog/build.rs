//! Publishes where this feature's resources live, for dependents' build
//! scripts (check 5), and declares the rebuild triggers for the asset trees.

use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());

    // Visible to build scripts of direct dependents as DEP_BLOG_TEMPLATES,
    // DEP_BLOG_STATIC and DEP_BLOG_ASKAMA. For a crates.io dependency these
    // are paths inside ~/.cargo/registry/src, which no dependent can guess.
    println!(
        "cargo::metadata=templates={}",
        dir.join("templates").display()
    );
    println!("cargo::metadata=static={}", dir.join("static").display());
    println!("cargo::metadata=askama={}", dir.join("askama").display());

    // Directory triggers: cargo rescans the whole tree, so adding or editing
    // a file reruns this script, which forces the crate to recompile. That
    // refreshes include_dir!'s file list, which on stable is otherwise only
    // tracked per existing file (include_bytes!), never per directory.
    println!("cargo::rerun-if-changed=templates");
    println!("cargo::rerun-if-changed=static");
    println!("cargo::rerun-if-changed=askama");
    println!("cargo::rerun-if-changed=build.rs");
}

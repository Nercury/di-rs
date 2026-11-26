//! feature-theme depends on feature-blog directly, so this build script is
//! a *direct dependent* of a `links` package and receives DEP_BLOG_* (check 5).
//! It records what it saw and re-publishes it for transitive dependents.

use std::path::PathBuf;

fn main() {
    let blog_templates = std::env::var("DEP_BLOG_TEMPLATES").ok();
    println!(
        "cargo::rustc-env=THEME_BUILD_SAW_DEP_BLOG_TEMPLATES={}",
        blog_templates.as_deref().unwrap_or("")
    );

    // Re-export: DEP_* only reaches immediate dependents, so a crate that
    // depends on the theme alone can only learn the blog's paths if the theme
    // passes them on under its own `links` name.
    if let Some(dir) = &blog_templates {
        println!("cargo::metadata=blog_templates={dir}");
    }
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    println!(
        "cargo::metadata=templates={}",
        dir.join("templates").display()
    );

    println!("cargo::rerun-if-changed=templates");
    println!("cargo::rerun-if-changed=static");
    println!("cargo::rerun-if-changed=build.rs");
}

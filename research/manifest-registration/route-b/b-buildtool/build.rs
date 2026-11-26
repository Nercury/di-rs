//! Publishes the descriptor of b-buildtool to the build scripts of packages that depend on it
//! directly: `links = "di-b-buildtool"` makes Cargo pass `cargo::metadata` on as
//! `DEP_DI_B_BUILDTOOL_DI_DESCRIPTOR`.
use std::time::{SystemTime, UNIX_EPOCH};

fn now_micros() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros()).unwrap_or(0)
}

fn main() {
    let started = now_micros();
    // Without a rerun-if line Cargo would re-run this script (and then the build scripts of
    // its dependents) after any edit in the package.
    println!("cargo::rerun-if-changed=build.rs");
    println!(
        "cargo::metadata=di_descriptor=feature:b-buildtool;path:b_buildtool;ty:BuildHelper;ctor:new;provides:BuildTool;requires:;bridge:no"
    );
    // Measurement scaffolding: the runner reads these from cargo's JSON messages.
    println!("cargo::rustc-env=DI_BUILD_SCRIPT_STARTED_US={started}");
    println!("cargo::rustc-env=DI_BUILD_SCRIPT_FINISHED_US={}", now_micros());
}

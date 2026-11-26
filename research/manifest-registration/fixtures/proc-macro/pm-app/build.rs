//! Generates wiring from the descriptor files that proc macros in dependency crates wrote.
//! Cargo runs this script after the build scripts of `links` dependencies, but without
//! waiting for any dependency crate to compile, so on a clean build the files may not exist
//! yet; the directory scan requested below re-runs it on the next build, and files of removed
//! dependencies stay behind.
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let started = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros()).unwrap_or(0);
    let dir = PathBuf::from(env::var("DI_DESCRIPTOR_DIR").expect("DI_DESCRIPTOR_DIR comes from .cargo/config.toml"));
    println!("cargo::rerun-if-changed={}", dir.display());
    println!("cargo::rerun-if-changed=Cargo.toml");
    let mut seen: Vec<String> = fs::read_dir(&dir)
        .map(|entries| entries.filter_map(|e| fs::read_to_string(e.ok()?.path()).ok()).collect())
        .unwrap_or_default();
    seen.sort();
    let mut calls = Vec::new();
    for descriptor in &seen {
        let field =
            |key: &str| descriptor.split(';').find_map(|part| part.strip_prefix(key)).unwrap_or_default().to_owned();
        calls.push(format!("{}::{}::new().name()", field("crate:"), field("ty:")));
    }
    // What arrived through `links` metadata (only build scripts can send it).
    let mut dep_vars: Vec<String> =
        env::vars().filter(|(k, _)| k.starts_with("DEP_")).map(|(k, v)| format!("{k}={v}")).collect();
    dep_vars.sort();
    let mut out = String::new();
    let _ = writeln!(out, "pub const BUILD_SCRIPT_STARTED_US: u128 = {started};");
    let _ = writeln!(out, "pub const SEEN: &[&str] = &{seen:?};");
    let _ = writeln!(out, "pub const DEP_VARS: &[&str] = &{dep_vars:?};");
    let _ = writeln!(out, "pub fn wire() -> Vec<&'static str> {{ vec![{}] }}", calls.join(", "));
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is set for build scripts"));
    fs::write(out_dir.join("wiring.rs"), out).expect("write wiring.rs");
}

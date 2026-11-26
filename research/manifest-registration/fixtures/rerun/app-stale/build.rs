//! Watches only build.rs: the generated list goes stale when Cargo.toml changes.
fn main() {
    // Only this file is watched, so editing Cargo.toml does not re-run the script.
    println!("cargo::rerun-if-changed=build.rs");
    scan_toml::generate(scan_toml::Options { rerun_on_manifest: false, ..Default::default() });
}

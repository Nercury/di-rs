//! Must-not-compile checks (2 to 5). Each `ui/*.rs` file is a tiny program that a composition
//! mistake turns into a compile error; trybuild compiles each one and compares the compiler
//! output with the committed `ui/*.stderr` snapshot. The check binaries print the `error`
//! lines of these snapshots.
//!
//! Regenerate the snapshots after a toolchain or dependency change with
//! `TRYBUILD=overwrite cargo +stable test -p app --test compile_fail`.

#[test]
fn compile_fail() {
    trybuild::TestCases::new().compile_fail("tests/ui/*.rs");
}

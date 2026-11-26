//! Feature A is listed in Cargo.toml, but this binary never names it.
// A `#![warn(unused_crate_dependencies)]` here prints nothing under cargo 1.100: cargo passes
// `--force-warn=unused_crate_dependencies` with `--json=unused-externs-silent` and reports
// a dependency only when no target of the package names it (`cargo::unused_dependencies`).

fn main() {
    kernel::report("deponly", "main");
}

#[cfg(test)]
mod tests {
    #[test]
    fn report() {
        kernel::report("deponly", "unit-test");
    }
}

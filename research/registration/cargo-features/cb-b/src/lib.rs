//! Package B for the Cargo-feature checks: reports whether its `extras` feature is on.
pub fn describe() -> &'static str {
    if cfg!(feature = "extras") { "b(extras=on)" } else { "b(extras=off)" }
}

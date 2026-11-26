//! Package A for the Cargo-feature checks: compiles its integration with B only when its own
//! `b-integration` feature is on.
#[cfg(feature = "b-integration")]
pub fn describe() -> String {
    format!("a(integration=on, sees {})", cb_b::describe())
}

#[cfg(not(feature = "b-integration"))]
pub fn describe() -> String {
    "a(integration=off)".to_string()
}

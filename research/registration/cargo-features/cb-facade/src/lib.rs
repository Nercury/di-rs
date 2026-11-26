//! Facade with one feature per plugin; a weak dependency feature wires A to B only when both
//! of the facade's features are on.
pub fn describe() -> String {
    let mut parts: Vec<String> = Vec::new();
    #[cfg(feature = "a")]
    parts.push(cb_a::describe());
    #[cfg(feature = "b")]
    parts.push(cb_b::describe().to_string());
    format!("facade[{}]", parts.join(" "))
}

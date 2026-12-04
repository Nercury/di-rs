// Check 6: a child cannot borrow from its parent, although it lives exactly as long as the parent.
// The scope owns both, which would make it self-referential, and `on_one` requires the constructor's
// result to be independent of the borrow it receives (`for<'r> Fn(.., &'r P) -> C`, `C: 'static`).
// Rejected build: the child keeps `&str` into the parent. Control (`--cfg control`): it keeps a copy.
#![allow(dead_code)]

#[path = "../src/original.rs"]
mod original;

pub struct Config {
    pub name: String,
}

#[cfg(not(control))]
pub struct ConfigView<'a> {
    pub name: &'a str,
}
#[cfg(not(control))]
pub fn register(deps: &mut original::Dependencies) {
    deps.on_one(|_, config: &Config| ConfigView { name: &config.name });
}

#[cfg(control)]
pub struct ConfigView {
    pub name: String,
}
#[cfg(control)]
pub fn register(deps: &mut original::Dependencies) {
    deps.on_one(|_, config: &Config| ConfigView { name: config.name.clone() });
}

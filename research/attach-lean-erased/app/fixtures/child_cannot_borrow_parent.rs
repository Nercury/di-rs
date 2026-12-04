// A child cannot borrow from its parent, although it lives exactly as long: the scope owns both,
// which would make it self-referential, and `attach` requires a child type that does not depend on
// the borrow the constructor receives.
// Rejected build: the child keeps a `&str` into the parent. Control (`--cfg control`): a copy.
#![allow(dead_code)]

#[path = "../../di/src/lib.rs"]
mod di;

pub struct Config {
    pub name: String,
}

#[cfg(not(control))]
pub struct View<'a> {
    pub name: &'a str,
}

#[cfg(not(control))]
pub fn register(builder: &mut di::Builder) {
    builder.attach(|_, config: &mut Config| View { name: &config.name });
}

#[cfg(control)]
pub struct View {
    pub name: String,
}

#[cfg(control)]
pub fn register(builder: &mut di::Builder) {
    builder.attach(|_, config: &mut Config| View { name: config.name.clone() });
}

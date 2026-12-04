//! A child cannot borrow from its parent, although it lives exactly as long: the scope owns
//! both, which would make it self-referential. Control: the child keeps a copy of the name of
//! the parent. Rejected: it keeps a `&str` into the parent.

use di::{Builder, Plugin};

pub struct Config {
    pub name: String,
}

#[cfg(not(feature = "child_borrows_parent"))]
pub struct View {
    pub name: String,
}

/// The mod crate of this fixture, registered as a plugin.
pub struct ModPlugin;

#[cfg(not(feature = "child_borrows_parent"))]
impl Plugin for ModPlugin {
    fn register(self, builder: &mut Builder) {
        builder.attach(|_, config: &mut Config| View {
            name: config.name.clone(),
        });
    }
}

#[cfg(feature = "child_borrows_parent")]
pub struct View<'a> {
    pub name: &'a str,
}

#[cfg(feature = "child_borrows_parent")]
impl Plugin for ModPlugin {
    fn register(self, builder: &mut Builder) {
        builder.attach(|_, config: &mut Config| View { name: &config.name });
    }
}

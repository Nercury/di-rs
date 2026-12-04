//! `add` takes a plugin, and the error for a type that is not one says what a plugin is.
//! Control: a type that implements `di::Plugin`. Rejected: one that does not.

use di::{Builder, Plugin};

pub struct IsPlugin;

impl Plugin for IsPlugin {
    fn register(self, _: &mut Builder) {}
}

pub struct NotPlugin;

pub fn assemble(builder: &mut Builder) {
    #[cfg(not(feature = "add_non_plugin"))]
    builder.add(IsPlugin);
    #[cfg(feature = "add_non_plugin")]
    builder.add(NotPlugin);
}

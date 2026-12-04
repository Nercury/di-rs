//! A registration function is not a plugin: a plugin is a type of its own, which is what
//! `require`, `disable` and `replace` name. Control: the function called from a plugin.
//! Rejected: the function passed to `add`.

use di::{Builder, Plugin};

pub struct Window;

pub struct Tag;

pub fn register(builder: &mut Builder) {
    builder.attach(|_, _: &mut Window| Tag);
}

pub struct TagPlugin;

impl Plugin for TagPlugin {
    fn register(self, builder: &mut Builder) {
        register(builder);
    }
}

pub fn assemble(builder: &mut Builder) {
    #[cfg(not(feature = "add_registration_function"))]
    builder.add(TagPlugin);
    #[cfg(feature = "add_registration_function")]
    builder.add(register);
}

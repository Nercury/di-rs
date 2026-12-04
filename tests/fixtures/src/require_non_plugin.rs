//! `require`, `disable` and `replace` name a plugin type. Control: a plugin. Rejected: a type
//! that is not one.

use di::{Builder, Plugin};

pub struct IsPlugin;

impl Plugin for IsPlugin {
    fn register(self, _: &mut Builder) {}
}

pub struct NotPlugin;

pub fn assemble(builder: &mut Builder) {
    #[cfg(not(feature = "require_non_plugin"))]
    builder.require::<IsPlugin>();
    #[cfg(feature = "require_non_plugin")]
    builder.require::<NotPlugin>();
}

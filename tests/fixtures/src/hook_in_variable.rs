//! A hook takes the types of its parameters from the `on` or `on_mut` call it is written in, as
//! every closure does that is passed where a signature is expected. Bound to a variable first,
//! nothing tells the compiler what its parameters are, and it needs all four written out.
//! Control: one hook written in the call, and one kept in a variable with every parameter
//! annotated. Rejected: the hook in the variable without the annotations.

use di::{Builder, Cx, Plugin};
use editor_core::{Resized, ResizedArgs, Window};

pub struct Count(u32);

/// The mod crate of this fixture, registered as a plugin.
pub struct ModPlugin;

impl Plugin for ModPlugin {
    fn register(self, builder: &mut Builder) {
        let attached = builder.attach(|_, _: &mut Window| Count(0));
        let attached = attached.on_mut::<Resized>(|_, _, count, _| count.0 += 1);
        #[cfg(not(feature = "hook_in_variable"))]
        let hook = |_: Cx<'_>, _: &mut Window, count: &mut Count, _: &mut ResizedArgs| count.0 += 1;
        #[cfg(feature = "hook_in_variable")]
        let hook = |_, _, count, _| count.0 += 1;
        attached.on_mut::<Resized>(hook);
    }
}

//! An async closure is not a constructor for `attach`, which runs its constructor to the end
//! while the parent is created. Control: the async closure goes to `attach_async`. Rejected: to
//! `attach`.

use di::{Builder, Plugin};

pub struct Window {
    pub width: u8,
}

pub struct WidthPlugin;

impl Plugin for WidthPlugin {
    fn register(self, builder: &mut Builder) {
        #[cfg(not(feature = "async_closure_to_attach"))]
        builder.attach_async(async |_, window: &mut Window| window.width);
        #[cfg(feature = "async_closure_to_attach")]
        builder.attach(async |_, window: &mut Window| window.width);
    }
}

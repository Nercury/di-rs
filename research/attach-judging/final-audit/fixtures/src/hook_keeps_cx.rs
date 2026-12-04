//! Control: the hook uses its `Cx`. Rejected: it stores the `Cx` in its child, where a later
//! hook or a destructor could use it at the wrong depth or after the registry is gone.

use di::{Builder, Cx};
use editor_core::{Resized, Window};

pub struct Keeper(Option<Cx<'static>>, u32);

pub fn register(builder: &mut Builder) {
    let attached = builder.attach(|_, _: &mut Window| Keeper(None, 0));
    #[cfg(not(feature = "hook_keeps_cx"))]
    attached.on_mut::<Resized>(|cx, _, keeper, _| keeper.1 = cx.depth());
    #[cfg(feature = "hook_keeps_cx")]
    attached.on_mut::<Resized>(|cx, _, keeper, _| keeper.0 = Some(cx));
}

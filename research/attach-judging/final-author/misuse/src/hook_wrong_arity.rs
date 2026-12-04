//! Mod author: a hook written with the three parameters it had on the components candidate
//! (parent, child, event) instead of the four it has here (context, parent, child, arguments).

use editor_core::{Resized, Window};

pub struct Seen(u32);

pub fn register(builder: &mut di::Builder) {
    let attached = builder.attach(|_, _: &mut Window| Seen(0));
    #[cfg(not(feature = "hook_wrong_arity"))]
    attached.on_mut::<Resized>(|_, _, seen, _| seen.0 += 1);
    #[cfg(feature = "hook_wrong_arity")]
    attached.on_mut::<Resized>(|_, seen, _| seen.0 += 1);
}

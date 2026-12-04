//! `on` and `emit` take shared events, `on_mut` and `emit_mut` exclusive ones, and the compiler
//! names the method that the other kind needs. `Resized` is an exclusive event of `Window`,
//! `Render` a shared one. Control: each hook is registered with the method of its event's kind.
//! Rejected: the two methods swapped.

use di::Builder;
use editor_core::{Render, Resized, Window};

pub struct Count(u32);

pub fn register(builder: &mut Builder) {
    let attached = builder.attach(|_, _: &mut Window| Count(0));
    #[cfg(not(feature = "wrong_event_kind"))]
    attached.on_mut::<Resized>(|_, _, _, _| ()).on::<Render>(|_, _, _, _| ());
    #[cfg(feature = "wrong_event_kind")]
    attached.on::<Resized>(|_, _, _, _| ()).on_mut::<Render>(|_, _, _, _| ());
}

//! Mod author: `on` for an exclusive event and `on_mut` for a shared one.

use editor_core::{Render, Resized, Window};

pub struct Seen(u32);

pub fn register(builder: &mut di::Builder) {
    let attached = builder.attach(|_, _: &mut Window| Seen(0));
    #[cfg(not(feature = "wrong_event_kind"))]
    attached.on_mut::<Resized>(|_, _, seen, _| seen.0 += 1).on::<Render>(|_, _, seen, render| {
        render.out.push_str(&seen.0.to_string());
    });
    #[cfg(feature = "wrong_event_kind")]
    attached.on::<Resized>(|_, _, seen, _| seen.0 += 1).on_mut::<Render>(|_, _, seen, render| {
        render.out.push_str(&seen.0.to_string());
    });
}

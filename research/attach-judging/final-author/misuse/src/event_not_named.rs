//! Mod author: the hook does not name its event and annotates the arguments instead, as one did
//! on the components candidate (`.on(|_, logger, _: &mut Resized| ..)`).

use editor_core::{Resized, ResizedArgs, Window};

pub struct Seen(u32);

pub fn register(builder: &mut di::Builder) {
    let attached = builder.attach(|_, _: &mut Window| Seen(0));
    #[cfg(not(feature = "event_not_named"))]
    attached.on_mut::<Resized>(|_, _, seen, _: &mut ResizedArgs| seen.0 += 1);
    #[cfg(feature = "event_not_named")]
    attached.on_mut(|_, _, seen, _: &mut ResizedArgs| seen.0 += 1);
}

//! Mod author: a mod of `Autosave` hooks `Resized`, an event that only scopes of `Window` emit.
//! (On the components candidate this compiled and the hook never ran.)

use editor_core::{Resized, Window};
use mod_autosave::Autosave;

pub struct Seen(u32);

pub fn register(builder: &mut di::Builder) {
    #[cfg(not(feature = "wrong_parent_event"))]
    builder.attach(|_, _: &mut Window| Seen(0)).on_mut::<Resized>(|_, _, seen, _| seen.0 += 1);
    #[cfg(feature = "wrong_parent_event")]
    builder.attach(|_, _: &mut Autosave| Seen(0)).on_mut::<Resized>(|_, _, seen, _| seen.0 += 1);
}

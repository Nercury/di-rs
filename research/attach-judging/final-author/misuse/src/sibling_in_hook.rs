//! Mod author: a hook wants the value of another mod of the same parent (here the logger's
//! count). Control: it reads the parent, which is all a hook gets besides its own child.

use editor_core::{Render, Window};
use mod_logger::Logger;

pub struct Badge;

pub fn register(builder: &mut di::Builder) {
    let attached = builder.attach(|_, _: &mut Window| Badge);
    #[cfg(not(feature = "sibling_in_hook"))]
    attached.on::<Render>(|_, window, _, render| render.out.push_str(&format!(" badge={}", window.size.0)));
    #[cfg(feature = "sibling_in_hook")]
    attached.on::<Render>(|_, window, _, render| {
        let resizes = window.child::<Logger>().map_or(0, |logger| logger.resizes);
        render.out.push_str(&format!(" badge={resizes}"));
    });
}

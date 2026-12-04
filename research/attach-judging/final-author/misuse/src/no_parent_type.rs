//! Mod author: the constructor does not say which parent type it mods.

use editor_core::{Theme, Window};

pub fn register(builder: &mut di::Builder) {
    #[cfg(not(feature = "no_parent_type"))]
    builder.attach(|_, window: &mut Window| window.theme = Theme::Dark);
    #[cfg(feature = "no_parent_type")]
    builder.attach(|_, window| window.theme = Theme::Dark);
}

//! Mod author: the constructor names the parent type, but not as `&mut`.

use editor_core::{Theme, Window};

pub fn register(builder: &mut di::Builder) {
    #[cfg(not(feature = "parent_by_value"))]
    builder.attach(|_, mut window: &mut Window| window.theme = Theme::Dark);
    #[cfg(feature = "parent_by_value")]
    builder.attach(|_, mut window: Window| window.theme = Theme::Dark);
}

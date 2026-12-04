//! A mod of `Window` that only patches: every window becomes dark. It contributes no value.

#![forbid(unsafe_code)]

use core::{Theme, Window};

/// JUDGE: the key of this mod.
pub struct DarkTheme;

pub fn register(builder: &mut di::Builder) {
    builder.attach_as(DarkTheme, |_, window: &mut Window| window.theme = Theme::Dark);
}

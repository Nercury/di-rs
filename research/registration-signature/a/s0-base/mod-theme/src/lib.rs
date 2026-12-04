//! A mod of `Window` that only patches: every window becomes dark.

#![forbid(unsafe_code)]

use editor_core::{Theme, Window};

#[track_caller]
pub fn register(builder: &mut di::Builder) {
    builder.attach(|_, window: &mut Window| window.theme = Theme::Dark);
}

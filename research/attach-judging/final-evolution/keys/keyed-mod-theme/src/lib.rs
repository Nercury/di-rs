//! A mod of `Window` that only patches: every window becomes dark. It has no value of its own.

#![forbid(unsafe_code)]

use editor_core::{Theme, Window};

/// The key of this mod: what the app names to disable or replace it.
pub enum DarkTheme {}

pub fn register(builder: &mut di::Builder) {
    builder.attach(|_, window: &mut Window| window.theme = Theme::Dark).key::<DarkTheme>();
}

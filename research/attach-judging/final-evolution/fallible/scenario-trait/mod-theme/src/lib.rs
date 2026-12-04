//! A mod of `Window` that only patches: every window becomes dark. It has no value of its own.

#![forbid(unsafe_code)]

use editor_core::{Theme, Window};

pub fn register(builder: &mut impl registrar::Registrar) {
    builder.attach(|_, window: &mut Window| window.theme = Theme::Dark);
}

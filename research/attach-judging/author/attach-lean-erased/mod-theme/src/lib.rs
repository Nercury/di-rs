//! A mod of `Window` that only patches: every window becomes dark. It contributes no value.

#![forbid(unsafe_code)]

use core::{Theme, Window};

pub fn register(builder: &mut di::Builder) {
    builder.attach(|_, window: &mut Window| window.theme = Theme::Dark);
}

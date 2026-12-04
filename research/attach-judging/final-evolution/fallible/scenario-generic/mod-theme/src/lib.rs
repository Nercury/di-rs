//! A mod of `Window` that only patches: every window becomes dark. It has no value of its own.

#![forbid(unsafe_code)]

use editor_core::{Theme, Window};

pub fn register<X: 'static>(builder: &mut di::Builder<X>) {
    builder.attach(|_, window: &mut Window| window.theme = Theme::Dark);
}

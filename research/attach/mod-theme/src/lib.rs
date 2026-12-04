//! A mod of `Window` that only patches: every window becomes dark. It has no value of its own.

#![forbid(unsafe_code)]

use editor_core::{Theme, Window};

/// Makes every window dark.
// `track_caller`, as on every registration function: what `di` reports about a registration then
// names the place in the main crate that ran this function.
#[track_caller]
pub fn register(builder: &mut di::Builder) {
    builder.attach(|_, window: &mut Window| window.theme = Theme::Dark);
}

//! A mod of `Window` that only patches: every window becomes dark. It has no value of its own.
//! `research/attach/mod-theme/src/lib.rs`, unchanged.

#![forbid(unsafe_code)]

use editor_core::{Theme, Window};

/// Makes every window dark.
#[track_caller]
pub fn register(builder: &mut di::Builder) {
    builder.attach(|_, window: &mut Window| window.theme = Theme::Dark);
}

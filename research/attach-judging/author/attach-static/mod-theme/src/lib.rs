//! A patch-only mod of `core::Window`: it changes the window while it is created and attaches no
//! value.

#![forbid(unsafe_code)]

use core::{Theme, Window};
use di::{Attach, Mod};

/// Sets the theme of every window to dark.
pub struct DarkTheme;

impl<C> Mod<Window, C> for DarkTheme {
    type Child = ();

    fn attach(&self, window: &mut Window, _cx: &C) {
        window.theme = Theme::Dark;
    }
}

/// This crate's registration.
pub fn register() -> Attach<Window, DarkTheme> {
    di::attach(DarkTheme)
}

//! A patch-only mod of `Window`: every window opens with the dark theme. It has no value of its
//! own, so it puts nothing in the window's slot and allocates nothing.

#![forbid(unsafe_code)]

use di::Registry;
use editor_core::{Theme, Window};

pub fn register(registry: &mut Registry) {
    registry.patch(|_, window: &mut Window| window.theme = Theme::Dark);
}

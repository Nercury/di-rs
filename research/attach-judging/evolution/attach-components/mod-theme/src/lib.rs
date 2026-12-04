//! A patch-only mod of `Window`: every new window gets the dark theme. It has no value of its own.

#![forbid(unsafe_code)]

use di::Registry;
use editor_core::{Theme, Window};

pub fn register(registry: &mut Registry) {
    registry.patch(|_, window: &mut Window| window.theme = Theme::Dark);
}

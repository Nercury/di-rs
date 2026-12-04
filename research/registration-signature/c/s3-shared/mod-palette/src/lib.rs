//! The colours that `mod-logger` and `mod-statusbar` render in: a `Palette` child of every
//! window, shown in its rendering. Both crates build on this one.

#![forbid(unsafe_code)]

use std::fmt::Write;

use editor_core::{Render, Window};

pub struct Palette {
    pub accent: &'static str,
}

pub struct PalettePlugin;

impl di::Plugin for PalettePlugin {
    fn register(self, builder: &mut di::Builder) {
        builder
            .attach(|_, _: &mut Window| Palette { accent: "teal" })
            .on::<Render>(|_, _, palette, render| {
                let _ = write!(render.out, " accent={}", palette.accent);
            });
    }
}

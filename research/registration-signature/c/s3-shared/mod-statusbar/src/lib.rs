//! Defines `StatusBar` and attaches one to every `Window`; the status bar is a parent itself.

#![forbid(unsafe_code)]

use di::Scope;

use editor_core::{Log, Render, Window};

pub struct StatusBar {
    pub segments: Vec<String>,
    dropped: Option<Log>,
}

impl StatusBar {
    pub fn render_into(&self, out: &mut String) {
        out.push_str("status[");
        out.push_str(&self.segments.join(","));
        out.push(']');
    }
}

impl Drop for StatusBar {
    fn drop(&mut self) {
        if let Some(log) = &self.dropped {
            log.push("statusbar dropped");
        }
    }
}

/// The status bar of `window` with its own children, if this mod is registered.
pub fn of(window: &Scope<Window>) -> Option<&Scope<StatusBar>> {
    Scope::child(window)
}

/// Renders in the colours of `mod_palette`, and adds it.
pub struct StatusBarPlugin {
    pub dropped: Option<Log>,
}

impl di::Plugin for StatusBarPlugin {
    fn register(self, builder: &mut di::Builder) {
        let StatusBarPlugin { dropped } = self;
        builder.add(mod_palette::PalettePlugin);
        builder
            .attach(move |cx, _: &mut Window| {
                cx.create(StatusBar {
                    segments: Vec::new(),
                    dropped: dropped.clone(),
                })
            })
            .on::<Render>(|_, _, bar, render| {
                render.out.push(' ');
                bar.render_into(render.out);
            });
    }
}

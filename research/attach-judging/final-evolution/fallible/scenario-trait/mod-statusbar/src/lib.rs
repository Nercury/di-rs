//! Defines `StatusBar` and attaches one to every `Window`. The status bar is created through the
//! registry, so it is a parent itself and gets its own mods: the child this mod attaches to a
//! window is a `Scope<StatusBar>`.

#![forbid(unsafe_code)]

use di::Scope;
use editor_core::{Log, Render, Window};
use registrar::{Attach, Context, Registrar};

pub struct StatusBar {
    pub segments: Vec<String>,
    /// Test scaffolding: receives `statusbar dropped`.
    dropped: Option<Log>,
}

impl StatusBar {
    /// A status bar without segments. `dropped` is test scaffolding.
    pub fn new(dropped: Option<Log>) -> StatusBar {
        StatusBar { segments: Vec::new(), dropped }
    }

    /// Appends `status[seg1,seg2]`.
    pub fn render_into(&self, out: &mut String) {
        out.push_str("status[");
        for (index, segment) in self.segments.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(segment);
        }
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
    window.child()
}

/// Attaches a status bar to every window and shows it in the window's rendering.
pub fn register(builder: &mut impl Registrar, dropped: Option<Log>) {
    builder.try_attach(move |cx, _: &mut Window| cx.try_create(StatusBar::new(dropped.clone()))).on::<Render>(
        |_, _, bar, render| {
            render.out.push(' ');
            bar.render_into(render.out);
        },
    );
}

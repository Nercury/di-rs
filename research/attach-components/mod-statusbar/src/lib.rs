//! A mod of `Window` that is a parent itself: every window gets a `StatusBar`, created through
//! the registry so that mods of `StatusBar` apply. The window's scope holds a `Scope<StatusBar>`
//! as its component.

#![forbid(unsafe_code)]

use di::{Registry, Scope};
use editor_core::{Render, Window};

pub use editor_core::Log;

pub struct StatusBar {
    pub segments: Vec<String>,
    /// Test scaffolding: where the status bar records that it was dropped.
    dropped: Option<Log>,
}

impl StatusBar {
    pub fn new(dropped: Option<Log>) -> StatusBar {
        StatusBar { segments: Vec::new(), dropped }
    }
}

impl Drop for StatusBar {
    fn drop(&mut self) {
        if let Some(log) = &self.dropped {
            log.borrow_mut().push("statusbar".to_string());
        }
    }
}

/// Emitted into a status bar's scope each time the bar is about to render.
#[non_exhaustive]
pub struct Refresh;

/// The status bar behaviour that its mods take part in.
pub trait StatusBarOps {
    /// Appends `status[seg1,seg2]` to `out`.
    fn render_into(&mut self, out: &mut String);
}

impl StatusBarOps for Scope<StatusBar> {
    fn render_into(&mut self, out: &mut String) {
        self.emit(&mut Refresh);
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

/// `dropped` receives "statusbar" from each status bar when it dies.
pub fn register(registry: &mut Registry, dropped: Option<Log>) {
    registry.attach(move |registry, _: &mut Window| registry.create(StatusBar::new(dropped.clone()))).on(
        |_, bar: &mut Scope<StatusBar>, render: &mut Render| {
            render.out.push(' ');
            bar.render_into(&mut render.out);
        },
    );
}

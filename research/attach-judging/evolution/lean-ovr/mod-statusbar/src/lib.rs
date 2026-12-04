//! Defines `StatusBar` and attaches one to every `Window`. The status bar is created through the
//! registry, so it is a parent itself and gets its own mods.
//!
//! The window's render hook has to read the status bar, which lives in the window's scope. The
//! scope holds the only strong `Rc`, so the status bar still dies when the scope drops its
//! children; the hook holds a `Weak` and shows nothing once the status bar is gone.

#![forbid(unsafe_code)]

use std::rc::Rc;

use core::{Log, Window};
use di::Scope;

pub struct StatusBar {
    pub segments: Vec<String>,
    /// Test scaffolding: receives `statusbar dropped`.
    drop_log: Option<Log>,
}

impl StatusBar {
    /// A status bar without segments. `drop_log` is test scaffolding.
    pub fn new(drop_log: Option<Log>) -> StatusBar {
        StatusBar { segments: Vec::new(), drop_log }
    }
}

impl Drop for StatusBar {
    fn drop(&mut self) {
        if let Some(log) = &self.drop_log {
            log.push("statusbar dropped");
        }
    }
}

/// JUDGE: the key of this mod.
pub struct StatusBarMod;

/// The child a window's scope holds for its status bar.
pub type Attached = Rc<Scope<StatusBar>>;

/// The status bar of `window`, with its own children.
pub fn of(window: &Scope<Window>) -> Option<&Scope<StatusBar>> {
    window.child::<Attached>().map(|bar| &**bar)
}

/// Attaches a status bar to every window and shows its segments as `status[a,b]` in the window's
/// rendering.
pub fn register(builder: &mut di::Builder, drop_log: Option<Log>) {
    builder.attach_as(StatusBarMod, move |cx, window: &mut Window| -> Attached {
        let bar = Rc::new(cx.create(StatusBar::new(drop_log.clone())));
        let shown = Rc::downgrade(&bar);
        window.on_render(move |out| {
            if let Some(bar) = shown.upgrade() {
                out.push_str("status[");
                for (index, segment) in bar.segments.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    out.push_str(segment);
                }
                out.push(']');
            }
        });
        bar
    });
}
